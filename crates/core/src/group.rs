use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::hash::ExactGroup;
use crate::lookalike_joins;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookalikePhoto {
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
        component
            .entry(find(&mut parent, index))
            .or_default()
            .push(index);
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
                slot.reclaimable_bytes = slot
                    .reclaimable_bytes
                    .saturating_add(group.reclaimable_bytes);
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
        slot.members
            .sort_by(|left, right| left.path.cmp(&right.path));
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
    let max_size = group
        .members
        .iter()
        .map(|member| member.size)
        .max()
        .unwrap_or(0);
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

pub fn with_lookalike_matches(
    groups: Vec<Group>,
    photos: &[LookalikePhoto],
    score: impl Fn(&Path, &Path) -> Option<(u8, u8)>,
) -> Vec<Group> {
    let mut groups = groups;
    let mut grouped: HashSet<PathBuf> = HashSet::new();
    for group in &groups {
        for member in &group.members {
            grouped.insert(member.path.clone());
        }
    }
    let mut seen = grouped;
    let mut pending = Vec::new();
    for photo in photos {
        if seen.insert(photo.path.clone()) {
            pending.push(photo.clone());
        }
    }

    loop {
        if attach_best_lookalike(&mut groups, &mut pending, &score) {
            continue;
        }
        if pair_best_lookalike(&mut groups, &mut pending, &score) {
            continue;
        }
        break;
    }

    let mut groups: Vec<Group> = groups
        .into_iter()
        .filter(|group| group.members.len() >= 2)
        .collect();
    sort_groups(&mut groups);
    groups
}

struct LookalikeChoice {
    structure: u8,
    reference_size: u64,
    reference_path: PathBuf,
    photo_path: PathBuf,
}

fn beats(choice: &LookalikeChoice, current: &LookalikeChoice) -> bool {
    (choice.structure, choice.reference_size)
        .cmp(&(current.structure, current.reference_size))
        .then_with(|| {
            current
                .reference_path
                .cmp(&choice.reference_path)
                .then_with(|| current.photo_path.cmp(&choice.photo_path))
        })
        == Ordering::Greater
}

fn attach_best_lookalike(
    groups: &mut [Group],
    pending: &mut Vec<LookalikePhoto>,
    score: &impl Fn(&Path, &Path) -> Option<(u8, u8)>,
) -> bool {
    let mut best: Option<(LookalikeChoice, usize, usize)> = None;
    for (photo_index, photo) in pending.iter().enumerate() {
        for (group_index, group) in groups.iter().enumerate() {
            if group.members.is_empty() {
                continue;
            }
            let Some(structure) = joining_structure(score, &photo.path, &group.largest_path) else {
                continue;
            };
            let choice = LookalikeChoice {
                structure,
                reference_size: member_size(group, &group.largest_path),
                reference_path: group.largest_path.clone(),
                photo_path: photo.path.clone(),
            };
            if best
                .as_ref()
                .is_none_or(|(current, _, _)| beats(&choice, current))
            {
                best = Some((choice, photo_index, group_index));
            }
        }
    }
    let Some((choice, photo_index, group_index)) = best else {
        return false;
    };
    let photo = pending.swap_remove(photo_index);
    add_similar_member(
        &mut groups[group_index],
        photo.path,
        photo.size,
        choice.structure,
    );
    true
}

fn pair_best_lookalike(
    groups: &mut Vec<Group>,
    pending: &mut Vec<LookalikePhoto>,
    score: &impl Fn(&Path, &Path) -> Option<(u8, u8)>,
) -> bool {
    let mut best: Option<(LookalikeChoice, usize, usize)> = None;
    for left in 0..pending.len() {
        for right in (left + 1)..pending.len() {
            let (reference_index, candidate_index) =
                if is_reference(&pending[left], &pending[right]) {
                    (left, right)
                } else {
                    (right, left)
                };
            let reference = &pending[reference_index];
            let candidate = &pending[candidate_index];
            let Some(structure) = joining_structure(score, &candidate.path, &reference.path) else {
                continue;
            };
            let choice = LookalikeChoice {
                structure,
                reference_size: reference.size,
                reference_path: reference.path.clone(),
                photo_path: candidate.path.clone(),
            };
            if best
                .as_ref()
                .is_none_or(|(current, _, _)| beats(&choice, current))
            {
                best = Some((choice, reference_index, candidate_index));
            }
        }
    }
    let Some((choice, reference_index, candidate_index)) = best else {
        return false;
    };
    let higher = reference_index.max(candidate_index);
    let lower = reference_index.min(candidate_index);
    let first = pending.swap_remove(higher);
    let second = pending.swap_remove(lower);
    let (reference, candidate) = if first.path == choice.reference_path {
        (first, second)
    } else {
        (second, first)
    };
    groups.push(similar_group(reference, candidate, choice.structure));
    true
}

fn joining_structure(
    score: &impl Fn(&Path, &Path) -> Option<(u8, u8)>,
    candidate: &Path,
    reference: &Path,
) -> Option<u8> {
    let (structure, color) = score(candidate, reference)?;
    if lookalike_joins(structure, color) {
        Some(structure)
    } else {
        None
    }
}

fn is_reference(photo: &LookalikePhoto, other: &LookalikePhoto) -> bool {
    photo.size > other.size || (photo.size == other.size && photo.path <= other.path)
}

fn member_size(group: &Group, path: &Path) -> u64 {
    group
        .members
        .iter()
        .find(|member| member.path == path)
        .map(|member| member.size)
        .unwrap_or(0)
}

fn similar_group(reference: LookalikePhoto, candidate: LookalikePhoto, percent: u8) -> Group {
    let mut group = Group {
        largest_path: PathBuf::new(),
        members: Vec::new(),
        reclaimable_bytes: 0,
    };
    add_similar_member(&mut group, reference.path, reference.size, 100);
    add_similar_member(&mut group, candidate.path, candidate.size, percent);
    group
}

fn add_similar_member(group: &mut Group, path: PathBuf, size: u64, percent: u8) {
    group.members.push(Member {
        path: path.clone(),
        size,
        percent,
        kind: MemberKind::Similar,
    });
    group
        .members
        .sort_by(|left, right| left.path.cmp(&right.path));
    set_largest(group);
    if group.largest_path != path {
        group.reclaimable_bytes = group.reclaimable_bytes.saturating_add(size);
    } else {
        // This similar is the file we keep. Every other exact or similar copy
        // can be removed. Name members still add nothing.
        group.reclaimable_bytes = group
            .members
            .iter()
            .filter(|member| member.path != group.largest_path && member.kind != MemberKind::Name)
            .map(|member| member.size)
            .fold(0, |total, size| total.saturating_add(size));
    }
}

fn sort_groups(groups: &mut [Group]) {
    groups.sort_by(|left, right| {
        right
            .reclaimable_bytes
            .cmp(&left.reclaimable_bytes)
            .then_with(|| left.largest_path.cmp(&right.largest_path))
    });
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
