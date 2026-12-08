use core::{assemble_groups, ContentHash, ExactGroup, Group, Member, MemberKind, ScoredPhoto};
use std::path::{Path, PathBuf};

fn member<'a>(group: &'a Group, name: &str) -> &'a Member {
    group
        .members
        .iter()
        .find(|m| m.path.ends_with(name))
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn photo(path: &str, size: u64, hash: &str) -> ScoredPhoto {
    ScoredPhoto {
        path: PathBuf::from(path),
        size,
        hash: ContentHash(hash.to_string()),
    }
}

/// Equal-size copies: the reference is the lexicographically first path.
/// `a/big.jpg` sorts before `b/big-copy.jpg`, so the reference is big.jpg.
fn big_exact_group() -> ExactGroup {
    ExactGroup {
        hash: ContentHash("H".to_string()),
        size: 1000,
        paths: vec![PathBuf::from("a/big.jpg"), PathBuf::from("b/big-copy.jpg")],
    }
}

#[test]
fn exact_copy_is_100_and_lookalike_uses_score_against_largest() {
    // exact group: big.jpg and big-copy.jpg, hash H, sizes 1000
    // small.jpg scores 81 against big.jpg and cannot join via big-copy alone
    let exact = vec![big_exact_group()];
    let small = photo("c/small.jpg", 250, "S");
    let groups = assemble_groups(exact, &[small], |c, r| {
        if c.ends_with("small.jpg") && r.ends_with("big.jpg") {
            Some(81)
        } else {
            Some(40)
        }
    });
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path.file_name().unwrap(), "big.jpg");
    let copy = member(&groups[0], "big-copy.jpg");
    assert_eq!((copy.percent, copy.kind), (100, MemberKind::Exact));
    let similar = member(&groups[0], "small.jpg");
    assert_eq!((similar.percent, similar.kind), (81, MemberKind::Similar));
}

#[test]
fn photo_under_70_against_largest_stays_out_even_if_it_matches_another_member() {
    let exact = vec![big_exact_group()];
    let intruder = photo("c/intruder.jpg", 250, "I");
    let groups = assemble_groups(exact, &[intruder], |_c, r| {
        if r.ends_with("big.jpg") {
            Some(69)
        } else {
            Some(95)
        }
    });
    assert!(!groups[0]
        .members
        .iter()
        .any(|m| m.path.ends_with("intruder.jpg")));
}

#[test]
fn smaller_exact_pair_joins_the_larger_group_as_similar() {
    // small-a and small-b share hash S and both score 80 against big.jpg
    let exact = vec![
        big_exact_group(),
        ExactGroup {
            hash: ContentHash("S".to_string()),
            size: 200,
            paths: vec![PathBuf::from("small-a.jpg"), PathBuf::from("small-b.jpg")],
        },
    ];
    let photos = vec![
        photo("small-a.jpg", 200, "S"),
        photo("small-b.jpg", 200, "S"),
    ];
    let groups = assemble_groups(exact, &photos, score_80_against_big);
    assert_eq!(groups.len(), 1);
    for name in ["small-a.jpg", "small-b.jpg"] {
        let m = member(&groups[0], name);
        assert_eq!((m.percent, m.kind), (80, MemberKind::Similar));
    }
}

fn score_80_against_big(_candidate: &Path, reference: &Path) -> Option<u8> {
    if reference.ends_with("big.jpg") {
        Some(80)
    } else {
        Some(40)
    }
}

#[test]
fn chained_merge_drops_photo_under_70_against_emitted_largest() {
    // S scores 95 against M and 40 against R. M scores 90 against R. R is largest.
    // S must not remain in R's group at 40.
    let exact = vec![
        ExactGroup {
            hash: ContentHash("R".to_string()),
            size: 3000,
            paths: vec![PathBuf::from("a/R.jpg"), PathBuf::from("b/R-copy.jpg")],
        },
        ExactGroup {
            hash: ContentHash("M".to_string()),
            size: 2000,
            paths: vec![PathBuf::from("a/M.jpg"), PathBuf::from("b/M-copy.jpg")],
        },
    ];
    let photos = vec![photo("a/M.jpg", 2000, "M"), photo("s/S.jpg", 1000, "S")];
    let groups = assemble_groups(exact, &photos, |candidate, reference| {
        let candidate = candidate.file_name().unwrap();
        let reference = reference.file_name().unwrap();
        match (candidate.to_str(), reference.to_str()) {
            (Some("S.jpg"), Some("M.jpg")) => Some(95),
            (Some("S.jpg"), Some("R.jpg")) => Some(40),
            (Some("M.jpg"), Some("R.jpg")) => Some(90),
            _ => Some(40),
        }
    });
    let group = groups
        .iter()
        .find(|group| group.largest_path.ends_with("R.jpg"))
        .expect("R group");
    let medium = member(group, "M.jpg");
    assert_eq!((medium.percent, medium.kind), (90, MemberKind::Similar));
    assert!(
        !group
            .members
            .iter()
            .any(|member| member.path.ends_with("S.jpg")),
        "S scored 40 against R and must not remain"
    );
}

#[test]
fn exact_pair_merged_toward_a_larger_reference_stays_a_group_when_it_misses_the_cutoff() {
    // S scores 95 against M and 40 against R, so the small exact pair is merged
    // toward R. R is the emitted largest. S must not vanish when it misses 70.
    let exact = vec![
        ExactGroup {
            hash: ContentHash("R".to_string()),
            size: 3000,
            paths: vec![PathBuf::from("a/R.jpg"), PathBuf::from("b/R-copy.jpg")],
        },
        ExactGroup {
            hash: ContentHash("M".to_string()),
            size: 2000,
            paths: vec![PathBuf::from("a/M.jpg"), PathBuf::from("b/M-copy.jpg")],
        },
        ExactGroup {
            hash: ContentHash("S".to_string()),
            size: 200,
            paths: vec![PathBuf::from("a/S-a.jpg"), PathBuf::from("b/S-b.jpg")],
        },
    ];
    let photos = vec![
        photo("a/R.jpg", 3000, "R"),
        photo("a/M.jpg", 2000, "M"),
        photo("a/S-a.jpg", 200, "S"),
    ];
    let groups = assemble_groups(exact, &photos, |candidate, reference| {
        let candidate = candidate.file_name().and_then(|name| name.to_str());
        let reference = reference.file_name().and_then(|name| name.to_str());
        match (candidate, reference) {
            (Some("M.jpg"), Some("R.jpg")) => Some(90),
            (Some("S-a.jpg"), Some("M.jpg")) => Some(95),
            (Some("S-a.jpg"), Some("R.jpg")) => Some(40),
            _ => Some(40),
        }
    });
    let large = groups
        .iter()
        .find(|group| group.largest_path.ends_with("R.jpg"))
        .expect("R group");
    assert!(large
        .members
        .iter()
        .any(|member| member.path.ends_with("M.jpg")));
    assert!(!large
        .members
        .iter()
        .any(|member| member.path.ends_with("S-a.jpg")));
    let small = groups
        .iter()
        .find(|group| {
            group
                .members
                .iter()
                .any(|member| member.path.ends_with("S-a.jpg"))
        })
        .expect("small exact pair must remain a group");
    assert!(small
        .members
        .iter()
        .any(|member| member.path.ends_with("S-b.jpg")));
    assert!(small
        .members
        .iter()
        .all(|member| { member.percent == 100 && member.kind == MemberKind::Exact }));
}

#[test]
fn groups_sort_by_reclaimable_bytes_descending() {
    // group A reclaimable 10, group B reclaimable 50
    let exact = vec![
        ExactGroup {
            hash: ContentHash("A".to_string()),
            size: 10,
            paths: vec![PathBuf::from("a1.jpg"), PathBuf::from("a2.jpg")],
        },
        ExactGroup {
            hash: ContentHash("B".to_string()),
            size: 50,
            paths: vec![PathBuf::from("b1.jpg"), PathBuf::from("b2.jpg")],
        },
    ];
    let groups = assemble_groups(exact, &[], |_, _| None);
    assert!(groups[0].reclaimable_bytes > groups[1].reclaimable_bytes);
}
