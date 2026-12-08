use core::{color_percent, color_signature, lookalike_joins};
use image::{DynamicImage, Rgb, RgbImage};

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
