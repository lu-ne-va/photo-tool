use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use image::DynamicImage;

use crate::hash::{content_hash, prefix_hash, ContentHash, ExactGroup, HashError};
use crate::similar::SimilarError;
use crate::store::{Store, StoreError};
use crate::walk::{list_files_with_skips, FileEntry, WalkError};
use crate::{
    color_percent, groups_from_exact, lookalike_score, photo_features,
    with_lookalike_matches_until, with_name_matches, LookalikePhoto, NameCandidate, PhotoFeatures,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub files_seen: u64,
    pub files_hashed: u64,
    pub photos_compared: u64,
    /// Photos whose lookalike pairs have all been scored.
    pub photos_matched: u64,
    pub skipped: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOutcome {
    pub scope_id: i64,
    pub stopped: bool,
    /// Why new photos could not be embedded. Exact and name groups are still
    /// written, and photos with cached embeddings still join as lookalikes.
    pub lookalike_unavailable: Option<String>,
}

#[derive(Debug)]
pub enum ScanError {
    Walk(WalkError),
    Store(StoreError),
    Io { path: PathBuf, message: String },
}

pub fn run_scan(
    store: &Store,
    root: &Path,
    stop: &AtomicBool,
    on_progress: impl Fn(Progress),
) -> Result<ScanOutcome, ScanError> {
    let root = std::fs::canonicalize(root).map_err(|err| ScanError::Io {
        path: root.to_path_buf(),
        message: err.to_string(),
    })?;
    let listed = list_files_with_skips(&root)?;
    let mut progress = Progress {
        skipped: listed.skipped,
        ..Progress::default()
    };
    on_progress(progress);
    let (hashed, confirmed, mut stopped) =
        hash_files(store, listed.files, stop, &mut progress, &on_progress)?;
    if stop.load(Ordering::SeqCst) {
        stopped = true;
    }

    let readable = readable_files(&hashed, &mut progress);
    on_progress(progress);
    let exact_files: Vec<_> = if stopped {
        readable
            .iter()
            .filter(|(file, _)| confirmed.contains(&file.path))
            .cloned()
            .collect()
    } else {
        readable.clone()
    };
    let exact = exact_groups_from_hashes(&exact_files);
    let photos: Vec<NameCandidate> = exact_files
        .iter()
        .filter(|(file, _)| is_photo(&file.path))
        .map(|(file, _)| NameCandidate {
            path: file.path.clone(),
            size: file.size,
        })
        .collect();
    let mut groups = with_name_matches(groups_from_exact(exact), &photos);
    let Embedded {
        features: embedded,
        unavailable: lookalike_unavailable,
    } = embed_photos(
        store,
        &exact_files,
        stop,
        &mut progress,
        &mut stopped,
        &on_progress,
    )?;
    let lookalikes: Vec<LookalikePhoto> = photos
        .iter()
        .filter(|photo| embedded.contains_key(&photo.path))
        .map(|photo| LookalikePhoto {
            path: photo.path.clone(),
            size: photo.size,
        })
        .collect();
    let matched = with_lookalike_matches_until(
        groups,
        &lookalikes,
        |candidate, reference| {
            let candidate = embedded.get(candidate)?;
            let reference = embedded.get(reference)?;
            Some((
                lookalike_score(candidate, reference),
                color_percent(&candidate.color, &reference.color),
            ))
        },
        stop,
        |photos| {
            progress.photos_matched = photos;
            on_progress(progress);
        },
    );
    stopped |= matched.stopped;
    groups = matched.groups;

    let (scope_id, members) = store.write_scan(&root, &groups, progress, stopped)?;
    if !stopped {
        write_thumbnails(store, scope_id, &members)?;
    }
    Ok(ScanOutcome {
        scope_id,
        stopped,
        lookalike_unavailable,
    })
}

/// Size, then a 4096-byte prefix. A full BLAKE3 runs only when that prefix matches
/// another file of the same size, and only that full hash is cached. `files_hashed`
/// counts those full runs. A later scan of an unchanged file is a cache hit.
fn hash_files(
    store: &Store,
    files: Vec<FileEntry>,
    stop: &AtomicBool,
    progress: &mut Progress,
    on_progress: &impl Fn(Progress),
) -> Result<(Vec<(FileEntry, ContentHash)>, HashSet<PathBuf>, bool), ScanError> {
    let mut stopped = false;
    let mut hashed = Vec::new();
    let mut confirmed = HashSet::new();
    let mut cached_by_size: HashMap<u64, Vec<FileEntry>> = HashMap::new();
    let mut pending: HashMap<(u64, String), Vec<FileEntry>> = HashMap::new();

    for file in files {
        if stop.load(Ordering::SeqCst) {
            stopped = true;
            break;
        }
        progress.files_seen += 1;
        if let Some(hash) = store.cached_hash(&file.path, file.size, file.modified_ms) {
            cached_by_size
                .entry(file.size)
                .or_default()
                .push(file.clone());
            hashed.push((file, hash));
        } else {
            match prefix_hash(&file.path) {
                Ok(prefix) => {
                    pending.entry((file.size, prefix.0)).or_default().push(file);
                }
                Err(HashError::Io { .. }) => progress.skipped += 1,
            }
        }
        on_progress(*progress);
    }

    let mut halt = false;
    for ((size, prefix), group) in pending {
        if halt || stop.load(Ordering::SeqCst) {
            stopped = true;
            break;
        }
        let confirm = group.len() >= 2 || prefix_matches_cached(&cached_by_size, size, &prefix);
        if !confirm {
            let hash = ContentHash(prefix);
            for file in group {
                hashed.push((file, hash.clone()));
            }
            continue;
        }
        for file in group {
            if stop.load(Ordering::SeqCst) {
                stopped = true;
                halt = true;
                break;
            }
            match content_hash(&file.path) {
                Ok(hash) => {
                    store.save_hash(&file.path, file.size, file.modified_ms, &hash)?;
                    progress.files_hashed += 1;
                    confirmed.insert(file.path.clone());
                    hashed.push((file, hash));
                }
                Err(HashError::Io { .. }) => progress.skipped += 1,
            }
            on_progress(*progress);
        }
    }
    if stop.load(Ordering::SeqCst) {
        stopped = true;
    }
    Ok((hashed, confirmed, stopped))
}

fn prefix_matches_cached(
    cached_by_size: &HashMap<u64, Vec<FileEntry>>,
    size: u64,
    prefix: &str,
) -> bool {
    let Some(cached) = cached_by_size.get(&size) else {
        return false;
    };
    cached
        .iter()
        .any(|file| matches!(prefix_hash(&file.path), Ok(hash) if hash.0 == prefix))
}

/// Opens each file and drops the handle without reading bytes. Cache hits keep the
/// stored BLAKE3. An open failure is skipped so one unreadable file does not abort the scan.
fn readable_files(
    hashed: &[(FileEntry, ContentHash)],
    progress: &mut Progress,
) -> Vec<(FileEntry, ContentHash)> {
    let mut readable = Vec::with_capacity(hashed.len());
    for (file, hash) in hashed {
        match File::open(&file.path) {
            Ok(opened) => {
                drop(opened);
                readable.push((file.clone(), hash.clone()));
            }
            Err(_) => progress.skipped += 1,
        }
    }
    readable
}

fn exact_groups_from_hashes(files: &[(FileEntry, ContentHash)]) -> Vec<ExactGroup> {
    let mut by_key: HashMap<(u64, &str), Vec<PathBuf>> = HashMap::new();
    for (file, hash) in files {
        by_key
            .entry((file.size, hash.0.as_str()))
            .or_default()
            .push(file.path.clone());
    }
    let mut groups = Vec::new();
    for ((size, hash), mut paths) in by_key {
        if paths.len() < 2 {
            continue;
        }
        paths.sort();
        groups.push(ExactGroup {
            hash: ContentHash(hash.to_string()),
            size,
            paths,
        });
    }
    groups.sort_by(|left, right| left.paths[0].cmp(&right.paths[0]));
    groups
}

struct Embedded {
    features: HashMap<PathBuf, PhotoFeatures>,
    unavailable: Option<String>,
}

/// Cache or compute one embedding per photo. `photos_compared` counts each photo
/// visited, including a cache hit, so a stop mid-loop keeps the embeddings so far.
/// A photo that fails to decode or to run through the model is skipped. Once the
/// model is unavailable, only cache hits are used.
fn embed_photos(
    store: &Store,
    files: &[(FileEntry, ContentHash)],
    stop: &AtomicBool,
    progress: &mut Progress,
    stopped: &mut bool,
    on_progress: &impl Fn(Progress),
) -> Result<Embedded, ScanError> {
    let mut embedded = HashMap::new();
    let mut unavailable = None;
    for (file, _) in files {
        if stop.load(Ordering::SeqCst) {
            *stopped = true;
            break;
        }
        if !is_photo(&file.path) {
            continue;
        }
        progress.photos_compared += 1;
        if let Some(features) = store.cached_embedding(&file.path, file.size, file.modified_ms) {
            embedded.insert(file.path.clone(), features);
        } else if unavailable.is_none() {
            match photo_features(&file.path) {
                Ok(features) => {
                    store.save_embedding(&file.path, file.size, file.modified_ms, &features)?;
                    embedded.insert(file.path.clone(), features);
                }
                Err(SimilarError::Io { .. }) => progress.skipped += 1,
                Err(SimilarError::Model(message)) => {
                    eprintln!("lookalike skipped {}: {message}", file.path.display());
                    progress.skipped += 1;
                }
                Err(SimilarError::ModelUnavailable(message)) => {
                    eprintln!("lookalike matching unavailable: {message}");
                    unavailable = Some(message);
                }
            }
        }
        on_progress(*progress);
    }
    if stop.load(Ordering::SeqCst) {
        *stopped = true;
    }
    Ok(Embedded {
        features: embedded,
        unavailable,
    })
}

const GENERATED_WIDTH: u32 = 500;

fn browser_shows_image(path: &Path) -> bool {
    matches!(
        extension(path).as_deref(),
        Some("jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp")
    )
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
}

fn is_photo(path: &Path) -> bool {
    let Some(ext) = extension(path) else {
        return false;
    };
    matches!(
        ext.as_str(),
        "jpg"
            | "jpeg"
            | "png"
            | "gif"
            | "webp"
            | "tif"
            | "tiff"
            | "heic"
            | "heif"
            | "bmp"
            | "dng"
            | "cr2"
            | "cr3"
            | "nef"
            | "nrw"
            | "arw"
            | "srf"
            | "sr2"
            | "raf"
            | "orf"
            | "rw2"
            | "raw"
            | "pef"
            | "srw"
            | "x3f"
            | "erf"
            | "mrw"
            | "dcr"
            | "kdc"
            | "3fr"
            | "fff"
            | "iiq"
            | "rwl"
            | "mos"
            | "mef"
            | "cap"
    )
}

#[cfg(test)]
mod tests {
    use super::is_photo;
    use std::path::Path;

    #[test]
    fn raw_extension_is_eligible_to_be_scored() {
        assert!(is_photo(Path::new("IMG_0001.CR2")));
        assert!(is_photo(Path::new("photo.nef")));
        assert!(is_photo(Path::new("photo.arw")));
        assert!(is_photo(Path::new("photo.raf")));
        assert!(is_photo(Path::new("photo.orf")));
        assert!(is_photo(Path::new("photo.rw2")));
        assert!(!is_photo(Path::new("notes.txt")));
    }
}

fn decoded_image(path: &Path) -> Result<DynamicImage, ScanError> {
    match image::open(path) {
        Ok(img) => Ok(img),
        Err(err) => decode_with_sips(path, &err.to_string()),
    }
}

fn decode_with_sips(path: &Path, image_error: &str) -> Result<DynamicImage, ScanError> {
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

fn decode_error(path: &Path, message: String) -> ScanError {
    ScanError::Io {
        path: path.to_path_buf(),
        message,
    }
}

fn write_thumbnails(
    store: &Store,
    scope_id: i64,
    members: &[(i64, PathBuf)],
) -> Result<(), ScanError> {
    let dir = thumbnail_dir(store.database_path(), scope_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|err| ScanError::Io {
            path: dir.clone(),
            message: err.to_string(),
        })?;
    }
    for (file_id, path) in members {
        if browser_shows_image(path) || !is_photo(path) {
            continue;
        }
        let _ = ensure_thumbnail(store.database_path(), scope_id, *file_id, path);
    }
    Ok(())
}

pub fn ensure_thumbnail(
    database: &Path,
    scope_id: i64,
    member_id: i64,
    source: &Path,
) -> Result<PathBuf, ScanError> {
    if browser_shows_image(source) {
        if source.is_file() {
            return Ok(source.to_path_buf());
        }
        return Err(ScanError::Io {
            path: source.to_path_buf(),
            message: "photo is missing".to_string(),
        });
    }
    let dest = thumbnail_dir(database, scope_id).join(format!("{member_id}.jpg"));
    if dest.is_file() {
        return Ok(dest);
    }
    if !is_photo(source) {
        return Err(ScanError::Io {
            path: source.to_path_buf(),
            message: "not a photo".to_string(),
        });
    }
    let image = generated_preview(decoded_image(source)?);
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| ScanError::Io {
                path: parent.to_path_buf(),
                message: err.to_string(),
            })?;
        }
    }
    image.save(&dest).map_err(|err| ScanError::Io {
        path: dest.clone(),
        message: err.to_string(),
    })?;
    Ok(dest)
}

fn generated_preview(image: DynamicImage) -> DynamicImage {
    if image.width() <= GENERATED_WIDTH {
        return image;
    }
    let height = u64::from(image.height()) * u64::from(GENERATED_WIDTH) / u64::from(image.width());
    let height = u32::try_from(height).unwrap_or(1).max(1);
    image.resize(
        GENERATED_WIDTH,
        height,
        image::imageops::FilterType::Triangle,
    )
}

fn thumbnail_dir(database: &Path, scope_id: i64) -> PathBuf {
    let parent = match database.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    parent.join(scope_id.to_string())
}

impl From<WalkError> for ScanError {
    fn from(err: WalkError) -> Self {
        ScanError::Walk(err)
    }
}

impl From<StoreError> for ScanError {
    fn from(err: StoreError) -> Self {
        ScanError::Store(err)
    }
}
