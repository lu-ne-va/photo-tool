//! The model is loaded once per process, so this file is its own test binary
//! and every test points `MODEL_ENV` at a missing file before scanning.

use core::{
    color_signature, list_files, model_runs, open_store, run_scan, Embedding, MatchOptions,
    MemberKind, PhotoFeatures, MODEL_ENV,
};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, Rgb, RgbImage};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
            std::env::temp_dir().join(format!("photo-tool-model-missing-{label}-{nanos}-{id}"));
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

fn without_model(dir: &TempDir) {
    std::env::set_var(MODEL_ENV, dir.path("no-such-model.onnx"));
}

fn save_jpeg(img: &RgbImage, path: &Path, quality: u8) {
    let file = File::create(path).unwrap();
    JpegEncoder::new_with_quality(file, quality)
        .encode(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
}

fn scene(shade: u8) -> RgbImage {
    RgbImage::from_fn(128, 128, |x, y| Rgb([shade, (x * 2) as u8, (y * 2) as u8]))
}

#[test]
fn missing_model_still_writes_exact_and_name_groups() {
    let dir = TempDir::new("groups");
    without_model(&dir);
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    save_jpeg(&scene(10), &root.join("exact-one.jpg"), 90);
    fs::copy(root.join("exact-one.jpg"), root.join("exact-two.jpg")).unwrap();
    save_jpeg(&scene(80), &root.join("beach.jpg"), 90);
    save_jpeg(&scene(80), &root.join("beach copy.jpg"), 60);
    save_jpeg(&scene(160), &root.join("sunset.jpg"), 95);
    save_jpeg(&scene(160), &root.join("dusk.jpg"), 40);

    let store = open_store(&dir.path("cache.sqlite")).unwrap();
    let runs = model_runs();
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(model_runs(), runs);
    assert!(!outcome.stopped);
    let reason = outcome.lookalike_unavailable.expect("scan says why");
    assert!(reason.contains(MODEL_ENV), "{reason}");

    let groups = store.groups(outcome.scan_id).unwrap();
    assert_eq!(groups.len(), 2, "{groups:?}");
    let kinds = |name: &str| -> Vec<MemberKind> {
        groups
            .iter()
            .find(|group| group.members.iter().any(|m| m.path.ends_with(name)))
            .unwrap_or_else(|| panic!("{name} is grouped: {groups:?}"))
            .members
            .iter()
            .map(|member| member.kind)
            .collect()
    };
    assert_eq!(kinds("exact-one.jpg"), vec![MemberKind::Exact; 2]);
    assert_eq!(kinds("beach.jpg"), vec![MemberKind::Name; 2]);
    assert!(groups
        .iter()
        .flat_map(|group| &group.members)
        .all(|member| !member.path.ends_with("dusk.jpg")));
    assert_eq!(store.progress(outcome.scan_id).unwrap().skipped, 0);
}

#[test]
fn missing_model_still_joins_photos_with_cached_embeddings() {
    let dir = TempDir::new("cached");
    without_model(&dir);
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    save_jpeg(&scene(200), &root.join("sunrise.jpg"), 95);
    save_jpeg(&scene(200), &root.join("dune.jpg"), 40);

    let store = open_store(&dir.path("cache.sqlite")).unwrap();
    let color = color_signature(&DynamicImage::ImageRgb8(scene(200)));
    let vector = Embedding(vec![0.6, 0.8, 0.0]);
    for file in list_files(&fs::canonicalize(&root).unwrap()).unwrap() {
        let features = PhotoFeatures {
            embedding: vector.clone(),
            orientations: vec![vector.clone(); 4],
            crops: vec![vector.clone(); 5],
            color: color.clone(),
            width: 128,
            height: 128,
            path: file.path.clone(),
        };
        store
            .save_embedding(&file.path, file.size, file.modified_ms, &features)
            .unwrap();
    }

    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(
        outcome.lookalike_unavailable.is_none(),
        "every photo was cached"
    );
    let groups = store.groups(outcome.scan_id).unwrap();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert!(groups[0]
        .members
        .iter()
        .all(|member| member.kind == MemberKind::Similar));
}
