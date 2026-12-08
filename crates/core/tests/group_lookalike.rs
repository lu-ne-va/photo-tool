use core::{
    groups_from_exact, with_lookalike_matches, with_name_matches, ContentHash, ExactGroup,
    LookalikePhoto, MemberKind, NameCandidate,
};
use std::path::{Path, PathBuf};

#[test]
fn lookalike_joins_unique_photos_into_one_group_with_similar_percent() {
    let photos = vec![
        LookalikePhoto {
            path: PathBuf::from("big.jpg"),
            size: 1000,
        },
        LookalikePhoto {
            path: PathBuf::from("crop.jpg"),
            size: 400,
        },
    ];
    let score = |c: &Path, r: &Path| {
        if c.ends_with("crop.jpg") && r.ends_with("big.jpg") {
            Some((81, 50))
        } else if c.ends_with("big.jpg") && r.ends_with("crop.jpg") {
            Some((81, 50))
        } else {
            None
        }
    };
    let groups = with_lookalike_matches(vec![], &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("big.jpg"));
    assert_eq!(groups[0].reclaimable_bytes, 400);
    let similar = groups[0]
        .members
        .iter()
        .find(|m| m.path.ends_with("crop.jpg"))
        .unwrap();
    assert_eq!(similar.kind, MemberKind::Similar);
    assert_eq!(similar.percent, 81);
    let kept = groups[0]
        .members
        .iter()
        .find(|m| m.path.ends_with("big.jpg"))
        .unwrap();
    assert_eq!(kept.kind, MemberKind::Similar);
}

#[test]
fn soft_color_blocks_borderline_structure() {
    let photos = vec![
        LookalikePhoto {
            path: PathBuf::from("a.jpg"),
            size: 100,
        },
        LookalikePhoto {
            path: PathBuf::from("b.jpg"),
            size: 90,
        },
    ];
    let score = |_c: &Path, _r: &Path| Some((80, 40)); // 75–87 and color < 45
    let groups = with_lookalike_matches(vec![], &photos, score);
    assert!(groups.is_empty());
}

#[test]
fn lookalike_attaches_to_existing_exact_group_without_dropping_exact() {
    let exact = groups_from_exact(vec![ExactGroup {
        hash: ContentHash("same".to_string()),
        size: 1000,
        paths: vec![PathBuf::from("b.jpg"), PathBuf::from("a.jpg")],
    }]);
    let photos = vec![
        LookalikePhoto {
            path: PathBuf::from("a.jpg"),
            size: 1000,
        },
        LookalikePhoto {
            path: PathBuf::from("b.jpg"),
            size: 1000,
        },
        LookalikePhoto {
            path: PathBuf::from("crop.jpg"),
            size: 400,
        },
    ];
    let score = |c: &Path, r: &Path| {
        if c.ends_with("crop.jpg") && r.ends_with("a.jpg") {
            Some((82, 50))
        } else {
            None
        }
    };
    let groups = with_lookalike_matches(exact, &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("a.jpg"));
    assert_eq!(groups[0].members.len(), 3);
    assert_eq!(
        groups[0]
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Exact)
            .count(),
        2
    );
    assert!(groups[0]
        .members
        .iter()
        .filter(|member| member.kind == MemberKind::Exact)
        .all(|member| member.percent == 100));
    let similar = groups[0]
        .members
        .iter()
        .find(|member| member.path.ends_with("crop.jpg"))
        .unwrap();
    assert_eq!(similar.kind, MemberKind::Similar);
    assert_eq!(similar.percent, 82);
    assert_eq!(groups[0].reclaimable_bytes, 1400);
}

#[test]
fn larger_similar_reclaims_every_smaller_exact_copy() {
    let exact = groups_from_exact(vec![ExactGroup {
        hash: ContentHash("same".to_string()),
        size: 1000,
        paths: vec![PathBuf::from("a.jpg"), PathBuf::from("b.jpg")],
    }]);
    let photos = vec![LookalikePhoto {
        path: PathBuf::from("huge.jpg"),
        size: 5000,
    }];
    let score = |c: &Path, r: &Path| {
        if c.ends_with("huge.jpg") && r.ends_with("a.jpg") {
            Some((90, 50))
        } else {
            None
        }
    };
    let groups = with_lookalike_matches(exact, &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("huge.jpg"));
    assert_eq!(groups[0].reclaimable_bytes, 2000);
    assert_eq!(
        groups[0]
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Exact)
            .count(),
        2
    );
}

#[test]
fn name_keeper_still_adds_nothing_when_a_larger_similar_joins() {
    let named = with_name_matches(
        vec![],
        &[
            NameCandidate {
                path: PathBuf::from("photo-1.jpg"),
                size: 100,
            },
            NameCandidate {
                path: PathBuf::from("photo-1(copy).jpg"),
                size: 80,
            },
        ],
    );
    assert_eq!(named[0].reclaimable_bytes, 0);
    let photos = vec![
        LookalikePhoto {
            path: PathBuf::from("photo-1.jpg"),
            size: 100,
        },
        LookalikePhoto {
            path: PathBuf::from("photo-1(copy).jpg"),
            size: 80,
        },
        LookalikePhoto {
            path: PathBuf::from("huge.jpg"),
            size: 5000,
        },
    ];
    let score = |c: &Path, _r: &Path| {
        if c.ends_with("huge.jpg") {
            Some((90, 50))
        } else {
            None
        }
    };
    let groups = with_lookalike_matches(named, &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("huge.jpg"));
    assert_eq!(groups[0].reclaimable_bytes, 0);
    assert_eq!(
        groups[0]
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::Name)
            .count(),
        2
    );
}

#[test]
fn high_structure_joins_when_color_is_below_the_soft_bar() {
    let photos = vec![
        LookalikePhoto {
            path: PathBuf::from("original.jpg"),
            size: 1000,
        },
        LookalikePhoto {
            path: PathBuf::from("print.jpg"),
            size: 800,
        },
    ];
    let score = |_c: &Path, _r: &Path| Some((88, 10));
    let groups = with_lookalike_matches(vec![], &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("original.jpg"));
    let similar = groups[0]
        .members
        .iter()
        .find(|member| member.path.ends_with("print.jpg"))
        .unwrap();
    assert_eq!(similar.kind, MemberKind::Similar);
    assert_eq!(similar.percent, 88);
}
