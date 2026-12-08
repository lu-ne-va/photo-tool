use std::path::{Path, PathBuf};

use crate::hash::ExactGroup;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Exact,
    Similar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub path: PathBuf,
    pub size: u64,
    pub percent: u8,
    pub kind: MemberKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub largest_path: PathBuf,
    pub members: Vec<Member>,
    pub reclaimable_bytes: u64,
}

pub fn file_names_match(left: &str, right: &str) -> bool {
    let left = name_stem(left);
    let right = name_stem(right);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    let (shorter, longer) = if left.len() <= right.len() {
        (left.as_str(), right.as_str())
    } else {
        (right.as_str(), left.as_str())
    };
    longer.contains(shorter) && shorter.len() > longer.len() - shorter.len()
}

fn name_stem(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let without_ext = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    };
    without_ext.to_lowercase().replace(' ', "")
}

pub fn groups_from_exact(exact: Vec<ExactGroup>) -> Vec<Group> {
    let mut groups = Vec::new();
    for group in exact {
        if group.paths.len() < 2 {
            continue;
        }
        let mut paths = group.paths;
        paths.sort();
        let members: Vec<Member> = paths
            .iter()
            .map(|path| Member {
                path: path.clone(),
                size: group.size,
                percent: 100,
                kind: MemberKind::Exact,
            })
            .collect();
        let count = u64::try_from(members.len()).unwrap_or(0);
        groups.push(Group {
            largest_path: paths[0].clone(),
            members,
            reclaimable_bytes: group.size.saturating_mul(count.saturating_sub(1)),
        });
    }
    groups.sort_by(|left, right| {
        right
            .reclaimable_bytes
            .cmp(&left.reclaimable_bytes)
            .then_with(|| left.largest_path.cmp(&right.largest_path))
    });
    groups
}
