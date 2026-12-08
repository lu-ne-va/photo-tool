use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use image::DynamicImage;

pub const STRUCTURE_JOIN: u8 = 75;
pub const COLOR_SOFT: u8 = 45;
pub const STRUCTURE_COLOR_WAIVE: u8 = 88;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookalikeThresholds {
    pub structure_join: u8,
    pub color_soft: u8,
    pub structure_color_waive: u8,
}

impl Default for LookalikeThresholds {
    fn default() -> Self {
        Self {
            structure_join: STRUCTURE_JOIN,
            color_soft: COLOR_SOFT,
            structure_color_waive: STRUCTURE_COLOR_WAIVE,
        }
    }
}

const BINS_PER_CHANNEL: usize = 4;
const BIN_COUNT: usize = BINS_PER_CHANNEL * BINS_PER_CHANNEL * BINS_PER_CHANNEL;

/// Coarse 4×4×4 RGB histogram. Bin counts stay private.
#[derive(Clone, Debug)]
pub struct ColorSignature {
    bins: [u32; BIN_COUNT],
}

/// Structure is primary. Color must also clear the soft bar unless structure
/// is high enough that color (print / white-balance drift) is waived.
pub fn lookalike_joins_with(structure: u8, color: u8, t: &LookalikeThresholds) -> bool {
    if structure >= t.structure_color_waive {
        return true;
    }
    structure >= t.structure_join && color >= t.color_soft
}

pub fn lookalike_joins(structure: u8, color: u8) -> bool {
    lookalike_joins_with(structure, color, &LookalikeThresholds::default())
}

pub fn color_signature(img: &DynamicImage) -> ColorSignature {
    let rgb = img.to_rgb8();
    let mut bins = [0u32; BIN_COUNT];
    for pixel in rgb.pixels() {
        let r = (pixel[0] as usize) >> 6;
        let g = (pixel[1] as usize) >> 6;
        let b = (pixel[2] as usize) >> 6;
        bins[(r * BINS_PER_CHANNEL + g) * BINS_PER_CHANNEL + b] += 1;
    }
    ColorSignature { bins }
}

impl ColorSignature {
    /// Length-prefixed little-endian histogram bins.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(4 + self.bins.len() * 4);
        let count = u32::try_from(self.bins.len()).expect("histogram bin count fits in u32");
        bytes.extend_from_slice(&count.to_le_bytes());
        for bin in &self.bins {
            bytes.extend_from_slice(&bin.to_le_bytes());
        }
        bytes
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let count_bytes: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        let count = u32::from_le_bytes(count_bytes) as usize;
        if count != BIN_COUNT {
            return None;
        }
        let rest = bytes.get(4..)?;
        if rest.len() != BIN_COUNT * 4 {
            return None;
        }
        let mut bins = [0u32; BIN_COUNT];
        for (index, chunk) in rest.chunks_exact(4).enumerate() {
            bins[index] = u32::from_le_bytes(chunk.try_into().ok()?);
        }
        Some(Self { bins })
    }
}

/// Histogram intersection, as a whole-number percent in 0–100.
pub fn color_percent(left: &ColorSignature, right: &ColorSignature) -> u8 {
    let left_total: u64 = left.bins.iter().map(|count| u64::from(*count)).sum();
    let right_total: u64 = right.bins.iter().map(|count| u64::from(*count)).sum();
    if left_total == 0 || right_total == 0 {
        return 0;
    }
    let mut intersection = 0u64;
    for (left_count, right_count) in left.bins.iter().zip(right.bins.iter()) {
        intersection +=
            (u64::from(*left_count) * right_total).min(u64::from(*right_count) * left_total);
    }
    ((intersection * 100) / (left_total * right_total)) as u8
}

const INPUT_SIZE: u32 = 224;
const MODEL_FILE: &str = "mobilenet_v2.onnx";
/// ImageNet mean/std expected by ONNX model zoo MobileNetV2 (opset 12).
const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

/// L2-normalized CNN embedding.
#[derive(Clone, Debug)]
pub struct Embedding(pub Vec<f32>);

/// Everything `lookalike_score` needs, computed from one decode so scoring
/// never touches the file or the model again.
#[derive(Clone, Debug)]
pub struct PhotoFeatures {
    pub embedding: Embedding,
    /// The whole frame turned 90°, 180°, 270°, then mirrored.
    pub orientations: Vec<Embedding>,
    /// Center half, then the four quadrants. Tried when a much smaller photo
    /// is scored against this one.
    pub crops: Vec<Embedding>,
    pub color: ColorSignature,
    pub width: u32,
    pub height: u32,
    pub path: PathBuf,
}

#[derive(Debug)]
pub enum SimilarError {
    Io {
        path: PathBuf,
        message: String,
    },
    /// One image failed inside the model.
    Model(String),
    /// The model could not be found or loaded, so no photo can be embedded.
    ModelUnavailable(String),
}

static MODEL_RUNS: AtomicU64 = AtomicU64::new(0);

/// Images this process has run through the model.
pub fn model_runs() -> u64 {
    MODEL_RUNS.load(Ordering::SeqCst)
}

pub fn decode_photo(path: &Path) -> Result<DynamicImage, SimilarError> {
    match image::open(path) {
        Ok(img) => Ok(img),
        Err(err) => decode_with_sips(path, &err.to_string()),
    }
}

pub fn embed_image(img: &DynamicImage) -> Result<Embedding, SimilarError> {
    let embedder = embedder()?;
    let pixels = preprocess(img);
    let input = ort::value::Tensor::from_array((
        [1usize, 3, INPUT_SIZE as usize, INPUT_SIZE as usize],
        pixels,
    ))
    .map_err(|err| SimilarError::Model(err.to_string()))?;
    let mut session = embedder
        .session
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    MODEL_RUNS.fetch_add(1, Ordering::SeqCst);
    let outputs = session
        .run(ort::inputs!["input" => input])
        .map_err(|err| SimilarError::Model(err.to_string()))?;
    let (_shape, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|err| SimilarError::Model(err.to_string()))?;
    Ok(l2_normalize(data.to_vec()))
}

pub fn structure_percent(left: &Embedding, right: &Embedding) -> u8 {
    let n = left.0.len().min(right.0.len());
    if n == 0 {
        return 0;
    }
    let mut dot = 0.0f32;
    let mut left_sq = 0.0f32;
    let mut right_sq = 0.0f32;
    for index in 0..n {
        let l = left.0[index];
        let r = right.0[index];
        dot += l * r;
        left_sq += l * l;
        right_sq += r * r;
    }
    let denom = left_sq.sqrt() * right_sq.sqrt();
    let cosine = if denom > f32::EPSILON {
        dot / denom
    } else {
        0.0
    };
    (cosine.clamp(0.0, 1.0) * 100.0) as u8
}

/// Decodes once and runs the model on the frame, its orientations and its
/// crops.
pub fn photo_features(path: &Path) -> Result<PhotoFeatures, SimilarError> {
    let img = decode_photo(path)?;
    let embedding = embed_image(&img)?;
    let square = img.resize_exact(
        INPUT_SIZE,
        INPUT_SIZE,
        image::imageops::FilterType::Triangle,
    );
    let orientations = [
        square.rotate90(),
        square.rotate180(),
        square.rotate270(),
        square.fliph(),
    ]
    .iter()
    .map(embed_image)
    .collect::<Result<Vec<_>, _>>()?;
    let crops = reference_crops(&img)
        .iter()
        .map(embed_image)
        .collect::<Result<Vec<_>, _>>()?;
    let color = color_signature(&img);
    Ok(PhotoFeatures {
        embedding,
        orientations,
        crops,
        color,
        width: img.width(),
        height: img.height(),
        path: path.to_path_buf(),
    })
}

/// Best structure percent of the candidate against the reference.
///
/// Tries the candidate's frame and orientations against the reference frame.
/// When the candidate has fewer than 70% of the reference's pixels, also tries
/// them against the reference crops.
pub fn lookalike_score(candidate: &PhotoFeatures, reference: &PhotoFeatures) -> u8 {
    let views = || std::iter::once(&candidate.embedding).chain(&candidate.orientations);
    let mut best = views()
        .map(|view| structure_percent(view, &reference.embedding))
        .max()
        .unwrap_or(0);

    let candidate_pixels = u64::from(candidate.width) * u64::from(candidate.height);
    let reference_pixels = u64::from(reference.width) * u64::from(reference.height);
    if reference_pixels == 0 || candidate_pixels * 100 >= reference_pixels * 70 {
        return best;
    }
    for crop in &reference.crops {
        for view in views() {
            best = best.max(structure_percent(view, crop));
        }
    }
    best
}

struct Embedder {
    session: Mutex<ort::session::Session>,
}

fn embedder() -> Result<&'static Embedder, SimilarError> {
    static EMBEDDER: OnceLock<Result<Embedder, String>> = OnceLock::new();
    EMBEDDER
        .get_or_init(init_embedder)
        .as_ref()
        .map_err(|message| SimilarError::ModelUnavailable(message.clone()))
}

fn init_embedder() -> Result<Embedder, String> {
    let path = model_path()?;
    let env = ort::init().build().map_err(|err| err.to_string())?;
    let session = ort::session::Session::builder(&env)
        .map_err(|err| err.to_string())?
        .with_intra_threads(2)
        .map_err(|err| err.to_string())?
        .commit_from_file(&path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(Embedder {
        session: Mutex::new(session),
    })
}

/// Set to a model file to use it instead of searching. A path that is not a
/// file makes the model unavailable rather than falling back.
pub const MODEL_ENV: &str = "PHOTO_TOOL_MODEL";

fn model_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os(MODEL_ENV) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!("{MODEL_ENV} is not a file: {}", path.display()));
    }
    let candidates = model_candidates(
        std::env::current_exe().ok().as_deref(),
        &crate::app_support_dir(),
        Path::new(env!("CARGO_MANIFEST_DIR")),
    );
    if let Some(found) = candidates.iter().find(|path| path.is_file()) {
        return Ok(found.clone());
    }
    let tried: Vec<String> = candidates
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    Err(format!(
        "{MODEL_FILE} not found; looked in {}",
        tried.join(", ")
    ))
}

/// Beside the executable, its `models/`, a macOS bundle's `Resources/models/`,
/// Application Support `models/`, then the checkout's `assets/models` so
/// `cargo run` and tests work without installing anything.
fn model_candidates(exe: Option<&Path>, app_support: &Path, manifest_dir: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = exe.and_then(Path::parent) {
        candidates.push(dir.join(MODEL_FILE));
        candidates.push(dir.join("models").join(MODEL_FILE));
        candidates.push(dir.join("../Resources/models").join(MODEL_FILE));
    }
    candidates.push(app_support.join("models").join(MODEL_FILE));
    candidates.push(manifest_dir.join("../../assets/models").join(MODEL_FILE));
    candidates
}

fn preprocess(img: &DynamicImage) -> Vec<f32> {
    let resized = img.resize_exact(
        INPUT_SIZE,
        INPUT_SIZE,
        image::imageops::FilterType::Triangle,
    );
    let rgb = resized.to_rgb8();
    let plane = (INPUT_SIZE * INPUT_SIZE) as usize;
    let mut data = vec![0.0f32; 3 * plane];
    for y in 0..INPUT_SIZE {
        for x in 0..INPUT_SIZE {
            let pixel = rgb.get_pixel(x, y);
            let offset = y as usize * INPUT_SIZE as usize + x as usize;
            for channel in 0..3 {
                let unit = f32::from(pixel[channel]) / 255.0;
                data[channel * plane + offset] =
                    (unit - IMAGENET_MEAN[channel]) / IMAGENET_STD[channel];
            }
        }
    }
    data
}

fn l2_normalize(mut values: Vec<f32>) -> Embedding {
    let norm = values.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > f32::EPSILON {
        for value in &mut values {
            *value /= norm;
        }
    }
    Embedding(values)
}

fn reference_crops(img: &DynamicImage) -> Vec<DynamicImage> {
    let width = img.width();
    let height = img.height();
    if width < 2 || height < 2 {
        return Vec::new();
    }
    let half_w = width / 2;
    let half_h = height / 2;
    let mut crops = vec![img.crop_imm((width - half_w) / 2, (height - half_h) / 2, half_w, half_h)];
    let quadrants = [
        (0, 0, half_w, half_h),
        (half_w, 0, width - half_w, half_h),
        (0, half_h, half_w, height - half_h),
        (half_w, half_h, width - half_w, height - half_h),
    ];
    for (x, y, crop_w, crop_h) in quadrants {
        if crop_w > 0 && crop_h > 0 {
            crops.push(img.crop_imm(x, y, crop_w, crop_h));
        }
    }
    crops
}

fn decode_with_sips(path: &Path, image_error: &str) -> Result<DynamicImage, SimilarError> {
    let out = temp_jpeg_path();
    let converted = Command::new("sips")
        .args(["-s", "format", "jpeg"])
        .arg(path)
        .arg("--out")
        .arg(&out)
        .output();
    let decoded = match converted {
        Ok(output) if output.status.success() => match image::open(&out) {
            Ok(img) => Ok(img),
            Err(err) => Err(io_error(path, err.to_string())),
        },
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            let message = if detail.is_empty() {
                image_error.to_string()
            } else {
                detail.to_string()
            };
            Err(io_error(path, message))
        }
        Err(err) => Err(io_error(path, format!("{image_error}; {err}"))),
    };
    let _ = std::fs::remove_file(&out);
    decoded
}

fn temp_jpeg_path() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "photo-tool-similar-sips-{nanos}-{id}-{}.jpg",
        std::process::id()
    ))
}

fn io_error(path: &Path, message: String) -> SimilarError {
    SimilarError::Io {
        path: path.to_path_buf(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::model_candidates;
    use std::path::{Path, PathBuf};

    #[test]
    fn packaged_locations_come_before_the_checkout() {
        let candidates = model_candidates(
            Some(Path::new(
                "/Applications/Photo Tool.app/Contents/MacOS/server",
            )),
            Path::new("/Users/me/Library/Application Support/photo-tool"),
            Path::new("/src/photo-tool/crates/core"),
        );
        let expected: Vec<PathBuf> = [
            "/Applications/Photo Tool.app/Contents/MacOS/mobilenet_v2.onnx",
            "/Applications/Photo Tool.app/Contents/MacOS/models/mobilenet_v2.onnx",
            "/Applications/Photo Tool.app/Contents/MacOS/../Resources/models/mobilenet_v2.onnx",
            "/Users/me/Library/Application Support/photo-tool/models/mobilenet_v2.onnx",
            "/src/photo-tool/crates/core/../../assets/models/mobilenet_v2.onnx",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(candidates, expected);
    }

    #[test]
    fn unknown_executable_still_checks_application_support_and_checkout() {
        let candidates = model_candidates(None, Path::new("/support"), Path::new("/src/core"));
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/support/models/mobilenet_v2.onnx"),
                PathBuf::from("/src/core/../../assets/models/mobilenet_v2.onnx"),
            ]
        );
    }
}
