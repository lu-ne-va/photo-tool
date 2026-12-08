use core::{list_files, open_store, run_scan, MatchOptions, MemberKind};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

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
        let base =
            std::env::temp_dir().join(format!("photo-tool-scan-lookalike-{label}-{nanos}-{id}"));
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

/// Gradient plus hard-edged shapes so a CNN has structure to match.
fn detailed_scene() -> RgbImage {
    let width = 512u32;
    let height = 512u32;
    let mut img = RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let r = ((x * 255) / (width - 1)) as u8;
            let g = ((y * 255) / (height - 1)) as u8;
            let b = (((x + y) * 255) / (width + height - 2)) as u8;
            img.put_pixel(x, y, Rgb([r, g, b]));
        }
    }
    for y in 40..180 {
        for x in 30..200 {
            img.put_pixel(x, y, Rgb([20, 40, 210]));
        }
    }
    for y in 280..470 {
        for x in 260..450 {
            let dx = x as i32 - 355;
            let dy = y as i32 - 375;
            if dx * dx + dy * dy < 80 * 80 {
                img.put_pixel(x, y, Rgb([230, 40, 30]));
            }
        }
    }
    for i in 0..width {
        for thickness in 0..10 {
            let x = i;
            let y = (i / 3 + thickness).min(height - 1);
            img.put_pixel(x, y, Rgb([250, 250, 250]));
        }
    }
    img
}

/// `rowid` changes when a row is replaced, so a cache hit keeps this list stable.
fn embedding_rows(db: &Path) -> Vec<String> {
    let output = Command::new("/usr/bin/sqlite3")
        .arg(db)
        .arg("SELECT rowid || char(9) || path FROM photo_embedding ORDER BY path;")
        .output()
        .expect("sqlite3");
    assert!(
        output.status.success(),
        "sqlite3 failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.to_string())
        .collect()
}

#[test]
fn scan_groups_recompress_as_similar_and_second_scan_uses_embedding_cache() {
    let dir = TempDir::new("recompress");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let scene = detailed_scene();
    save_jpeg(&scene, &root.join("original.jpg"), 95);
    save_jpeg(&scene, &root.join("recompress.jpg"), 40);

    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let first = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(!first.stopped);

    let groups = store.groups(first.scan_id).unwrap();
    assert_eq!(
        groups.len(),
        1,
        "recompress should join original: {groups:?}"
    );
    let group = &groups[0];
    assert!(group
        .members
        .iter()
        .any(|member| member.path.ends_with("original.jpg")));
    assert!(group
        .members
        .iter()
        .any(|member| member.path.ends_with("recompress.jpg")));
    assert!(group
        .members
        .iter()
        .all(|member| member.kind == MemberKind::Similar));
    assert!(group
        .members
        .iter()
        .any(|member| member.kind == MemberKind::Similar && member.percent >= 75));

    let cached = embedding_rows(&db);
    assert_eq!(cached.len(), 2, "each photo is embedded once: {cached:?}");
    assert_eq!(store.progress(first.scan_id).unwrap().photos_compared, 2);
    assert_eq!(store.progress(first.scan_id).unwrap().photos_matched, 2);

    let hashed = Arc::new(AtomicU64::new(u64::MAX));
    let compared = Arc::new(AtomicU64::new(0));
    let matched = Arc::new(AtomicU64::new(0));
    let hashed_progress = Arc::clone(&hashed);
    let compared_progress = Arc::clone(&compared);
    let matched_progress = Arc::clone(&matched);
    let second = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |progress| {
        hashed_progress.store(progress.files_hashed, Ordering::SeqCst);
        compared_progress.store(progress.photos_compared, Ordering::SeqCst);
        matched_progress.store(progress.photos_matched, Ordering::SeqCst);
    })
    .unwrap();
    assert!(!second.stopped);
    assert_eq!(hashed.load(Ordering::SeqCst), 0);
    assert_eq!(compared.load(Ordering::SeqCst), 2);
    assert_eq!(
        matched.load(Ordering::SeqCst),
        2,
        "compare reports progress live"
    );
    assert_eq!(
        store.progress(second.scan_id).unwrap().files_hashed,
        0,
        "unchanged files stay hash-cache hits"
    );
    assert_eq!(
        embedding_rows(&db),
        cached,
        "second scan must not rewrite embeddings"
    );

    let again = store.groups(second.scan_id).unwrap();
    assert!(again.iter().any(|group| {
        group.members.iter().any(|member| {
            member.kind == MemberKind::Similar && member.path.ends_with("recompress.jpg")
        })
    }));
}

#[test]
fn stop_during_compare_keeps_partial_groups() {
    let dir = TempDir::new("stop-compare");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let scene = detailed_scene();
    let first = root.join("a-one.jpg");
    save_jpeg(&scene, &first, 95);
    fs::copy(&first, root.join("a-two.jpg")).unwrap();
    save_jpeg(&scene, &root.join("later.jpg"), 40);

    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let before = list_files(&root).unwrap();
    let stop = AtomicBool::new(false);
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &stop, |progress| {
        if progress.photos_compared >= 1 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();

    assert!(outcome.stopped);
    let progress = store.progress(outcome.scan_id).unwrap();
    assert!(progress.photos_compared >= 1);
    assert!(
        progress.photos_compared < 3,
        "compare should stop before every photo is embedded, got {}",
        progress.photos_compared
    );
    let groups = store.groups(outcome.scan_id).unwrap();
    let exact = groups.iter().any(|group| {
        let copies: Vec<_> = group
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Exact && member.percent == 100)
            .collect();
        copies.len() >= 2
            && copies
                .iter()
                .any(|member| member.path.ends_with("a-one.jpg"))
    });
    assert!(exact, "hashed exact pair stays grouped: {groups:?}");
    assert_eq!(embedding_rows(&db).len(), 1);
    for entry in &before {
        assert!(
            entry.path.exists(),
            "stop must not delete {}",
            entry.path.display()
        );
    }
}
