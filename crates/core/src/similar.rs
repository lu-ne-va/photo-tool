use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use image::DynamicImage;

pub const JOIN_PERCENT: u8 = 70;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimilarError {
    Decode { path: PathBuf, message: String },
}

pub fn similarity_percent(candidate: &Path, reference: &Path) -> Result<u8, SimilarError> {
    let candidate = photo_print(candidate)?;
    let reference = photo_print(reference)?;
    Ok(print_percent(&candidate, &reference))
}

/// One decode of a photo, reused for every comparison.
pub struct PhotoPrint {
    pixels: u64,
    orientations: [u64; 5],
    tiles: Vec<u64>,
    oriented_tiles: Vec<u64>,
}

pub fn photo_print(path: &Path) -> Result<PhotoPrint, SimilarError> {
    let img = decoded_image(path)?;
    Ok(PhotoPrint {
        pixels: pixel_count(&img),
        orientations: orientation_hashes(&img),
        tiles: tile_hashes(&img),
        oriented_tiles: tiles_across_orientations(&img),
    })
}

pub fn print_percent(candidate: &PhotoPrint, reference: &PhotoPrint) -> u8 {
    if candidate.pixels > reference.pixels {
        best_match(&candidate.oriented_tiles, &[reference.orientations[0]])
    } else {
        best_match(&candidate.orientations, &reference.tiles)
    }
}

pub(crate) fn decoded_image(path: &Path) -> Result<DynamicImage, SimilarError> {
    decode(path)
}

fn pixel_count(img: &DynamicImage) -> u64 {
    u64::from(img.width()) * u64::from(img.height())
}

fn best_match(left: &[u64], right: &[u64]) -> u8 {
    let mut best = 0u8;
    for candidate_hash in left {
        for reference_hash in right {
            best = best.max(match_percent(*candidate_hash, *reference_hash));
        }
    }
    best
}

fn tiles_across_orientations(img: &DynamicImage) -> Vec<u64> {
    let mut hashes = Vec::with_capacity(30);
    each_orientation(img, |view| hashes.extend(tile_hashes(view)));
    hashes
}

fn orientation_hashes(img: &DynamicImage) -> [u64; 5] {
    let mut hashes = [0; 5];
    let mut index = 0;
    each_orientation(img, |view| {
        hashes[index] = average_hash(view);
        index += 1;
    });
    hashes
}

fn each_orientation(img: &DynamicImage, mut visit: impl FnMut(&DynamicImage)) {
    visit(img);
    visit(&img.rotate90());
    visit(&img.rotate180());
    visit(&img.rotate270());
    visit(&img.fliph());
}

fn tile_hashes(img: &DynamicImage) -> Vec<u64> {
    let width = img.width().max(1);
    let height = img.height().max(1);
    let half_w = (width / 2).max(1);
    let half_h = (height / 2).max(1);
    let mut hashes = Vec::with_capacity(6);
    hashes.push(average_hash(img));
    for (x, y) in [
        (0, 0),
        (width / 2, 0),
        (0, height / 2),
        (width / 2, height / 2),
    ] {
        let tile_w = half_w.min(width - x).max(1);
        let tile_h = half_h.min(height - y).max(1);
        hashes.push(average_hash(&img.crop_imm(x, y, tile_w, tile_h)));
    }
    let center_x = width / 4;
    let center_y = height / 4;
    let center_w = half_w.min(width - center_x).max(1);
    let center_h = half_h.min(height - center_y).max(1);
    hashes.push(average_hash(
        &img.crop_imm(center_x, center_y, center_w, center_h),
    ));
    hashes
}

fn average_hash(img: &DynamicImage) -> u64 {
    let small = img
        .resize_exact(8, 8, image::imageops::FilterType::Triangle)
        .into_luma8();
    let sum: u32 = small.pixels().map(|pixel| u32::from(pixel.0[0])).sum();
    let average = sum / 64;
    let mut hash = 0u64;
    for (index, pixel) in small.pixels().enumerate() {
        if u32::from(pixel.0[0]) >= average {
            hash |= 1u64 << index;
        }
    }
    hash
}

fn match_percent(left: u64, right: u64) -> u8 {
    let hamming = (left ^ right).count_ones();
    (((64 - hamming) * 100) / 64) as u8
}

fn decode(path: &Path) -> Result<DynamicImage, SimilarError> {
    match image::open(path) {
        Ok(img) => Ok(img),
        Err(err) => decode_with_sips(path, &err.to_string()),
    }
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
            Err(err) => Err(decode_error(path, err.to_string())),
        },
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            let message = if detail.is_empty() {
                image_error.to_string()
            } else {
                detail.to_string()
            };
            Err(decode_error(path, message))
        }
        Err(err) => Err(decode_error(path, format!("{image_error}; {err}"))),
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
        "photo-tool-sips-{nanos}-{id}-{}.jpg",
        std::process::id()
    ))
}

fn decode_error(path: &Path, message: String) -> SimilarError {
    SimilarError::Decode {
        path: path.to_path_buf(),
        message,
    }
}
