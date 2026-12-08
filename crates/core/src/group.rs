use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::hash::ExactGroup;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Exact,
    Similar,
    Name,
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
    stems_match(&left, &right)
}

fn stems_match(left: &str, right: &str) -> bool {
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    let left_len = left.chars().count();
    let right_len = right.chars().count();
    let (shorter, shorter_len, longer, longer_len) = if left_len <= right_len {
        (left, left_len, right, right_len)
    } else {
        (right, right_len, left, left_len)
    };
    shorter_len > longer_len - shorter_len && longer.contains(shorter)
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

pub struct NameCandidate {
    pub path: PathBuf,
    pub size: u64,
}

pub fn with_name_matches(groups: Vec<Group>, photos: &[NameCandidate]) -> Vec<Group> {
    let stems: Vec<String> = photos
        .iter()
        .map(|photo| name_stem(&photo.path.to_string_lossy()))
        .collect();
    let mut parent: Vec<usize> = (0..photos.len()).collect();
    for left in 0..photos.len() {
        for right in (left + 1)..photos.len() {
            if stems_match(&stems[left], &stems[right]) {
                union(&mut parent, left, right);
            }
        }
    }
    let photo_at: HashMap<&Path, usize> = photos
        .iter()
        .enumerate()
        .map(|(index, photo)| (photo.path.as_path(), index))
        .collect();
    for group in &groups {
        let mut anchor = None;
        for member in &group.members {
            if let Some(&index) = photo_at.get(member.path.as_path()) {
                if let Some(start) = anchor {
                    union(&mut parent, start, index);
                } else {
                    anchor = Some(index);
                }
            }
        }
    }

    let mut component: HashMap<usize, Vec<usize>> = HashMap::new();
    for index in 0..photos.len() {
        component.entry(find(&mut parent, index)).or_default().push(index);
    }

    let mut slots: Vec<Option<Group>> = groups.into_iter().map(Some).collect();
    let mut path_group: HashMap<PathBuf, usize> = HashMap::new();
    for (index, group) in slots.iter().enumerate() {
        if let Some(group) = group {
            for member in &group.members {
                path_group.insert(member.path.clone(), index);
            }
        }
    }

    for indices in component.values() {
        if indices.len() < 2 {
            continue;
        }
        let mut touched: Vec<usize> = indices
            .iter()
            .filter_map(|index| path_group.get(&photos[*index].path).copied())
            .collect();
        touched.sort_unstable();
        touched.dedup();
        let newcomers: Vec<&NameCandidate> = indices
            .iter()
            .filter(|index| !path_group.contains_key(&photos[**index].path))
            .map(|index| &photos[*index])
            .collect();
        if touched.is_empty() && newcomers.len() < 2 {
            continue;
        }
        if touched.is_empty() {
            let mut members: Vec<Member> = newcomers
                .iter()
                .map(|photo| Member {
                    path: photo.path.clone(),
                    size: photo.size,
                    percent: 0,
                    kind: MemberKind::Name,
                })
                .collect();
            members.sort_by(|left, right| left.path.cmp(&right.path));
            let mut group = Group {
                largest_path: PathBuf::new(),
                members,
                reclaimable_bytes: 0,
            };
            set_largest(&mut group);
            slots.push(Some(group));
            continue;
        }
        let dest = touched[0];
        for other in touched.iter().skip(1) {
            if let Some(group) = slots[*other].take() {
                let slot = slots[dest].as_mut().expect("destination group");
                slot.reclaimable_bytes = slot.reclaimable_bytes.saturating_add(group.reclaimable_bytes);
                slot.members.extend(group.members);
            }
        }
        let slot = slots[dest].as_mut().expect("destination group");
        for photo in newcomers {
            slot.members.push(Member {
                path: photo.path.clone(),
                size: photo.size,
                percent: 0,
                kind: MemberKind::Name,
            });
        }
        slot.members.sort_by(|left, right| left.path.cmp(&right.path));
        set_largest(slot);
    }

    let mut groups: Vec<Group> = slots.into_iter().flatten().collect();
    groups.sort_by(|left, right| {
        right
            .reclaimable_bytes
            .cmp(&left.reclaimable_bytes)
            .then_with(|| left.largest_path.cmp(&right.largest_path))
    });
    groups
}

fn set_largest(group: &mut Group) {
    let max_size = group.members.iter().map(|member| member.size).max().unwrap_or(0);
    if let Some(path) = group
        .members
        .iter()
        .filter(|member| member.size == max_size)
        .map(|member| &member.path)
        .min()
    {
        group.largest_path = path.clone();
    }
}

fn find(parent: &mut [usize], mut index: usize) -> usize {
    while parent[index] != index {
        parent[index] = parent[parent[index]];
        index = parent[index];
    }
    index
}

fn union(parent: &mut [usize], left: usize, right: usize) {
    let left = find(parent, left);
    let right = find(parent, right);
    if left != right {
        parent[right] = left;
    }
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
