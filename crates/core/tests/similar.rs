use core::{
    color_percent, color_signature, lookalike_joins, lookalike_joins_with, lookalike_score,
    photo_features, structure_percent, LookalikeThresholds, MatchOptions, STRUCTURE_JOIN,
};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, Rgb, RgbImage};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn solid(color: [u8; 3]) -> DynamicImage {
    let mut img = RgbImage::new(64, 64);
    for pixel in img.pixels_mut() {
        *pixel = Rgb(color);
    }
    DynamicImage::ImageRgb8(img)
}

#[test]
fn join_bars_match_spec() {
    assert!(lookalike_joins(75, 45));
    assert!(lookalike_joins(88, 0)); // color waived
    assert!(!lookalike_joins(75, 44));
    assert!(!lookalike_joins(74, 100));
    assert!(lookalike_joins(87, 45));
    assert!(!lookalike_joins(87, 44));
}

#[test]
fn similar_colored_images_score_high_and_opposite_colors_score_low() {
    let red = solid([255, 0, 0]);
    let red2 = solid([255, 0, 0]);
    let blue = solid([0, 0, 255]);
    let a = color_signature(&red);
    let b = color_signature(&red2);
    let c = color_signature(&blue);
    assert!(color_percent(&a, &b) >= 90);
    assert!(color_percent(&a, &c) < 45);
}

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

fn write_jpeg(path: &Path, img: &DynamicImage, quality: u8) {
    let file = fs::File::create(path).unwrap();
    let mut encoder = JpegEncoder::new_with_quality(file, quality);
    encoder.encode_image(img).unwrap();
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

fn shift_channels(img: &RgbImage) -> RgbImage {
    let mut shifted = img.clone();
    for pixel in shifted.pixels_mut() {
        pixel[0] = pixel[0].saturating_add(48);
        pixel[1] = pixel[1].saturating_sub(36);
        pixel[2] = pixel[2] / 2;
    }
    shifted
}

#[test]
fn recompress_turn_and_crop_clear_structure_join() {
    let dir = TempDir::new();
    let scene = detailed_scene();
    let original = dir.path("original.jpg");
    let recompressed = dir.path("recompressed.jpg");
    let turned = dir.path("turned.jpg");
    let crop = dir.path("crop.jpg");
    write_jpeg(&original, &DynamicImage::ImageRgb8(scene.clone()), 95);
    write_jpeg(&recompressed, &DynamicImage::ImageRgb8(scene.clone()), 40);
    write_jpeg(
        &turned,
        &DynamicImage::ImageRgb8(image::imageops::rotate90(&scene)),
        95,
    );
    let scene_img = DynamicImage::ImageRgb8(scene.clone());
    let half_w = scene_img.width() / 2;
    let half_h = scene_img.height() / 2;
    let center = scene_img.crop_imm(
        (scene_img.width() - half_w) / 2,
        (scene_img.height() - half_h) / 2,
        half_w,
        half_h,
    );
    write_jpeg(&crop, &center, 95);

    let original_feat = photo_features(&original).unwrap();
    assert!(
        structure_percent(
            &photo_features(&recompressed).unwrap().embedding,
            &original_feat.embedding
        ) >= STRUCTURE_JOIN
    );
    assert!(lookalike_score(&photo_features(&turned).unwrap(), &original_feat) >= STRUCTURE_JOIN);
    assert!(lookalike_score(&photo_features(&crop).unwrap(), &original_feat) >= STRUCTURE_JOIN);
}

#[test]
fn print_like_color_shift_still_joins_when_structure_high() {
    let dir = TempDir::new();
    let scene = detailed_scene();
    let base = dir.path("base.jpg");
    let shifted = dir.path("shifted.jpg");
    write_jpeg(&base, &DynamicImage::ImageRgb8(scene.clone()), 95);
    write_jpeg(
        &shifted,
        &DynamicImage::ImageRgb8(shift_channels(&scene)),
        95,
    );

    let a = photo_features(&base).unwrap();
    let b = photo_features(&shifted).unwrap();
    let structure = lookalike_score(&b, &a);
    let color = color_percent(&a.color, &b.color);
    assert!(lookalike_joins(structure, color));
}

#[test]
fn lookalike_joins_with_custom_thresholds() {
    let strict = LookalikeThresholds {
        structure_join: 80,
        color_soft: 50,
        structure_color_waive: 90,
    };
    assert!(!lookalike_joins_with(75, 45, &strict)); // would pass defaults
    assert!(lookalike_joins_with(80, 50, &strict));
    assert!(lookalike_joins_with(90, 0, &strict)); // waive
}

#[test]
fn match_options_reject_waive_below_join_and_out_of_range() {
    assert!(
        MatchOptions {
            lookalike: LookalikeThresholds {
                structure_color_waive: 70,
                ..LookalikeThresholds::default()
            },
            ..MatchOptions::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        MatchOptions {
            lookalike: LookalikeThresholds {
                structure_join: 101,
                ..LookalikeThresholds::default()
            },
            ..MatchOptions::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        MatchOptions {
            match_lookalikes: false,
            lookalike: LookalikeThresholds {
                structure_join: 101,
                structure_color_waive: 70,
                ..LookalikeThresholds::default()
            },
            ..MatchOptions::default()
        }
        .validate()
        .is_ok()
    );
}

#[test]
fn garbage_bytes_named_jpg_cannot_be_embedded() {
    let dir = TempDir::new();
    let garbage = dir.path("garbage.jpg");
    fs::write(&garbage, b"this is not a jpeg, just garbage bytes").unwrap();
    assert!(photo_features(&garbage).is_err());
}
