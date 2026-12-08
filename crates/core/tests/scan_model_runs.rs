//! `model_runs` is process-wide, so every test here holds `MODEL` and this file
//! stays its own test binary.

use core::{model_runs, open_store, run_scan, Group, MatchOptions};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static MODEL: Mutex<()> = Mutex::new(());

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
        let base = std::env::temp_dir().join(format!("photo-tool-model-runs-{label}-{nanos}-{id}"));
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

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % u64::from(below)) as u32
    }
}

fn bin_color(bin: u32) -> Rgb<u8> {
    let level = |step: u32| (step * 64 + 32) as u8;
    Rgb([level(bin / 16), level((bin / 4) % 4), level(bin % 4)])
}

/// Seeded two-color wave-and-block texture. The model scores many of these as
/// alike, which makes them a cheap way to get lots of joins.
fn texture_scene(index: u32) -> RgbImage {
    let palette = (index * 13) % 32;
    let (ink, ground) = (bin_color(palette), bin_color(63 - palette));
    let size = 256u32;
    let mut rng = Lcg(u64::from(index).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let frequency = 0.02 + rng.next(300) as f32 / 1000.0;
    let angle = rng.next(628) as f32 / 100.0;
    let (fx, fy) = (frequency * angle.cos(), frequency * angle.sin());
    let block = 4 + rng.next(40);
    let blocks_per_row = size / block + 1;
    let noise: Vec<f32> = (0..blocks_per_row * blocks_per_row)
        .map(|_| rng.next(1000) as f32 / 1000.0 - 0.5)
        .collect();
    RgbImage::from_fn(size, size, |x, y| {
        let wave = (fx * x as f32 + fy * y as f32).sin();
        let cell = noise[((y / block) * blocks_per_row + x / block) as usize];
        if wave + cell > 0.0 {
            ink
        } else {
            ground
        }
    })
}

fn scan_groups(root: &Path, db: &Path) -> (Vec<Group>, u64) {
    let store = open_store(db).unwrap();
    let before = model_runs();
    let outcome = run_scan(&store, root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    let runs = model_runs() - before;
    assert!(!outcome.stopped);
    (store.groups(outcome.scan_id).unwrap(), runs)
}

#[test]
fn cached_rescan_runs_the_model_zero_times() {
    let _model = MODEL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = TempDir::new("cached");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    let traps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/lookalike-traps");
    let original = image::open(traps.join(UNRELATED[0])).unwrap().to_rgb8();
    save_jpeg(&original, &root.join("original.jpg"), 95);
    save_jpeg(&original, &root.join("recompress.jpg"), 40);
    for name in &UNRELATED[1..4] {
        fs::copy(traps.join(name), root.join(name)).unwrap();
    }
    let db = dir.path("cache.sqlite");

    let (first, first_runs) = scan_groups(&root, &db);
    assert!(first_runs > 0, "a cold scan embeds every photo");
    assert!(
        first.iter().any(|group| group.members.len() == 2),
        "recompress joins original: {first:?}"
    );

    let (second, second_runs) = scan_groups(&root, &db);
    assert_eq!(
        second_runs, 0,
        "unchanged photos come from the embedding cache"
    );
    assert_eq!(second, first);
}

/// Real photos that join nothing: one from each trap pair that joins, plus
/// both halves of the pumpkin / orange pair, which stays apart.
const UNRELATED: [&str; 6] = [
    "trap-pumpkin-gray-table.jpg",
    "trap-red-apple-white.jpg",
    "trap-empty-beach-horizon.jpg",
    "trap-orange-gray-table.jpg",
    "trap-screenshot-notes-empty.jpg",
    "trap-dog-lab-gray.jpg",
];

fn cold_scan_of_unrelated(count: usize) -> u64 {
    let traps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/lookalike-traps");
    let dir = TempDir::new("unrelated");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    for name in &UNRELATED[..count] {
        fs::copy(traps.join(name), root.join(name)).unwrap();
    }
    let (groups, runs) = scan_groups(&root, &dir.path("cache.sqlite"));
    assert!(groups.is_empty(), "unrelated photos stay apart: {groups:?}");
    runs
}

#[test]
fn cold_scan_of_photos_that_never_join_runs_the_model_linearly() {
    let _model = MODEL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let three = cold_scan_of_unrelated(3);
    let six = cold_scan_of_unrelated(6);
    assert_eq!(three % 3, 0, "every photo costs the same number of runs");
    eprintln!("model runs per photo: {}", three / 3);
    assert_eq!(six, three * 2, "no model runs while comparing");
}

#[test]
fn cold_scan_model_runs_stay_per_photo_when_many_photos_join() {
    let _model = MODEL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let per_photo = cold_scan_of_unrelated(1);
    let dir = TempDir::new("textures");
    let root = dir.path("root");
    fs::create_dir_all(&root).unwrap();
    for index in 0..24 {
        save_jpeg(
            &texture_scene(index),
            &root.join(format!("scene-{index:03}.jpg")),
            90,
        );
    }
    let (groups, runs) = scan_groups(&root, &dir.path("cache.sqlite"));
    assert!(!groups.is_empty(), "these textures are expected to join");
    assert_eq!(runs, per_photo * 24, "no model runs while comparing");
}
