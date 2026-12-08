use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::hash::{ContentHash, ExactGroup};
use crate::JOIN_PERCENT;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoredPhoto {
    pub path: PathBuf,
    pub size: u64,
    pub hash: ContentHash,
}

#[derive(Clone)]
struct Item {
    path: PathBuf,
    size: u64,
    hash: ContentHash,
}

struct Cluster {
    files: Vec<Item>,
}

#[derive(Clone, Copy)]
struct Choice {
    percent: u8,
    host: usize,
}

pub fn assemble_groups(
    exact: Vec<ExactGroup>,
    photos: &[ScoredPhoto],
    score: impl Fn(&Path, &Path) -> Option<u8>,
) -> Vec<Group> {
    let mut clusters = Vec::new();
    let mut path_cluster: HashMap<PathBuf, usize> = HashMap::new();
    let mut hash_cluster: HashMap<String, usize> = HashMap::new();

    for group in exact {
        if group.paths.len() < 2 {
            continue;
        }
        let index = clusters.len();
        let mut files = Vec::with_capacity(group.paths.len());
        for path in group.paths {
            if path_cluster.contains_key(&path) {
                continue;
            }
            path_cluster.insert(path.clone(), index);
            files.push(Item {
                path,
                size: group.size,
                hash: group.hash.clone(),
            });
        }
        if files.len() < 2 {
            for file in &files {
                path_cluster.remove(&file.path);
            }
            continue;
        }
        hash_cluster.entry(group.hash.0.clone()).or_insert(index);
        clusters.push(Cluster { files });
    }

    for photo in photos {
        let Some(&index) = hash_cluster.get(&photo.hash.0) else {
            continue;
        };
        if path_cluster.contains_key(&photo.path) {
            continue;
        }
        path_cluster.insert(photo.path.clone(), index);
        clusters[index].files.push(Item {
            path: photo.path.clone(),
            size: photo.size,
            hash: photo.hash.clone(),
        });
    }

    // A photo with no byte-identical partner still seeds a group when it scores
    // at or above the cutoff against another photo. The larger file is the reference.
    for photo in photos {
        if path_cluster.contains_key(&photo.path) {
            continue;
        }
        let index = clusters.len();
        path_cluster.insert(photo.path.clone(), index);
        hash_cluster.entry(photo.hash.0.clone()).or_insert(index);
        clusters.push(Cluster {
            files: vec![Item {
                path: photo.path.clone(),
                size: photo.size,
                hash: photo.hash.clone(),
            }],
        });
    }

    let mut cluster_choice: Vec<Option<Choice>> = vec![None; clusters.len()];
    let mut loose: Vec<(Item, usize)> = Vec::new();

    for photo in photos {
        let home = path_cluster
            .get(&photo.path)
            .copied()
            .or_else(|| hash_cluster.get(&photo.hash.0).copied());
        let Some(choice) = best_host(&clusters, home, &photo.path, &score) else {
            continue;
        };
        if let Some(home) = home {
            if improves(&choice, cluster_choice[home].as_ref(), &clusters) {
                cluster_choice[home] = Some(choice);
            }
        } else {
            loose.push((
                Item {
                    path: photo.path.clone(),
                    size: photo.size,
                    hash: photo.hash.clone(),
                },
                choice.host,
            ));
        }
    }

    let mut parent: Vec<usize> = (0..clusters.len()).collect();
    for (index, choice) in cluster_choice.iter().enumerate() {
        if let Some(choice) = choice {
            unite(&mut parent, index, choice.host);
        }
    }

    let mut grouped: Vec<Vec<Item>> = (0..clusters.len()).map(|_| Vec::new()).collect();
    for (index, cluster) in clusters.into_iter().enumerate() {
        let root = find(&mut parent, index);
        grouped[root].extend(cluster.files);
    }
    for (item, host) in loose {
        let root = find(&mut parent, host);
        if grouped[root].iter().any(|file| file.path == item.path) {
            continue;
        }
        grouped[root].push(item);
    }

    let mut groups = Vec::new();
    for files in grouped {
        if files.len() < 2 {
            continue;
        }
        groups.extend(finish_group(&files, &score));
    }
    groups.sort_by(|a, b| {
        b.reclaimable_bytes
            .cmp(&a.reclaimable_bytes)
            .then_with(|| a.largest_path.cmp(&b.largest_path))
    });
    groups
}

fn best_host(
    clusters: &[Cluster],
    home: Option<usize>,
    candidate: &Path,
    score: &impl Fn(&Path, &Path) -> Option<u8>,
) -> Option<Choice> {
    let mut best: Option<Choice> = None;
    for (host, cluster) in clusters.iter().enumerate() {
        if Some(host) == home {
            continue;
        }
        let reference = &cluster.files[reference_index(&cluster.files)];
        let Some(percent) = score(candidate, &reference.path) else {
            continue;
        };
        if percent < JOIN_PERCENT {
            continue;
        }
        let choice = Choice { percent, host };
        if improves(&choice, best.as_ref(), clusters) {
            best = Some(choice);
        }
    }
    best
}

fn improves(candidate: &Choice, current: Option<&Choice>, clusters: &[Cluster]) -> bool {
    let Some(current) = current else {
        return true;
    };
    if candidate.percent != current.percent {
        return candidate.percent > current.percent;
    }
    let candidate_file =
        &clusters[candidate.host].files[reference_index(&clusters[candidate.host].files)];
    let current_file =
        &clusters[current.host].files[reference_index(&clusters[current.host].files)];
    if candidate_file.size != current_file.size {
        return candidate_file.size > current_file.size;
    }
    candidate_file.path < current_file.path
}

fn reference_index(files: &[Item]) -> usize {
    let mut best = 0;
    for (index, file) in files.iter().enumerate().skip(1) {
        let chosen = &files[best];
        let larger = file.size > chosen.size;
        let tie = file.size == chosen.size && file.path < chosen.path;
        if larger || tie {
            best = index;
        }
    }
    best
}

fn finish_group(files: &[Item], score: &impl Fn(&Path, &Path) -> Option<u8>) -> Vec<Group> {
    let reference = &files[reference_index(files)];
    let reference_path = reference.path.clone();
    let reference_size = reference.size;
    let reference_hash = reference.hash.clone();

    let mut hashes = Vec::new();
    for file in files {
        if !hashes.iter().any(|hash| hash == &file.hash) {
            hashes.push(file.hash.clone());
        }
    }

    let mut members = Vec::with_capacity(files.len());
    let mut kept_apart = Vec::new();
    for hash in &hashes {
        let exact = hash == &reference_hash;
        let cluster: Vec<&Item> = files.iter().filter(|file| &file.hash == hash).collect();
        // A None score does not qualify a file. One file at or above the cutoff keeps its exact-hash cluster.
        // A hash cluster of two or more that misses the cutoff against the emitted largest stays its own group.
        if !exact && !cluster_meets_cutoff(&cluster, &reference_path, score) {
            if cluster.len() >= 2 {
                kept_apart.push(cluster.into_iter().cloned().collect::<Vec<_>>());
            }
            continue;
        }
        for file in cluster {
            let (percent, kind) = if exact {
                (100, MemberKind::Exact)
            } else {
                let percent = score(&file.path, &reference_path).unwrap_or(0);
                (percent, MemberKind::Similar)
            };
            members.push(Member {
                path: file.path.clone(),
                size: file.size,
                percent,
                kind,
            });
        }
    }
    let mut groups = Vec::new();
    if members.len() >= 2 {
        members.sort_by(|a, b| b.percent.cmp(&a.percent).then_with(|| a.path.cmp(&b.path)));
        let total: u64 = members.iter().map(|member| member.size).sum();
        groups.push(Group {
            largest_path: reference_path,
            members,
            reclaimable_bytes: total - reference_size,
        });
    }
    for files in kept_apart {
        if let Some(group) = exact_cluster_group(&files) {
            groups.push(group);
        }
    }
    groups
}

fn exact_cluster_group(files: &[Item]) -> Option<Group> {
    if files.len() < 2 {
        return None;
    }
    let reference = &files[reference_index(files)];
    let mut members: Vec<Member> = files
        .iter()
        .map(|file| Member {
            path: file.path.clone(),
            size: file.size,
            percent: 100,
            kind: MemberKind::Exact,
        })
        .collect();
    members.sort_by(|a, b| b.percent.cmp(&a.percent).then_with(|| a.path.cmp(&b.path)));
    let total: u64 = members.iter().map(|member| member.size).sum();
    Some(Group {
        largest_path: reference.path.clone(),
        members,
        reclaimable_bytes: total - reference.size,
    })
}

fn cluster_meets_cutoff(
    cluster: &[&Item],
    largest_path: &Path,
    score: &impl Fn(&Path, &Path) -> Option<u8>,
) -> bool {
    cluster.iter().any(|file| {
        matches!(
            score(&file.path, largest_path),
            Some(percent) if percent >= JOIN_PERCENT
        )
    })
}

fn find(parent: &mut [usize], mut index: usize) -> usize {
    while parent[index] != index {
        parent[index] = parent[parent[index]];
        index = parent[index];
    }
    index
}

fn unite(parent: &mut [usize], left: usize, right: usize) {
    let left = find(parent, left);
    let right = find(parent, right);
    if left != right {
        parent[left] = right;
    }
}
