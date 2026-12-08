use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::mpsc;
use std::thread;

use crate::hash::ExactGroup;
use crate::{lookalike_joins_with, LookalikeThresholds};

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
    with_name_matches_progress(groups, photos, &mut |_| {})
}

pub fn with_name_matches_progress(
    groups: Vec<Group>,
    photos: &[NameCandidate],
    on_photo: &mut dyn FnMut(u64),
) -> Vec<Group> {
    let stems: Vec<String> = photos
        .iter()
        .map(|photo| name_stem(&photo.path.to_string_lossy()))
        .collect();
    let mut parent: Vec<usize> = (0..photos.len()).collect();
    for left in 0..photos.len() {
        on_photo(left as u64 + 1);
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

pub struct LookalikeMatches {
    pub groups: Vec<Group>,
    /// Stop arrived before every photo was compared. `groups` joins only the
    /// pairs scored by then.
    pub stopped: bool,
}

pub fn with_lookalike_matches(
    groups: Vec<Group>,
    photos: &[LookalikePhoto],
    score: impl Fn(&Path, &Path) -> Option<(u8, u8)> + Sync,
) -> Vec<Group> {
    with_lookalike_matches_until(
        groups,
        photos,
        score,
        &LookalikeThresholds::default(),
        &AtomicBool::new(false),
        |_| {},
    )
    .groups
}

/// Photos not already grouped are scored once against each other and against
/// each group's largest file, always the smaller file against the larger.
/// `on_compared` gets how many of those photos have every pair scored.
///
/// Joining is greedy over those scores: the best join to an existing group
/// first, else the best new pair, until nothing joins. A group is joined
/// through its largest file, which changes when a larger photo joins, so
/// percents are scored again against each group's final largest file.
pub fn with_lookalike_matches_until(
    groups: Vec<Group>,
    photos: &[LookalikePhoto],
    score: impl Fn(&Path, &Path) -> Option<(u8, u8)> + Sync,
    thresholds: &LookalikeThresholds,
    stop: &AtomicBool,
    mut on_compared: impl FnMut(u64),
) -> LookalikeMatches {
    let mut groups = groups;
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for group in &groups {
        for member in &group.members {
            seen.insert(member.path.clone());
        }
    }
    let mut pending = Vec::new();
    for photo in photos {
        if seen.insert(photo.path.clone()) {
            pending.push(photo.clone());
        }
    }
    let hosts: Vec<Option<LookalikePhoto>> = groups
        .iter()
        .map(|group| {
            (!group.members.is_empty()).then(|| LookalikePhoto {
                path: group.largest_path.clone(),
                size: member_size(group, &group.largest_path),
            })
        })
        .collect();

    let rows = score_rows(&pending, &hosts, &score, thresholds, stop, &mut on_compared);
    let stopped = rows.len() < pending.len();
    join_greedily(&mut groups, &pending, rows);
    for group in &mut groups {
        rescore_against_largest(group, &score);
    }

    let mut groups: Vec<Group> = groups
        .into_iter()
        .filter(|group| group.members.len() >= 2)
        .collect();
    sort_groups(&mut groups);
    LookalikeMatches { groups, stopped }
}

/// Joining scores of one pending photo against every group host and every
/// later pending photo.
struct ScoredRow {
    photo: usize,
    hosts: Vec<(usize, u8)>,
    peers: Vec<(usize, u8)>,
}

fn score_rows<F>(
    pending: &[LookalikePhoto],
    hosts: &[Option<LookalikePhoto>],
    score: &F,
    thresholds: &LookalikeThresholds,
    stop: &AtomicBool,
    on_compared: &mut impl FnMut(u64),
) -> Vec<ScoredRow>
where
    F: Fn(&Path, &Path) -> Option<(u8, u8)> + Sync,
{
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism()
        .map_or(1, |count| count.get())
        .min(pending.len());
    let mut rows = Vec::with_capacity(pending.len());
    thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel();
        for _ in 0..workers {
            let sender = sender.clone();
            let next = &next;
            scope.spawn(move || {
                while !stop.load(AtomicOrdering::SeqCst) {
                    let photo = next.fetch_add(1, AtomicOrdering::Relaxed);
                    if photo >= pending.len() {
                        break;
                    }
                    if sender
                        .send(score_row(photo, pending, hosts, score, thresholds))
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(sender);
        for row in receiver {
            rows.push(row);
            on_compared(u64::try_from(rows.len()).unwrap_or(u64::MAX));
        }
    });
    rows
}

fn score_row(
    photo: usize,
    pending: &[LookalikePhoto],
    hosts: &[Option<LookalikePhoto>],
    score: &impl Fn(&Path, &Path) -> Option<(u8, u8)>,
    thresholds: &LookalikeThresholds,
) -> ScoredRow {
    let this = &pending[photo];
    let hosts = hosts
        .iter()
        .enumerate()
        .filter_map(|(group, host)| {
            Some((
                group,
                pair_structure(score, thresholds, this, host.as_ref()?)?,
            ))
        })
        .collect();
    let peers = ((photo + 1)..pending.len())
        .filter_map(|other| {
            Some((
                other,
                pair_structure(score, thresholds, this, &pending[other])?,
            ))
        })
        .collect();
    ScoredRow {
        photo,
        hosts,
        peers,
    }
}

/// Better joins sort higher: higher structure, then a larger reference, then
/// the smaller reference path, then the smaller photo path.
#[derive(PartialEq, Eq)]
struct Choice {
    structure: u8,
    reference_size: u64,
    reference_path: PathBuf,
    photo_path: PathBuf,
}

impl Ord for Choice {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.structure, self.reference_size)
            .cmp(&(other.structure, other.reference_size))
            .then_with(|| other.reference_path.cmp(&self.reference_path))
            .then_with(|| other.photo_path.cmp(&self.photo_path))
    }
}

impl PartialOrd for Choice {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn choice(reference: &LookalikePhoto, photo: &LookalikePhoto, structure: u8) -> Choice {
    Choice {
        structure,
        reference_size: reference.size,
        reference_path: reference.path.clone(),
        photo_path: photo.path.clone(),
    }
}

/// Heaps hold every join that was valid when pushed; an entry whose photo has
/// joined, or whose group has a new largest file, is skipped when popped.
fn join_greedily(groups: &mut Vec<Group>, pending: &[LookalikePhoto], rows: Vec<ScoredRow>) {
    let mut waiting = vec![true; pending.len()];
    let mut peers: Vec<Vec<(usize, u8)>> = vec![Vec::new(); pending.len()];
    let mut attaches: BinaryHeap<(Choice, usize, usize)> = BinaryHeap::new();
    let mut pairs: BinaryHeap<(Choice, usize, usize)> = BinaryHeap::new();
    for row in rows {
        let photo = &pending[row.photo];
        for (group, structure) in row.hosts {
            let host = LookalikePhoto {
                path: groups[group].largest_path.clone(),
                size: member_size(&groups[group], &groups[group].largest_path),
            };
            attaches.push((choice(&host, photo, structure), row.photo, group));
        }
        for (other, structure) in row.peers {
            peers[row.photo].push((other, structure));
            peers[other].push((row.photo, structure));
            let (reference, candidate) = if is_reference(photo, &pending[other]) {
                (row.photo, other)
            } else {
                (other, row.photo)
            };
            let pair = choice(&pending[reference], &pending[candidate], structure);
            pairs.push((pair, reference, candidate));
        }
    }

    let push_host = |attaches: &mut BinaryHeap<(Choice, usize, usize)>,
                     waiting: &[bool],
                     host: usize,
                     group: usize| {
        for &(other, structure) in &peers[host] {
            if waiting[other] {
                let join = choice(&pending[host], &pending[other], structure);
                attaches.push((join, other, group));
            }
        }
    };

    loop {
        let attach = pop_valid(&mut attaches, |(join, photo, group)| {
            waiting[*photo] && groups[*group].largest_path == join.reference_path
        });
        if let Some((join, photo, group)) = attach {
            waiting[photo] = false;
            let joined = &pending[photo];
            add_similar_member(
                &mut groups[group],
                joined.path.clone(),
                joined.size,
                join.structure,
            );
            if groups[group].largest_path == joined.path {
                push_host(&mut attaches, &waiting, photo, group);
            }
            continue;
        }
        let pair = pop_valid(&mut pairs, |(_, reference, candidate)| {
            waiting[*reference] && waiting[*candidate]
        });
        if let Some((join, reference, candidate)) = pair {
            waiting[reference] = false;
            waiting[candidate] = false;
            groups.push(similar_group(
                pending[reference].clone(),
                pending[candidate].clone(),
                join.structure,
            ));
            push_host(&mut attaches, &waiting, reference, groups.len() - 1);
            continue;
        }
        break;
    }
}

/// Percents are against the group's final largest file, which shows 100 when
/// it is a similar photo. Exact rows keep 100 while the largest file is one of
/// their byte-identical copies; under a larger similar photo they are no longer
/// identical to it, so they become similar rows with their own score.
fn rescore_against_largest(group: &mut Group, score: &impl Fn(&Path, &Path) -> Option<(u8, u8)>) {
    if !group
        .members
        .iter()
        .any(|member| member.kind == MemberKind::Similar)
    {
        return;
    }
    let largest = group.largest_path.clone();
    let largest_is_similar = group
        .members
        .iter()
        .any(|member| member.path == largest && member.kind == MemberKind::Similar);
    for member in &mut group.members {
        if member.path == largest {
            if member.kind == MemberKind::Similar {
                member.percent = 100;
            }
            continue;
        }
        let rescore = match member.kind {
            MemberKind::Similar => true,
            MemberKind::Exact => largest_is_similar,
            MemberKind::Name => false,
        };
        if !rescore {
            continue;
        }
        if let Some((structure, _color)) = score(&member.path, &largest) {
            member.percent = structure;
            member.kind = MemberKind::Similar;
        }
    }
}

fn pop_valid<T: Ord>(heap: &mut BinaryHeap<T>, valid: impl Fn(&T) -> bool) -> Option<T> {
    while let Some(top) = heap.pop() {
        if valid(&top) {
            return Some(top);
        }
    }
    None
}

/// Joining structure with the smaller file scored against the larger.
fn pair_structure(
    score: &impl Fn(&Path, &Path) -> Option<(u8, u8)>,
    thresholds: &LookalikeThresholds,
    left: &LookalikePhoto,
    right: &LookalikePhoto,
) -> Option<u8> {
    let (reference, candidate) = if is_reference(left, right) {
        (left, right)
    } else {
        (right, left)
    };
    joining_structure(score, thresholds, &candidate.path, &reference.path)
}

fn joining_structure(
    score: &impl Fn(&Path, &Path) -> Option<(u8, u8)>,
    thresholds: &LookalikeThresholds,
    candidate: &Path,
    reference: &Path,
) -> Option<u8> {
    let (structure, color) = score(candidate, reference)?;
    if lookalike_joins_with(structure, color, thresholds) {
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
