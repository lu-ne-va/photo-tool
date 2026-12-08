use core::{
    color_percent, decode_photo, lookalike_joins, lookalike_score, photo_features,
};
use std::path::{Path, PathBuf};

fn traps_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/lookalike-traps")
}

/// Hard false-positive shapes from `assets/lookalike-traps/` (observation only).
const TRAP_PAIRS: &[(&str, &str)] = &[
    ("trap-pumpkin-gray-table.jpg", "trap-orange-gray-table.jpg"),
    ("trap-red-apple-white.jpg", "trap-red-ball-white.jpg"),
    ("trap-empty-beach-horizon.jpg", "trap-empty-lake-horizon.jpg"),
    (
        "trap-screenshot-settings-empty.jpg",
        "trap-screenshot-notes-empty.jpg",
    ),
    ("trap-dog-lab-gray.jpg", "trap-dog-golden-gray.jpg"),
];

#[test]
fn assets_traps_are_readable() {
    let dir = traps_dir();
    let mut trap_jpegs = 0usize;
    for entry in std::fs::read_dir(&dir).expect("lookalike-traps dir") {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("trap-") || !name.ends_with(".jpg") {
            continue;
        }
        trap_jpegs += 1;
        decode_photo(&entry.path()).unwrap_or_else(|e| {
            panic!("failed to decode {}: {e:?}", entry.path().display());
        });
    }
    assert!(
        trap_jpegs >= TRAP_PAIRS.len() * 2,
        "expected trap-*.jpg fixtures under {}",
        dir.display()
    );
}

#[test]
fn trap_pairs_record_scores_but_do_not_fail_if_they_join() {
    let dir = traps_dir();
    for (left, right) in TRAP_PAIRS {
        let left_path = dir.join(left);
        let right_path = dir.join(right);
        let left_feat = photo_features(&left_path).unwrap_or_else(|e| {
            panic!("photo_features({left}): {e:?}");
        });
        let right_feat = photo_features(&right_path).unwrap_or_else(|e| {
            panic!("photo_features({right}): {e:?}");
        });
        let structure = lookalike_score(&left_feat, &right_feat);
        let color = color_percent(&left_feat.color, &right_feat.color);
        let joins = lookalike_joins(structure, color);
        eprintln!(
            "trap pair {left} vs {right}: structure={structure} color={color} joins={joins}"
        );
    }
}