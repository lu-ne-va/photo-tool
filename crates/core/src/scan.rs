use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use image::DynamicImage;

use crate::hash::{content_hash, prefix_hash, ContentHash, ExactGroup, HashError};
use crate::similar::{LookalikeThresholds, SimilarError};
use crate::store::{Store, StoreError};
use crate::walk::{list_files_with_skips_progress, FileEntry, WalkError};
use crate::{
    color_percent, groups_from_exact, lookalike_score, photo_features,
    with_lookalike_matches_until, with_name_matches_progress, LookalikePhoto, NameCandidate,
    PhotoFeatures,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchOptions {
    pub match_names: bool,
    pub match_lookalikes: bool,
    pub lookalike: LookalikeThresholds,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self {
            match_names: true,
            match_lookalikes: true,
            lookalike: LookalikeThresholds::default(),
        }
    }
}

impl MatchOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !self.match_lookalikes {
            return Ok(());
        }
        let t = &self.lookalike;
        for (label, value) in [
            ("Structure join", t.structure_join),
            ("Color soft bar", t.color_soft),
            ("Structure color-waive", t.structure_color_waive),
        ] {
            if value > 100 {
                return Err(format!("{label} must be between 0 and 100 (got {value})"));
            }
        }
        if t.structure_color_waive < t.structure_join {
            return Err(format!(
                "Structure color-waive must be at least Structure join ({} < {})",
                t.structure_color_waive, t.structure_join
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScanStage {
    #[default]
    Listing,
    Reading,
    Hashing,
    Naming,
    Embedding,
    Matching,
    Saving,
    Thumbnails,
}

impl ScanStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Listing => "listing",
            Self::Reading => "reading",
            Self::Hashing => "hashing",
            Self::Naming => "naming",
            Self::Embedding => "embedding",
            Self::Matching => "matching",
            Self::Saving => "saving",
            Self::Thumbnails => "thumbnails",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub files_seen: u64,
    pub files_hashed: u64,
    pub photos_compared: u64,
    /// Photos whose lookalike pairs have all been scored.
    pub photos_matched: u64,
    pub skipped: u64,
    pub stage: ScanStage,
    pub stage_done: u64,
    pub stage_total: u64,
    pub skip_naming: bool,
    pub skip_lookalikes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOutcome {
    pub scan_id: i64,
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
    options: &MatchOptions,
    stop: &AtomicBool,
    on_progress: impl Fn(Progress),
) -> Result<ScanOutcome, ScanError> {
    let root = std::fs::canonicalize(root).map_err(|err| ScanError::Io {
        path: root.to_path_buf(),
        message: err.to_string(),
    })?;
    let mut progress = Progress {
        skip_naming: !options.match_names,
        skip_lookalikes: !options.match_lookalikes,
        ..Progress::default()
    };
    let listed = list_files_with_skips_progress(&root, &mut |found| {
        progress.stage = ScanStage::Listing;
        progress.stage_done = found;
        progress.stage_total = 0;
        on_progress(progress);
    })?;
    progress.skipped = listed.skipped;
    progress.stage = ScanStage::Reading;
    progress.stage_done = 0;
    progress.stage_total = listed.files.len() as u64;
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
    let mut groups = groups_from_exact(exact);
    if options.match_names {
        progress.stage = ScanStage::Naming;
        progress.stage_done = 0;
        progress.stage_total = photos.len() as u64;
        on_progress(progress);
        groups = with_name_matches_progress(groups, &photos, &mut |done| {
            progress.stage_done = done;
            on_progress(progress);
        });
    }

    let mut lookalike_unavailable = None;
    if options.match_lookalikes {
        let photo_total = exact_files
            .iter()
            .filter(|(file, _)| is_photo(&file.path))
            .count() as u64;
        progress.stage = ScanStage::Embedding;
        progress.stage_done = 0;
        progress.stage_total = photo_total;
        on_progress(progress);
        let Embedded {
            features: embedded,
            unavailable,
        } = embed_photos(
            store,
            &exact_files,
            stop,
            &mut progress,
            &mut stopped,
            &on_progress,
        )?;
        lookalike_unavailable = unavailable;
        let lookalikes: Vec<LookalikePhoto> = photos
            .iter()
            .filter(|photo| embedded.contains_key(&photo.path))
            .map(|photo| LookalikePhoto {
                path: photo.path.clone(),
                size: photo.size,
            })
            .collect();
        progress.stage = ScanStage::Matching;
        progress.stage_done = 0;
        progress.stage_total = lookalikes.len() as u64;
        on_progress(progress);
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
            &options.lookalike,
            stop,
            |photos| {
                progress.photos_matched = photos;
                progress.stage_done = photos;
                on_progress(progress);
            },
        );
        stopped |= matched.stopped;
        groups = matched.groups;
    }

    progress.stage = ScanStage::Saving;
    progress.stage_done = 1;
    progress.stage_total = 1;
    on_progress(progress);
    let (scan_id, members) = store.write_scan(&root, &groups, options, progress, stopped)?;
    if !stopped {
        write_thumbnails(store, scan_id, &members, &mut |done, total| {
            progress.stage = ScanStage::Thumbnails;
            progress.stage_done = done;
            progress.stage_total = total;
            on_progress(progress);
        })?;
        if stop.load(Ordering::SeqCst) {
            stopped = true;
        } else {
            store.mark_scan_complete(scan_id)?;
        }
    }
    Ok(ScanOutcome {
        scan_id,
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

    let read_total = files.len() as u64;
    progress.stage = ScanStage::Reading;
    progress.stage_total = read_total;
    for file in files {
        if stop.load(Ordering::SeqCst) {
            stopped = true;
            break;
        }
        progress.files_seen += 1;
        progress.stage_done = progress.files_seen;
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

    let hash_total: u64 = pending
        .iter()
        .map(|((size, prefix), group)| {
            let confirm = group.len() >= 2 || prefix_matches_cached(&cached_by_size, *size, prefix);
            if confirm {
                group.len() as u64
            } else {
                0
            }
        })
        .sum();
    progress.stage = ScanStage::Hashing;
    progress.stage_done = 0;
    progress.stage_total = hash_total;
    on_progress(*progress);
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
                    progress.stage_done = progress.files_hashed;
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
        progress.stage_done = progress.photos_compared;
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

fn is_video(path: &Path) -> bool {
    let Some(ext) = extension(path) else {
        return false;
    };
    matches!(
        ext.as_str(),
        "mov" | "mp4" | "m4v" | "avi" | "mkv" | "webm" | "mpg" | "mpeg" | "3gp" | "mts" | "m2ts"
    )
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
    use super::{command_output, is_photo, is_video};
    use std::path::Path;
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[test]
    fn raw_extension_is_eligible_to_be_scored() {
        assert!(is_photo(Path::new("IMG_0001.CR2")));
        assert!(is_photo(Path::new("photo.nef")));
        assert!(is_photo(Path::new("photo.arw")));
        assert!(is_photo(Path::new("photo.raf")));
        assert!(is_photo(Path::new("photo.orf")));
        assert!(is_photo(Path::new("photo.rw2")));
        assert!(!is_photo(Path::new("notes.txt")));
        assert!(is_video(Path::new("clip.MOV")));
        assert!(is_video(Path::new("clip.m4v")));
        assert!(!is_video(Path::new("photo.jpg")));
    }

    #[test]
    fn a_thumbnail_command_stops_when_it_runs_too_long() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let started = Instant::now();
        let result = command_output(&mut command, Duration::from_millis(200));
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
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
    scan_id: i64,
    members: &[(i64, PathBuf)],
    on_progress: &mut impl FnMut(u64, u64),
) -> Result<(), ScanError> {
    let database = store.database_path();
    let dir = thumbnail_dir(database, scan_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|err| ScanError::Io {
            path: dir.clone(),
            message: err.to_string(),
        })?;
    }
    let targets: Vec<(i64, &Path)> = members
        .iter()
        .filter(|(_, path)| (is_photo(path) || is_video(path)) && !browser_shows_image(path))
        .map(|(file_id, path)| (*file_id, path.as_path()))
        .collect();
    let total = targets.len() as u64;
    on_progress(0, total);
    if targets.is_empty() {
        return Ok(());
    }

    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism()
        .map_or(1, |count| count.get())
        .min(targets.len());
    thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel();
        for _ in 0..workers {
            let sender = sender.clone();
            let next = &next;
            let targets = &targets;
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= targets.len() {
                        break;
                    }
                    let (file_id, path) = targets[index];
                    let _ = ensure_thumbnail(database, scan_id, file_id, path);
                    if sender.send(()).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut done = 0u64;
        for _ in receiver {
            done += 1;
            on_progress(done, total);
        }
    });
    Ok(())
}

pub fn ensure_thumbnail(
    database: &Path,
    scan_id: i64,
    member_id: i64,
    source: &Path,
) -> Result<PathBuf, ScanError> {
    let dest = thumbnail_dir(database, scan_id).join(format!("{member_id}.jpg"));
    if dest.is_file() {
        return Ok(dest);
    }
    let marker = failed_thumbnail(&dest);
    if marker.is_file() {
        return Err(decode_error(source, "no preview".to_string()));
    }
    if !source.is_file() {
        return Err(ScanError::Io {
            path: source.to_path_buf(),
            message: "photo is missing".to_string(),
        });
    }
    if !is_photo(source) && !is_video(source) {
        return Err(ScanError::Io {
            path: source.to_path_buf(),
            message: "not a photo".to_string(),
        });
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|err| ScanError::Io {
                path: parent.to_path_buf(),
                message: err.to_string(),
            })?;
        }
    }
    if is_video(source) {
        return finish_thumbnail(source, &dest, write_video_poster(source, &dest).map(|()| dest.clone()));
    }
    if write_thumbnail_with_sips(source, &dest).is_ok() {
        return Ok(dest);
    }
    if browser_shows_image(source) {
        return finish_thumbnail(source, &dest, Err(decode_error(source, "thumbnail failed".to_string())));
    }
    let saved = (|| {
        let image = generated_preview(decoded_image(source)?);
        image.save(&dest).map_err(|err| ScanError::Io {
            path: dest.clone(),
            message: err.to_string(),
        })?;
        Ok(dest.clone())
    })();
    finish_thumbnail(source, &dest, saved)
}

fn finish_thumbnail(
    source: &Path,
    dest: &Path,
    result: Result<PathBuf, ScanError>,
) -> Result<PathBuf, ScanError> {
    if result.is_err() {
        let _ = std::fs::write(failed_thumbnail(dest), b"");
    }
    result.map_err(|_| decode_error(source, "no preview".to_string()))
}

fn failed_thumbnail(dest: &Path) -> PathBuf {
    dest.with_extension("failed")
}

const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(60);

fn command_output(command: &mut Command, limit: Duration) -> std::io::Result<std::process::Output> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "thumbnail timed out",
            ));
        }
        thread::sleep(Duration::from_millis(100));
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    if let Some(pipe) = stdout.as_mut() {
        pipe.read_to_end(&mut out)?;
    }
    if let Some(pipe) = stderr.as_mut() {
        pipe.read_to_end(&mut err)?;
    }
    Ok(std::process::Output {
        status,
        stdout: out,
        stderr: err,
    })
}

fn write_video_poster(source: &Path, dest: &Path) -> Result<(), ScanError> {
    let temp = temp_jpeg_path().with_extension("dir");
    std::fs::create_dir_all(&temp).map_err(|err| ScanError::Io {
        path: temp.clone(),
        message: err.to_string(),
    })?;
    let mut command = Command::new("qlmanage");
    command
        .args(["-t", "-s"])
        .arg(GENERATED_WIDTH.to_string())
        .arg("-o")
        .arg(&temp)
        .arg(source);
    let generated = command_output(&mut command, THUMBNAIL_TIMEOUT);
    let png = match generated {
        Ok(output) if output.status.success() => first_png(&temp),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let _ = std::fs::remove_dir_all(&temp);
            return Err(decode_error(
                source,
                if stderr.trim().is_empty() {
                    "video preview failed".to_string()
                } else {
                    stderr.trim().to_string()
                },
            ));
        }
        Err(err) => {
            let _ = std::fs::remove_dir_all(&temp);
            return Err(decode_error(source, err.to_string()));
        }
    };
    let Some(png) = png else {
        let _ = std::fs::remove_dir_all(&temp);
        return Err(decode_error(source, "video preview failed".to_string()));
    };
    let written = write_thumbnail_with_sips(&png, dest);
    let _ = std::fs::remove_dir_all(&temp);
    written
}

fn first_png(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if extension(&path).as_deref() == Some("png") {
            return Some(path);
        }
    }
    None
}

fn write_thumbnail_with_sips(source: &Path, dest: &Path) -> Result<(), ScanError> {
    let max = GENERATED_WIDTH.to_string();
    let mut command = Command::new("sips");
    command
        .args(["-Z", &max, "-s", "format", "jpeg"])
        .arg(source)
        .arg("--out")
        .arg(dest);
    let converted = command_output(&mut command, THUMBNAIL_TIMEOUT);
    match converted {
        Ok(output) if output.status.success() && dest.is_file() => Ok(()),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            Err(decode_error(
                source,
                if detail.is_empty() {
                    "sips thumbnail failed".to_string()
                } else {
                    detail.to_string()
                },
            ))
        }
        Err(err) => Err(decode_error(source, err.to_string())),
    }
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

fn thumbnail_dir(database: &Path, scan_id: i64) -> PathBuf {
    let parent = match database.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    parent.join(scan_id.to_string())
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
