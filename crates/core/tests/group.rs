use core::{
    file_names_match, groups_from_exact, with_name_matches, ContentHash, ExactGroup, MemberKind,
    NameCandidate,
};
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
    assert!(!file_names_match("фото.jpg", "фото-001.jpg"));
}

#[test]
fn with_name_matches_chains_copies_and_keeps_exact_bytes() {
    let photos = vec![
        NameCandidate { path: PathBuf::from("photo-1.jpg"), size: 10 },
        NameCandidate { path: PathBuf::from("photo-1(copy).jpg"), size: 11 },
        NameCandidate { path: PathBuf::from("photo-1(copy)(copy).jpg"), size: 12 },
    ];
    let chained = with_name_matches(vec![], &photos);
    assert_eq!(chained.len(), 1);
    assert!(chained[0].members.iter().all(|member| member.kind == MemberKind::Name && member.percent == 0));
    assert_eq!(chained[0].members.len(), 3);

    let exact = groups_from_exact(vec![ExactGroup {
        hash: ContentHash("same".to_string()),
        size: 1000,
        paths: vec![
            PathBuf::from("backup/img-354.jpg"),
            PathBuf::from("img-354.jpg"),
        ],
    }]);
    let photos = vec![
        NameCandidate { path: PathBuf::from("backup/img-354.jpg"), size: 1000 },
        NameCandidate { path: PathBuf::from("img-354.jpg"), size: 1000 },
        NameCandidate { path: PathBuf::from("img-354(copy).jpg"), size: 400 },
    ];
    let merged = with_name_matches(exact, &photos);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].largest_path, PathBuf::from("backup/img-354.jpg"));
    assert_eq!(merged[0].reclaimable_bytes, 1000);
    let copy = merged[0].members.iter().find(|member| member.path.ends_with("img-354(copy).jpg")).unwrap();
    assert_eq!(copy.kind, MemberKind::Name);
    assert_eq!(copy.percent, 0);
    assert!(merged[0].members.iter().filter(|member| member.kind == MemberKind::Exact).all(|member| member.percent == 100));
    assert_eq!(merged[0].members.iter().filter(|member| member.kind == MemberKind::Exact).count(), 2);
}

#[test]
fn one_exact_group_can_bridge_two_name_clusters() {
    let exact = groups_from_exact(vec![
        ExactGroup {
            hash: ContentHash("vacation-bytes".to_string()),
            size: 1000,
            paths: vec![
                PathBuf::from("p/vacation.jpg"),
                PathBuf::from("q/vacation.jpg"),
            ],
        },
        ExactGroup {
            hash: ContentHash("mixed-bytes".to_string()),
            size: 800,
            paths: vec![
                PathBuf::from("p/vacation(1).jpg"),
                PathBuf::from("p/beach.jpg"),
            ],
        },
    ]);
    let photos = vec![
        NameCandidate { path: PathBuf::from("p/vacation.jpg"), size: 1000 },
        NameCandidate { path: PathBuf::from("q/vacation.jpg"), size: 1000 },
        NameCandidate { path: PathBuf::from("p/vacation(1).jpg"), size: 800 },
        NameCandidate { path: PathBuf::from("p/beach.jpg"), size: 800 },
        NameCandidate { path: PathBuf::from("p/beach(1).jpg"), size: 500 },
    ];
    let groups = with_name_matches(exact, &photos);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].members.len(), 5);
}
