use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::assemble_groups;
use crate::group::ScoredPhoto;
use crate::hash::{content_hash, ContentHash, ExactGroup, HashError};
use crate::similar::{decoded_image, similarity_percent};
use crate::store::{Store, StoreError};
use crate::walk::{list_files, FileEntry, WalkError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub files_seen: u64,
    pub files_hashed: u64,
    pub photos_compared: u64,
    pub skipped: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOutcome {
    pub scope_id: i64,
    pub stopped: bool,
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
    let files = list_files(&root)?;
    let mut progress = Progress::default();
    let mut hashed = Vec::new();
    let mut stopped = false;

    for file in files {
        if stop.load(Ordering::SeqCst) {
            stopped = true;
            break;
        }
        progress.files_seen += 1;
        if let Some(hash) = store.cached_hash(&file.path, file.size, file.modified_ms) {
            hashed.push((file, hash));
        } else {
            match content_hash(&file.path) {
                Ok(hash) => {
                    store.save_hash(&file.path, file.size, file.modified_ms, &hash)?;
                    progress.files_hashed += 1;
                    hashed.push((file, hash));
                }
                Err(HashError::Io { .. }) => {
                    progress.skipped += 1;
                }
            }
        }
        on_progress(progress);
    }
    if stop.load(Ordering::SeqCst) {
        stopped = true;
    }

    let readable = readable_files(&hashed, &mut progress);
    on_progress(progress);
    let exact = exact_groups_from_hashes(&readable);
    let photos = scored_photos(&readable);
    let compared = AtomicU64::new(0);
    let groups = assemble_groups(
        exact,
        &photos,
        |candidate, reference| match similarity_percent(candidate, reference) {
            Ok(percent) => {
                compared.fetch_add(1, Ordering::Relaxed);
                Some(percent)
            }
            Err(_) => None,
        },
    );
    progress.photos_compared = compared.load(Ordering::Relaxed);

    let (scope_id, members) = store.write_scan(&root, &groups, progress, stopped)?;
    write_thumbnails(store, scope_id, &members)?;
    Ok(ScanOutcome { scope_id, stopped })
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

fn scored_photos(files: &[(FileEntry, ContentHash)]) -> Vec<ScoredPhoto> {
    let mut photos = Vec::new();
    for (file, hash) in files {
        if !is_photo(&file.path) {
            continue;
        }
        photos.push(ScoredPhoto {
            path: file.path.clone(),
            size: file.size,
            hash: hash.clone(),
        });
    }
    photos
}

fn is_photo(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "tif" | "tiff" | "heic" | "heif" | "bmp" | "dng"
    )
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
        if !is_photo(path) {
            continue;
        }
        let Ok(image) = decoded_image(path) else {
            continue;
        };
        std::fs::create_dir_all(&dir).map_err(|err| ScanError::Io {
            path: dir.clone(),
            message: err.to_string(),
        })?;
        let dest = dir.join(format!("{file_id}.jpg"));
        image
            .thumbnail(320, 320)
            .save(&dest)
            .map_err(|err| ScanError::Io {
                path: dest,
                message: err.to_string(),
            })?;
    }
    Ok(())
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
