use core::{
    groups_from_exact, with_lookalike_matches, with_lookalike_matches_until, with_name_matches,
    LookalikeThresholds,
    ContentHash, ExactGroup, LookalikePhoto, MemberKind, NameCandidate,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn photo(path: &str, size: u64) -> LookalikePhoto {
    LookalikePhoto {
        path: PathBuf::from(path),
        size,
    }
}

/// Cluster prefix before the first `-`.
fn cluster(path: &Path) -> String {
    let name = path.file_name().unwrap().to_string_lossy();
    name.split('-').next().unwrap().to_string()
}

#[test]
fn each_pair_is_scored_once_even_as_photos_join() {
    let exact = groups_from_exact(vec![
        ExactGroup {
            hash: ContentHash("x".to_string()),
            size: 10_000,
            paths: vec![PathBuf::from("c0-a.jpg"), PathBuf::from("c0-b.jpg")],
        },
        ExactGroup {
            hash: ContentHash("y".to_string()),
            size: 10_000,
            paths: vec![PathBuf::from("c1-a.jpg"), PathBuf::from("c1-b.jpg")],
        },
    ]);
    let mut photos = Vec::new();
    for cluster in 0..10u64 {
        for frame in 0..4u64 {
            photos.push(photo(
                &format!("c{cluster}-frame{frame}.jpg"),
                1000 + cluster * 10 + frame,
            ));
        }
    }
    let calls = AtomicUsize::new(0);
    let score = |c: &Path, r: &Path| {
        calls.fetch_add(1, Ordering::SeqCst);
        (cluster(c) == cluster(r)).then_some((85, 60))
    };
    let groups = with_lookalike_matches(exact, &photos, score);

    let pending = photos.len();
    let hosts = 2;
    let members: usize = groups.iter().map(|group| group.members.len()).sum();
    let once = pending * (pending - 1) / 2 + pending * hosts + members;
    assert!(
        calls.load(Ordering::SeqCst) <= once,
        "{} score calls for {once} pairs and final percents",
        calls.load(Ordering::SeqCst)
    );
    assert_eq!(groups.len(), 10);
    for group in &groups {
        let expected = if group.members.iter().any(|m| m.kind == MemberKind::Exact) {
            6
        } else {
            4
        };
        assert_eq!(group.members.len(), expected, "{group:?}");
        let first = cluster(&group.members[0].path);
        assert!(group.members.iter().all(|m| cluster(&m.path) == first));
    }
}

#[test]
fn stop_before_compare_scores_nothing_and_keeps_existing_groups() {
    let exact = groups_from_exact(vec![ExactGroup {
        hash: ContentHash("same".to_string()),
        size: 1000,
        paths: vec![PathBuf::from("a.jpg"), PathBuf::from("b.jpg")],
    }]);
    let photos = vec![photo("c.jpg", 900), photo("d.jpg", 800)];
    let calls = AtomicUsize::new(0);
    let matched = with_lookalike_matches_until(
        exact.clone(),
        &photos,
        |_c: &Path, _r: &Path| {
            calls.fetch_add(1, Ordering::SeqCst);
            Some((95, 95))
        },
        &LookalikeThresholds::default(),
        &AtomicBool::new(true),
        |_| panic!("no photo is compared after stop"),
    );
    assert!(matched.stopped);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(matched.groups, exact);
}

#[test]
fn progress_counts_every_pending_photo_once() {
    let photos: Vec<LookalikePhoto> = (0..12)
        .map(|index| photo(&format!("p{index}.jpg"), 100 + index))
        .collect();
    let mut seen = Vec::new();
    let matched = with_lookalike_matches_until(
        vec![],
        &photos,
        |_c: &Path, _r: &Path| None,
        &LookalikeThresholds::default(),
        &AtomicBool::new(false),
        |count| seen.push(count),
    );
    assert!(!matched.stopped);
    assert_eq!(seen, (1..=12).collect::<Vec<u64>>());
}

#[test]
fn joining_an_existing_group_beats_a_stronger_new_pair() {
    let exact = groups_from_exact(vec![ExactGroup {
        hash: ContentHash("same".to_string()),
        size: 1000,
        paths: vec![PathBuf::from("a.jpg"), PathBuf::from("b.jpg")],
    }]);
    let photos = vec![photo("p.jpg", 900), photo("q.jpg", 800)];
    let score =
        |c: &Path, r: &Path| match (c.to_string_lossy().as_ref(), r.to_string_lossy().as_ref()) {
            ("q.jpg", "a.jpg") => Some((80, 60)),
            ("q.jpg", "p.jpg") => Some((95, 60)),
            _ => None,
        };
    let groups = with_lookalike_matches(exact, &photos, score);
    assert_eq!(groups.len(), 1);
    assert!(groups[0].members.iter().any(|m| m.path.ends_with("q.jpg")));
    assert!(!groups[0].members.iter().any(|m| m.path.ends_with("p.jpg")));
}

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
        if (c.ends_with("a.jpg") || c.ends_with("b.jpg")) && r.ends_with("huge.jpg") {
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
        percents(&groups[0]),
        vec![
            ("a.jpg".to_string(), MemberKind::Similar, 90),
            ("b.jpg".to_string(), MemberKind::Similar, 90),
            ("huge.jpg".to_string(), MemberKind::Similar, 100),
        ],
        "exact copies are not identical to the larger similar keeper"
    );
}

fn percents(group: &core::Group) -> Vec<(String, MemberKind, u8)> {
    group
        .members
        .iter()
        .map(|member| {
            (
                member.path.to_string_lossy().into_owned(),
                member.kind,
                member.percent,
            )
        })
        .collect()
}

#[test]
fn pair_percents_move_to_a_larger_photo_that_joins_later() {
    let photos = vec![
        photo("p.jpg", 500),
        photo("q.jpg", 400),
        photo("big.jpg", 900),
    ];
    let score =
        |c: &Path, r: &Path| match (c.to_string_lossy().as_ref(), r.to_string_lossy().as_ref()) {
            ("q.jpg", "p.jpg") => Some((95, 60)),
            ("p.jpg", "big.jpg") => Some((85, 60)),
            ("q.jpg", "big.jpg") => Some((70, 60)),
            _ => None,
        };
    let groups = with_lookalike_matches(vec![], &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("big.jpg"));
    assert_eq!(
        percents(&groups[0]),
        vec![
            ("big.jpg".to_string(), MemberKind::Similar, 100),
            ("p.jpg".to_string(), MemberKind::Similar, 85),
            ("q.jpg".to_string(), MemberKind::Similar, 70),
        ]
    );
}

#[test]
fn exact_rows_stay_at_100_while_an_exact_copy_is_largest() {
    let exact = groups_from_exact(vec![ExactGroup {
        hash: ContentHash("same".to_string()),
        size: 1000,
        paths: vec![PathBuf::from("a.jpg"), PathBuf::from("b.jpg")],
    }]);
    let photos = vec![photo("mid.jpg", 600), photo("small.jpg", 300)];
    let score =
        |c: &Path, r: &Path| match (c.to_string_lossy().as_ref(), r.to_string_lossy().as_ref()) {
            ("mid.jpg", "a.jpg") => Some((80, 60)),
            ("small.jpg", "mid.jpg") => Some((99, 60)),
            ("small.jpg", "a.jpg") => Some((76, 60)),
            _ => None,
        };
    let groups = with_lookalike_matches(exact, &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(
        percents(&groups[0]),
        vec![
            ("a.jpg".to_string(), MemberKind::Exact, 100),
            ("b.jpg".to_string(), MemberKind::Exact, 100),
            ("mid.jpg".to_string(), MemberKind::Similar, 80),
            ("small.jpg".to_string(), MemberKind::Similar, 76),
        ]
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
    let score = |_c: &Path, r: &Path| {
        if r.ends_with("huge.jpg") {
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
fn custom_thresholds_change_whether_borderline_scores_join() {
    let photos = vec![photo("a.jpg", 100), photo("b.jpg", 90)];
    let score = |_c: &Path, _r: &Path| Some((76, 46));
    let groups = with_lookalike_matches(vec![], &photos, score);
    assert_eq!(groups.len(), 1);

    let strict = LookalikeThresholds {
        structure_join: 80,
        color_soft: 50,
        structure_color_waive: 90,
    };
    let groups_strict = with_lookalike_matches_until(
        vec![],
        &photos,
        score,
        &strict,
        &AtomicBool::new(false),
        |_| {},
    )
    .groups;
    assert!(groups_strict.is_empty());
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
