use core::{
    ensure_thumbnail, folder_tree, group_detail, groups_for_folder, list_files, open_store, run_scan,
    Group, MatchOptions, MemberKind, ScanStage,
};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};
use std::fs::{self, File};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct UnlockOnDrop(PathBuf);

impl Drop for UnlockOnDrop {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o644));
    }
}

struct UnlockDir(PathBuf);

impl Drop for UnlockDir {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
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
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();

    assert!(!outcome.stopped);
    let groups = store.groups(outcome.scan_id).unwrap();
    assert!(has_exact_pair(&groups, "photo.jpg"));
    assert!(has_exact_pair(&groups, "movie.mp4"));
    assert!(has_exact_pair(&groups, "note.txt"));
    for name in ["crop.jpg", "turned.jpg", "recompressed.jpg"] {
        assert!(
            groups.iter().any(|group| group.members.iter().any(|member| {
                member.path.ends_with(name) && member.kind == MemberKind::Similar
            })),
            "{name} should join the photo as a lookalike"
        );
        assert!(
            !groups.iter().any(|group| group.members.iter().any(|member| {
                member.path.ends_with(name) && member.kind == MemberKind::Exact
            })),
            "{name} is not an exact copy"
        );
    }
    assert!(
        !groups.iter().any(|group| group
            .members
            .iter()
            .any(|member| member.path.ends_with("checker.jpg"))),
        "checker.jpg is a different picture"
    );
    assert!(!groups.iter().any(|group| group
        .members
        .iter()
        .any(|member| member.path.ends_with("outside.jpg"))));
    assert!(store.progress(outcome.scan_id).unwrap().skipped >= 1);
    assert!(
        jpeg_thumbnails(&db, outcome.scan_id).is_empty(),
        "a jpeg the browser can show should not get a generated image"
    );
}

#[test]
fn jpeg_list_thumbnail_is_a_small_jpeg() {
    let dir = TempDir::new("jpeg-list-thumb");
    let jpeg = dir.path("source.jpg");
    save_jpeg(
        &RgbImage::from_pixel(2000, 1500, Rgb([10, 20, 30])),
        &jpeg,
        95,
    );
    let thumb = ensure_thumbnail(&dir.path("cache.sqlite"), 1, 7, &jpeg).unwrap();
    assert_ne!(thumb, jpeg);
    let opened = image::open(&thumb).unwrap();
    assert!(opened.width() <= 500);
    assert!(opened.height() <= 500);
    assert!(fs::metadata(&thumb).unwrap().len() < fs::metadata(&jpeg).unwrap().len());
}

#[test]
fn unchanged_file_is_not_hashed_again() {
    let dir = TempDir::new("cache");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("same.txt"), b"hello").unwrap();
    let store = open_store(&dir.path("cache.sqlite")).unwrap();

    run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    let hashed = Arc::new(AtomicU64::new(0));
    let hashed_progress = Arc::clone(&hashed);
    run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |progress| {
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

    run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let _unlock = UnlockOnDrop(locked);

    let hashed = Arc::new(AtomicU64::new(0));
    let hashed_progress = Arc::clone(&hashed);
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |progress| {
        hashed_progress.store(progress.files_hashed, Ordering::SeqCst);
    })
    .unwrap();
    assert_eq!(hashed.load(Ordering::SeqCst), 0);
    assert!(store.progress(outcome.scan_id).unwrap().skipped >= 1);
    let groups = store.groups(outcome.scan_id).unwrap();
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
    save_jpeg(
        &RgbImage::from_pixel(800, 200, Rgb([10, 20, 30])),
        &jpeg,
        95,
    );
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
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(has_exact_pair(
        &store.groups(outcome.scan_id).unwrap(),
        "shot-a.tiff"
    ));
    let thumbs = jpeg_thumbnails(&db, outcome.scan_id);
    assert_eq!(thumbs.len(), 2, "one generated image per tiff");
    let generated = image::open(&thumbs[0]).unwrap();
    assert_eq!(generated.width(), 500);
    assert_eq!(generated.height(), 125);
}

#[test]
fn a_crop_is_not_an_exact_group() {
    let dir = TempDir::new("crop-only");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let source = photo();
    let original = root.join("original.jpg");
    save_jpeg(&source, &original, 95);
    let crop_img = image::imageops::crop_imm(&source, 64, 64, 128, 128).to_image();
    save_jpeg(&crop_img, &root.join("crop.jpg"), 95);
    let mut file = fs::OpenOptions::new().append(true).open(&original).unwrap();
    std::io::Write::write_all(&mut file, &vec![0u8; 64 * 1024]).unwrap();

    let store = open_store(&dir.path("cache.sqlite")).unwrap();
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    let groups = store.groups(outcome.scan_id).unwrap();
    assert!(
        !groups.iter().any(|group| group
            .members
            .iter()
            .any(|member| member.kind == MemberKind::Exact)),
        "a crop is not an exact copy: {groups:?}"
    );
    assert!(
        groups.iter().any(|group| {
            group.members.iter().any(|member| {
                member.path.ends_with("crop.jpg") && member.kind == MemberKind::Similar
            }) && group.members.iter().any(|member| {
                member.path.ends_with("original.jpg") && member.kind == MemberKind::Similar
            })
        }),
        "a crop joins as a lookalike: {groups:?}"
    );
}

#[test]
fn full_hash_runs_only_after_a_matching_first_block() {
    let dir = TempDir::new("prefix-hash");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("unique.bin"), vec![1u8; 8_000]).unwrap();
    let mut shared = vec![2u8; 8_000];
    shared.extend_from_slice(b"same-tail");
    fs::write(root.join("a.bin"), &shared).unwrap();
    fs::write(root.join("b.bin"), &shared).unwrap();
    let store = open_store(&dir.path("cache.sqlite")).unwrap();

    let hashed = Arc::new(AtomicU64::new(0));
    let hashed_progress = Arc::clone(&hashed);
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |progress| {
        hashed_progress.store(progress.files_hashed, Ordering::SeqCst);
    })
    .unwrap();
    assert_eq!(hashed.load(Ordering::SeqCst), 2);
    assert!(has_exact_pair(
        &store.groups(outcome.scan_id).unwrap(),
        "a.bin"
    ));

    hashed.store(0, Ordering::SeqCst);
    run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |progress| {
        hashed_progress.store(progress.files_hashed, Ordering::SeqCst);
    })
    .unwrap();
    assert_eq!(hashed.load(Ordering::SeqCst), 0);
}

#[test]
fn unreadable_subdirectory_does_not_fail_list_files_or_run_scan() {
    let dir = TempDir::new("unreadable-dir");
    let root = dir.path("root");
    fs::create_dir_all(root.join("ok")).unwrap();
    fs::write(root.join("ok/keep-a.txt"), b"same-note").unwrap();
    fs::write(root.join("ok/keep-b.txt"), b"same-note").unwrap();
    let blocked = root.join("blocked");
    fs::create_dir_all(&blocked).unwrap();
    fs::write(blocked.join("hidden.txt"), b"secret").unwrap();
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o000)).unwrap();
    let _unlock = UnlockDir(blocked);

    let ancient = root.join("ancient.bin");
    fs::write(&ancient, b"pre-epoch").unwrap();
    let earlier = UNIX_EPOCH.checked_sub(Duration::from_secs(86_400)).unwrap();
    fs::File::options()
        .write(true)
        .open(&ancient)
        .unwrap()
        .set_modified(earlier)
        .unwrap();

    let files = list_files(&root).unwrap();
    assert!(files.iter().any(|file| file.path.ends_with("keep-a.txt")));
    assert!(!files.iter().any(|file| file.path.ends_with("hidden.txt")));
    if fs::metadata(&ancient)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).err())
        .is_some()
    {
        assert!(!files.iter().any(|file| file.path.ends_with("ancient.bin")));
    }

    let store = open_store(&dir.path("cache.sqlite")).unwrap();
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(store.progress(outcome.scan_id).unwrap().skipped >= 1);
    assert!(has_exact_pair(
        &store.groups(outcome.scan_id).unwrap(),
        "keep-a.txt"
    ));
}

fn jpeg_thumbnails(database: &Path, scan_id: i64) -> Vec<PathBuf> {
    let dir = database.parent().unwrap().join(scan_id.to_string());
    let mut thumbs = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return thumbs;
    };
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
fn stopped_scan_keeps_the_pair_without_waiting_to_thumbnail_it() {
    let dir = TempDir::new("stop-thumb");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let image = photo();
    save_jpeg(&image, &root.join("a-one.jpg"), 90);
    save_jpeg(&image, &root.join("a-two.jpg"), 90);
    fs::write(root.join("later.bin"), vec![7u8; 2_000_000]).unwrap();

    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let stop = AtomicBool::new(false);
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &stop, |progress| {
        if progress.files_hashed >= 2 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert!(outcome.stopped);
    assert!(has_exact_pair(
        &store.groups(outcome.scan_id).unwrap(),
        "a-one.jpg"
    ));
}

#[test]
fn stopped_rescan_does_not_republish_cached_exact_groups() {
    let dir = TempDir::new("stop-cache");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let image = photo();
    save_jpeg(&image, &root.join("a-one.jpg"), 90);
    save_jpeg(&image, &root.join("a-two.jpg"), 90);
    let store = open_store(&dir.path("cache.sqlite")).unwrap();

    let finished = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(!finished.stopped);
    assert!(has_exact_pair(
        &store.groups(finished.scan_id).unwrap(),
        "a-one.jpg"
    ));

    let stop = AtomicBool::new(false);
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &stop, |progress| {
        if progress.files_seen >= 2 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert!(outcome.stopped);
    assert!(
        store.groups(outcome.scan_id).unwrap().is_empty(),
        "a stopped rescan republished exact groups from the hash cache"
    );
}

#[test]
fn stopped_rescan_does_not_relabel_cached_copies_as_name_matches() {
    let dir = TempDir::new("stop-name");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let image = photo();
    save_jpeg(&image, &root.join("photo.jpg"), 90);
    save_jpeg(&image, &root.join("photo copy.jpg"), 90);
    let store = open_store(&dir.path("cache.sqlite")).unwrap();

    let finished = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(has_exact_pair(
        &store.groups(finished.scan_id).unwrap(),
        "photo.jpg"
    ));

    let stop = AtomicBool::new(false);
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &stop, |progress| {
        if progress.files_seen >= 2 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert!(outcome.stopped);
    assert!(
        store.groups(outcome.scan_id).unwrap().is_empty(),
        "a stopped rescan published the cached copies as a name group"
    );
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
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &stop, |progress| {
        if progress.files_hashed >= 2 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert!(outcome.stopped);
    let groups = store.groups(outcome.scan_id).unwrap();
    assert!(has_exact_pair(&groups, "a-one.jpg"));
    for entry in &before {
        assert!(entry.path.exists());
    }
}

#[test]
fn renamed_jpegs_group_by_name_and_skip_other_types() {
    let dir = TempDir::new("name-match");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    save_jpeg(&photo(), &root.join("photo-1.jpg"), 90);
    save_jpeg(&checkerboard(), &root.join("photo-1(copy).jpg"), 90);
    save_jpeg(
        &RgbImage::from_pixel(8, 8, Rgb([9, 9, 9])),
        &root.join("photo-1(copy)(copy).jpg"),
        90,
    );
    fs::write(root.join("photo-1.txt"), b"notes").unwrap();
    fs::write(root.join("photo-1.mov"), b"not-a-photo").unwrap();

    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    let groups = store.groups(outcome.scan_id).unwrap();
    assert_eq!(groups.len(), 1);
    let names: Vec<_> = groups[0]
        .members
        .iter()
        .map(|member| member.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec![
            "photo-1(copy)(copy).jpg".to_string(),
            "photo-1(copy).jpg".to_string(),
            "photo-1.jpg".to_string(),
        ]
    );
    let folders = folder_tree(&store, outcome.scan_id).unwrap();
    let root_id = folders.iter().find(|folder| folder.parent_id.is_none()).unwrap().id;
    let group_id = groups_for_folder(&store, root_id).unwrap()[0].group_id;
    let detail = group_detail(&store, group_id).unwrap();
    assert!(detail.members.iter().all(|member| member.kind == MemberKind::Name));
}

#[test]
fn run_scan_with_names_disabled_skips_name_groups() {
    let dir = TempDir::new("names-off");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let img = photo();
    save_jpeg(&img, &root.join("alpha.jpg"), 95);
    save_jpeg(&img, &root.join("beta.jpg"), 95);
    save_jpeg(
        &checkerboard(),
        &root.join("photo-1.jpg"),
        90,
    );
    save_jpeg(
        &RgbImage::from_pixel(8, 8, Rgb([9, 9, 9])),
        &root.join("photo-1(copy).jpg"),
        90,
    );

    let options = MatchOptions {
        match_names: false,
        ..MatchOptions::default()
    };
    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let saw_skip_naming = AtomicBool::new(false);
    let outcome = run_scan(
        &store,
        &root,
        &options,
        &AtomicBool::new(false),
        |progress| {
            if progress.skip_naming {
                saw_skip_naming.store(true, Ordering::SeqCst);
            }
        },
    )
    .unwrap();
    assert!(saw_skip_naming.load(Ordering::SeqCst));
    let groups = store.groups(outcome.scan_id).unwrap();
    assert!(has_exact_pair(&groups, "alpha.jpg"));
    assert!(
        !groups
            .iter()
            .any(|g| g.members.iter().any(|m| m.kind == MemberKind::Name)),
        "name-based merges should not run"
    );
    assert_eq!(groups.len(), 1, "only the identical-byte pair forms a group");
}

#[test]
fn run_scan_with_lookalikes_disabled_sets_skip_flags_and_skips_embedding() {
    let dir = TempDir::new("lookalikes-off");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let source = photo();
    let photo_path = root.join("photo.jpg");
    let photo_copy = root.join("photo-b.jpg");
    save_jpeg(&source, &photo_path, 95);
    save_jpeg(&source, &photo_copy, 95);
    save_jpeg(&source, &root.join("recompressed.jpg"), 40);

    let options = MatchOptions {
        match_lookalikes: false,
        ..MatchOptions::default()
    };
    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let skip_lookalikes_seen = AtomicBool::new(false);
    let embedding_stage_seen = AtomicBool::new(false);
    let outcome = run_scan(
        &store,
        &root,
        &options,
        &AtomicBool::new(false),
        |progress| {
            if progress.skip_lookalikes {
                skip_lookalikes_seen.store(true, Ordering::SeqCst);
            }
            if progress.stage == ScanStage::Embedding {
                embedding_stage_seen.store(true, Ordering::SeqCst);
            }
        },
    )
    .unwrap();
    assert!(skip_lookalikes_seen.load(Ordering::SeqCst));
    assert!(!embedding_stage_seen.load(Ordering::SeqCst));
    assert!(outcome.lookalike_unavailable.is_none());
    let groups = store.groups(outcome.scan_id).unwrap();
    assert!(
        !groups.iter().any(|group| group.members.iter().any(|member| {
            member.path.ends_with("recompressed.jpg") && member.kind == MemberKind::Similar
        })),
        "visual lookalikes should not join when disabled"
    );
    assert!(has_exact_pair(&groups, "photo.jpg"));
}
