use core::{list_files, open_store, run_scan, Group, MemberKind};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};
use std::fs::{self, File};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

struct UnlockOnDrop(PathBuf);

impl Drop for UnlockOnDrop {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o644));
    }
}

struct TempDir {
    base: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("photo-tool-scan-{label}-{nanos}-{id}"));
        fs::create_dir_all(&base).unwrap();
        Self { base }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.join(rel)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn save_jpeg(img: &RgbImage, path: &Path, quality: u8) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let file = File::create(path).unwrap();
    let mut encoder = JpegEncoder::new_with_quality(file, quality);
    encoder
        .encode(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
}

/// Black field with a white center half. The whole frame does not resemble that center.
fn photo() -> RgbImage {
    RgbImage::from_fn(256, 256, |x, y| {
        let center = (64..192).contains(&x) && (64..192).contains(&y);
        if center {
            Rgb([255, 255, 255])
        } else {
            Rgb([0, 0, 0])
        }
    })
}

fn checkerboard() -> RgbImage {
    RgbImage::from_fn(256, 256, |x, y| {
        if ((x / 32) + (y / 32)).is_multiple_of(2) {
            Rgb([0, 0, 0])
        } else {
            Rgb([255, 255, 255])
        }
    })
}

fn has_exact_pair(groups: &[Group], name: &str) -> bool {
    groups.iter().any(|group| {
        let exact: Vec<_> = group
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Exact && member.percent == 100)
            .collect();
        exact.len() >= 2 && exact.iter().any(|member| member.path.ends_with(name))
    })
}

fn member_percent(groups: &[Group], name: &str) -> u8 {
    groups
        .iter()
        .find_map(|group| {
            group
                .members
                .iter()
                .find(|member| member.path.ends_with(name))
                .map(|member| member.percent)
        })
        .unwrap_or(0)
}

#[test]
fn scan_groups_fixture_and_skips_unreadable_and_shortcut() {
    let dir = TempDir::new("fixture");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();

    let source = photo();
    let photo_path = root.join("photo.jpg");
    let photo_copy = root.join("photo-b.jpg");
    save_jpeg(&source, &photo_path, 95);
    save_jpeg(&source, &photo_copy, 95);
    // Keep the identical pair strictly larger than the lookalikes so it stays the reference.
    let padding = vec![0u8; 256 * 1024];
    for path in [&photo_path, &photo_copy] {
        let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
        std::io::Write::write_all(&mut file, &padding).unwrap();
    }

    save_jpeg(&source, &root.join("recompressed.jpg"), 40);
    save_jpeg(
        &image::imageops::rotate90(&source),
        &root.join("turned.jpg"),
        95,
    );
    let crop_img = image::imageops::crop_imm(&source, 64, 64, 128, 128).to_image();
    save_jpeg(&crop_img, &root.join("crop.jpg"), 95);
    save_jpeg(&checkerboard(), &root.join("checker.jpg"), 95);

    fs::write(root.join("movie.mp4"), b"same-movie-bytes").unwrap();
    fs::write(root.join("movie-b.mp4"), b"same-movie-bytes").unwrap();
    fs::write(root.join("note.txt"), b"same-note").unwrap();
    fs::write(root.join("note-b.txt"), b"same-note").unwrap();

    let outside = dir.path("outside.jpg");
    fs::write(&outside, fs::read(&photo_path).unwrap()).unwrap();
    symlink(&outside, root.join("outside.jpg")).unwrap();

    let locked = root.join("locked.bin");
    fs::write(&locked, b"cannot-read").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let _unlock = UnlockOnDrop(locked);

    let db = dir.path("db").join("cache.sqlite");
    let store = open_store(&db).unwrap();
    let outcome = run_scan(&store, &root, &AtomicBool::new(false), |_| {}).unwrap();

    assert!(!outcome.stopped);
    let groups = store.groups(outcome.scope_id).unwrap();
    assert!(has_exact_pair(&groups, "photo.jpg"));
    assert!(has_exact_pair(&groups, "movie.mp4"));
    assert!(has_exact_pair(&groups, "note.txt"));
    assert!(member_percent(&groups, "crop.jpg") >= 70);
    assert!(member_percent(&groups, "turned.jpg") >= 70);
    assert!(member_percent(&groups, "recompressed.jpg") >= 70);
    assert!(!groups.iter().any(|group| group
        .members
        .iter()
        .any(|member| member.path.ends_with("checker.jpg"))));
    assert!(!groups.iter().any(|group| group
        .members
        .iter()
        .any(|member| member.path.ends_with("outside.jpg"))));
    assert!(store.progress(outcome.scope_id).unwrap().skipped >= 1);
    let thumbs = jpeg_thumbnails(&db, outcome.scope_id);
    assert!(
        !thumbs.is_empty(),
        "decoded photo thumbnail missing beside the database"
    );
    assert!(image::open(&thumbs[0]).is_ok());
}

#[test]
fn unchanged_file_is_not_hashed_again() {
    let dir = TempDir::new("cache");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("same.txt"), b"hello").unwrap();
    let store = open_store(&dir.path("cache.sqlite")).unwrap();

    run_scan(&store, &root, &AtomicBool::new(false), |_| {}).unwrap();
    let hashed = Arc::new(AtomicU64::new(0));
    let hashed_progress = Arc::clone(&hashed);
    run_scan(&store, &root, &AtomicBool::new(false), |progress| {
        hashed_progress.store(progress.files_hashed, Ordering::SeqCst);
    })
    .unwrap();
    assert_eq!(hashed.load(Ordering::SeqCst), 0);
}

#[test]
fn cached_unreadable_file_is_skipped_and_readable_groups_remain() {
    let dir = TempDir::new("cached-unreadable");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("keep-a.txt"), b"same-note").unwrap();
    fs::write(root.join("keep-b.txt"), b"same-note").unwrap();
    let locked = root.join("locked.txt");
    fs::write(&locked, b"was-readable").unwrap();
    let store = open_store(&dir.path("cache.sqlite")).unwrap();

    run_scan(&store, &root, &AtomicBool::new(false), |_| {}).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let _unlock = UnlockOnDrop(locked);

    let hashed = Arc::new(AtomicU64::new(0));
    let hashed_progress = Arc::clone(&hashed);
    let outcome = run_scan(&store, &root, &AtomicBool::new(false), |progress| {
        hashed_progress.store(progress.files_hashed, Ordering::SeqCst);
    })
    .unwrap();
    assert_eq!(hashed.load(Ordering::SeqCst), 0);
    assert!(store.progress(outcome.scope_id).unwrap().skipped >= 1);
    let groups = store.groups(outcome.scope_id).unwrap();
    assert!(has_exact_pair(&groups, "keep-a.txt"));
    assert!(!groups.iter().any(|group| group
        .members
        .iter()
        .any(|member| member.path.ends_with("locked.txt"))));
}

#[test]
fn photo_decoded_only_through_sips_gets_a_jpeg_thumbnail() {
    let dir = TempDir::new("tiff-thumb");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let jpeg = dir.path("source.jpg");
    save_jpeg(&photo(), &jpeg, 95);
    let tiff = root.join("shot-a.tiff");
    let converted = std::process::Command::new("sips")
        .args(["-s", "format", "tiff"])
        .arg(&jpeg)
        .arg("--out")
        .arg(&tiff)
        .output()
        .unwrap();
    assert!(converted.status.success());
    fs::copy(&tiff, root.join("shot-b.tiff")).unwrap();
    assert!(image::open(&tiff).is_err());

    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let outcome = run_scan(&store, &root, &AtomicBool::new(false), |_| {}).unwrap();
    assert!(has_exact_pair(
        &store.groups(outcome.scope_id).unwrap(),
        "shot-a.tiff"
    ));
    let thumbs = jpeg_thumbnails(&db, outcome.scope_id);
    assert!(
        !thumbs.is_empty(),
        "sips-decoded photo thumbnail missing beside the database"
    );
    assert!(image::open(&thumbs[0]).is_ok());
}

fn jpeg_thumbnails(database: &Path, scope_id: i64) -> Vec<PathBuf> {
    let dir = database.parent().unwrap().join(scope_id.to_string());
    let mut thumbs = Vec::new();
    let entries = fs::read_dir(&dir).unwrap();
    for entry in entries {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "jpg") {
            thumbs.push(path);
        }
    }
    thumbs.sort();
    thumbs
}

#[test]
fn stop_keeps_the_pair_already_hashed_and_leaves_every_file_on_disk() {
    let dir = TempDir::new("stop");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a-one.jpg"), b"identical-pair").unwrap();
    fs::write(root.join("a-two.jpg"), b"identical-pair").unwrap();
    fs::write(root.join("later.jpg"), vec![7u8; 2_000_000]).unwrap();

    let before = list_files(&root).unwrap();
    let store = open_store(&dir.path("cache.sqlite")).unwrap();
    let stop = AtomicBool::new(false);
    let outcome = run_scan(&store, &root, &stop, |progress| {
        if progress.files_hashed >= 2 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert!(outcome.stopped);
    let groups = store.groups(outcome.scope_id).unwrap();
    assert!(has_exact_pair(&groups, "a-one.jpg"));
    for entry in &before {
        assert!(entry.path.exists());
    }
}
