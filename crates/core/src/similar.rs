use image::DynamicImage;

pub const STRUCTURE_JOIN: u8 = 75;
pub const COLOR_SOFT: u8 = 45;
pub const STRUCTURE_COLOR_WAIVE: u8 = 88;

const BINS_PER_CHANNEL: usize = 4;
const BIN_COUNT: usize = BINS_PER_CHANNEL * BINS_PER_CHANNEL * BINS_PER_CHANNEL;

/// Coarse 4×4×4 RGB histogram. Bin counts stay private.
#[derive(Clone, Debug)]
pub struct ColorSignature {
    bins: [u32; BIN_COUNT],
}

/// Structure is primary. Color must also clear the soft bar unless structure
/// is high enough that color (print / white-balance drift) is waived.
pub fn lookalike_joins(structure: u8, color: u8) -> bool {
    if structure >= STRUCTURE_COLOR_WAIVE {
        return true;
    }
    structure >= STRUCTURE_JOIN && color >= COLOR_SOFT
}

pub fn color_signature(img: &DynamicImage) -> ColorSignature {
    let rgb = img.to_rgb8();
    let mut bins = [0u32; BIN_COUNT];
    for pixel in rgb.pixels() {
        let r = (pixel[0] as usize) >> 6;
        let g = (pixel[1] as usize) >> 6;
        let b = (pixel[2] as usize) >> 6;
        bins[(r * BINS_PER_CHANNEL + g) * BINS_PER_CHANNEL + b] += 1;
    }
    ColorSignature { bins }
}

/// Histogram intersection, as a whole-number percent in 0–100.
pub fn color_percent(left: &ColorSignature, right: &ColorSignature) -> u8 {
    let left_total: u64 = left.bins.iter().map(|count| u64::from(*count)).sum();
    let right_total: u64 = right.bins.iter().map(|count| u64::from(*count)).sum();
    if left_total == 0 || right_total == 0 {
        return 0;
    }
    let mut intersection = 0u64;
    for (left_count, right_count) in left.bins.iter().zip(right.bins.iter()) {
        intersection +=
            (u64::from(*left_count) * right_total).min(u64::from(*right_count) * left_total);
    }
    ((intersection * 100) / (left_total * right_total)) as u8
}
