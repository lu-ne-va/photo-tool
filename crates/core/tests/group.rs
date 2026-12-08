use core::{file_names_match, groups_from_exact, ContentHash, ExactGroup, MemberKind};
use std::path::PathBuf;

#[test]
fn exact_pair_is_one_group_at_100() {
    let groups = groups_from_exact(vec![ExactGroup {
        hash: ContentHash("abc".to_string()),
        size: 1000,
        paths: vec![PathBuf::from("b.jpg"), PathBuf::from("a.jpg")],
    }]);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("a.jpg"));
    assert!(groups[0].members.iter().all(|member| {
        member.percent == 100 && member.kind == MemberKind::Exact
    }));
    assert_eq!(groups[0].reclaimable_bytes, 1000);
}

#[test]
fn file_names_match_contains_a_longer_stem() {
    assert!(file_names_match("photo-1.JPG", "PHOTO-1(copy).jpeg"));
    assert!(!file_names_match("photo-1.jpg", "photo-1(copy)(copy).jpg"));
    assert!(file_names_match("img-354.jpg", "img-354 (copy).png"));
    assert!(file_names_match("img-354.jpg", "xximg-354yy.jpg"));
    assert!(file_names_match("img-354.jpg", "img-3540.jpg"));
    assert!(!file_names_match("photo.jpg", "photograph.jpg"));
    assert!(!file_names_match("img.jpg", "img-354.jpg"));
    assert!(!file_names_match("Café.jpg", "Cafe.jpg"));
}
