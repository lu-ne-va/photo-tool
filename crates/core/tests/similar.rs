use core::similarity_percent;
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir {
    base: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("photo-tool-similar-{nanos}-{id}"));
        fs::create_dir_all(&base).unwrap();
        Self { base }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.base.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn save_jpeg(img: &RgbImage, path: &Path, quality: u8) {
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

#[test]
fn recompress_turn_and_crop_score_at_least_70_and_unrelated_does_not() {
    let dir = TempDir::new();
    let source = photo();
    let original = dir.path("original.jpg");
    save_jpeg(&source, &original, 95);

    let recompressed = dir.path("recompressed.jpg");
    let decoded = image::open(&original).unwrap().to_rgb8();
    save_jpeg(&decoded, &recompressed, 40);

    let turned = dir.path("turned.jpg");
    save_jpeg(&image::imageops::rotate90(&source), &turned, 95);

    // Strict center half: x/4, y/4, width/2, height/2.
    let crop_img = image::imageops::crop_imm(&source, 64, 64, 128, 128).to_image();
    let crop = dir.path("crop.jpg");
    save_jpeg(&crop_img, &crop, 95);

    let checkerboard_path = dir.path("checker.jpg");
    save_jpeg(&checkerboard(), &checkerboard_path, 95);

    let recompressed_score = similarity_percent(&recompressed, &original).unwrap();
    let turned_score = similarity_percent(&turned, &original).unwrap();
    let crop_score = similarity_percent(&crop, &original).unwrap();
    let larger_candidate = similarity_percent(&original, &crop).unwrap();
    let checker_score = similarity_percent(&checkerboard_path, &original).unwrap();
    assert!(
        recompressed_score >= 70,
        "recompressed scored {recompressed_score}"
    );
    assert!(turned_score >= 70, "turned scored {turned_score}");
    assert!(crop_score >= 70, "crop scored {crop_score}");
    assert!(
        larger_candidate >= 70,
        "larger candidate scored {larger_candidate}"
    );
    assert!(checker_score < 70, "checkerboard scored {checker_score}");
}

#[test]
fn garbage_bytes_named_jpg_cannot_be_scored() {
    let dir = TempDir::new();
    let original = dir.path("original.jpg");
    save_jpeg(&photo(), &original, 95);
    let garbage_jpg = dir.path("garbage.jpg");
    fs::write(&garbage_jpg, b"this is not a jpeg").unwrap();

    assert!(similarity_percent(&garbage_jpg, &original).is_err());
}

#[test]
fn picture_the_jpeg_decoder_cannot_open_still_scores() {
    let dir = TempDir::new();
    let original = dir.path("original.jpg");
    save_jpeg(&photo(), &original, 95);
    let tiff = dir.path("original.tiff");
    let converted = std::process::Command::new("sips")
        .args(["-s", "format", "tiff"])
        .arg(&original)
        .arg("--out")
        .arg(&tiff)
        .output()
        .unwrap();
    assert!(converted.status.success());

    let score = similarity_percent(&tiff, &original).unwrap();
    assert!(score >= 70, "tiff scored {score}");
}
