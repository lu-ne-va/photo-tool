use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::assemble_groups;
use crate::group::ScoredPhoto;
use crate::hash::{content_hash, prefix_hash, ContentHash, ExactGroup, HashError};
use crate::similar::{decoded_image, photo_print, print_percent, PhotoPrint};
use crate::store::{Store, StoreError};
use crate::walk::{list_files_with_skips, FileEntry, WalkError};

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
    let listed = list_files_with_skips(&root)?;
    let mut progress = Progress {
        skipped: listed.skipped,
        ..Progress::default()
    };
    on_progress(progress);
    let (hashed, mut stopped) = hash_files(store, listed.files, stop, &mut progress, &on_progress)?;
    if stop.load(Ordering::SeqCst) {
        stopped = true;
    }

    let readable = readable_files(&hashed, &mut progress);
    on_progress(progress);
    let exact = exact_groups_from_hashes(&readable);
    let photos = scored_photos(&readable);
    let mut prints: HashMap<PathBuf, PhotoPrint> = HashMap::new();
    for photo in &photos {
        if stop.load(Ordering::SeqCst) {
            stopped = true;
            break;
        }
        if let Ok(print) = photo_print(&photo.path) {
            prints.insert(photo.path.clone(), print);
        }
        progress.photos_compared += 1;
        on_progress(progress);
    }
    let photos_for_groups: Vec<_> = if stopped {
        photos
            .iter()
            .filter(|photo| prints.contains_key(&photo.path))
            .cloned()
            .collect()
    } else {
        photos
    };
    let groups = assemble_groups(exact, &photos_for_groups, |candidate, reference| {
        match (prints.get(candidate), prints.get(reference)) {
            (Some(left), Some(right)) => Some(print_percent(left, right)),
            _ => None,
        }
    });

    let (scope_id, members) = store.write_scan(&root, &groups, progress, stopped)?;
    write_thumbnails(store, scope_id, &members)?;
    Ok(ScanOutcome { scope_id, stopped })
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
) -> Result<(Vec<(FileEntry, ContentHash)>, bool), ScanError> {
    let mut stopped = false;
    let mut hashed = Vec::new();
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
    Ok((hashed, stopped))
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

pub fn ensure_thumbnail(
    database: &Path,
    scope_id: i64,
    member_id: i64,
    source: &Path,
) -> Result<PathBuf, ScanError> {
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
    let image = decoded_image(source).map_err(|err| match err {
        crate::similar::SimilarError::Decode { path, message } => ScanError::Io { path, message },
    })?;
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| ScanError::Io {
                path: parent.to_path_buf(),
                message: err.to_string(),
            })?;
        }
    }
    image
        .thumbnail(320, 320)
        .save(&dest)
        .map_err(|err| ScanError::Io {
            path: dest.clone(),
            message: err.to_string(),
        })?;
    Ok(dest)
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
