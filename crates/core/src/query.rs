use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, OptionalExtension};

use crate::store::{Store, StoreError};
use crate::MemberKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderTag {
    Clear,
    Resolved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderNode {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub direct_duplicate_files: u32,
    pub direct_file_count: u32,
    pub tag: Option<FolderTag>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFile {
    pub name: String,
    pub relative_path: String,
    pub content_created: Option<String>,
    pub member_id: Option<i64>,
    pub group_id: Option<i64>,
    pub group_copy_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedFolderFile {
    pub name: String,
    pub relative_path: String,
    pub path: PathBuf,
    pub member_id: Option<i64>,
    pub group_id: Option<i64>,
    pub group_copy_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderGroupRef {
    pub group_id: i64,
    pub file_name: String,
    pub files_from_folder: u32,
    pub copy_count: u32,
    pub thumb_member_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberView {
    pub id: i64,
    pub relative_path: String,
    pub size: u64,
    pub percent: u8,
    pub kind: MemberKind,
    pub checked: bool,
    pub resolved: bool,
    pub bar: Option<u8>,
    pub content_created: Option<String>,
    pub file_created: Option<String>,
    pub file_modified: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupDetail {
    pub group_id: i64,
    pub preview_member_id: i64,
    pub members: Vec<MemberView>,
}

struct StoredFolder {
    id: i64,
    parent_id: Option<i64>,
    rel_path: String,
    name: String,
    resolved: bool,
}

struct StoredMember {
    id: i64,
    path: String,
    size: u64,
    percent: u8,
    kind: MemberKind,
    checked: bool,
}

pub fn folder_tree(store: &Store, scan_id: i64) -> Result<Vec<FolderNode>, StoreError> {
    let root = scan_root(store, scan_id)?;
    let walked = collect_dirs(&root)?;
    sync_folders(store, scan_id, &root, &walked.dirs)?;
    let folders = load_folders(store, scan_id)?;
    let counts = direct_counts(store, scan_id, &root)?;
    let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
    for folder in &folders {
        if let Some(parent_id) = folder.parent_id {
            children.entry(parent_id).or_default().push(folder.id);
        }
    }
    let by_id: HashMap<i64, &StoredFolder> =
        folders.iter().map(|folder| (folder.id, folder)).collect();
    let mut has_duplicate = HashMap::new();
    for folder in &folders {
        subtree_has_duplicate(folder.id, &by_id, &counts, &children, &mut has_duplicate);
    }

    let mut nodes = Vec::with_capacity(folders.len());
    for folder in folders {
        let direct = counts.get(&folder.rel_path).copied().unwrap_or(0);
        let files = walked
            .file_counts
            .get(&folder.rel_path)
            .copied()
            .unwrap_or(0);
        let tag = if folder.resolved {
            Some(FolderTag::Resolved)
        } else if !has_duplicate.get(&folder.id).copied().unwrap_or(false) {
            Some(FolderTag::Clear)
        } else {
            None
        };
        nodes.push(FolderNode {
            id: folder.id,
            parent_id: folder.parent_id,
            name: folder.name,
            direct_duplicate_files: direct,
            direct_file_count: files,
            tag,
        });
    }
    Ok(nodes)
}

pub fn groups_for_folder(store: &Store, folder_id: i64) -> Result<Vec<FolderGroupRef>, StoreError> {
    let (scan_id, rel_path) = folder_location(store, folder_id)?;
    let root = scan_root(store, scan_id)?;
    let conn = store.connection();
    let mut stmt = conn
        .prepare(
            "SELECT g.id, m.id, m.path
             FROM duplicate_group g
             JOIN group_member m ON m.group_id = g.id
             WHERE g.scan_id = ?1
             ORDER BY g.reclaimable_bytes DESC, g.position ASC, m.position ASC",
        )
        .map_err(sqlite_error)?;
    let rows = stmt
        .query_map(params![scan_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_error)?;

    let mut order = Vec::new();
    let mut groups: HashMap<i64, Vec<(i64, String)>> = HashMap::new();
    for (group_id, member_id, path) in rows {
        if !groups.contains_key(&group_id) {
            order.push(group_id);
        }
        groups.entry(group_id).or_default().push((member_id, path));
    }

    let mut refs = Vec::new();
    for group_id in order {
        let members = &groups[&group_id];
        let mut from_folder: Vec<(i64, String)> = members
            .iter()
            .filter(|(_, path)| {
                parent_rel(&root, Path::new(path)).as_deref() == Some(rel_path.as_str())
            })
            .cloned()
            .collect();
        if from_folder.is_empty() {
            continue;
        }
        from_folder.sort_by(|left, right| {
            file_name(&left.1)
                .cmp(&file_name(&right.1))
                .then(left.0.cmp(&right.0))
        });
        let (thumb_member_id, path) = from_folder[0].clone();
        refs.push(FolderGroupRef {
            group_id,
            file_name: file_name(&path),
            files_from_folder: u32_from_usize(from_folder.len())?,
            copy_count: u32_from_usize(members.len())?,
            thumb_member_id,
        });
    }
    Ok(refs)
}

pub fn files_for_folder(store: &Store, folder_id: i64) -> Result<Vec<FolderFile>, StoreError> {
    let listed = list_folder_files(store, folder_id)?;
    Ok(fill_content_created(listed))
}

pub fn list_folder_files(
    store: &Store,
    folder_id: i64,
) -> Result<Vec<ListedFolderFile>, StoreError> {
    let (scan_id, rel_path) = folder_location(store, folder_id)?;
    let root = scan_root(store, scan_id)?;
    let dir = if rel_path.is_empty() {
        root.clone()
    } else {
        root.join(&rel_path)
    };
    let mut membership = HashMap::<String, (i64, i64, u32)>::new();
    let conn = store.connection();
    let mut stmt = conn
        .prepare(
            "SELECT g.id, m.id, m.path,
                    (SELECT COUNT(*) FROM group_member c WHERE c.group_id = g.id)
             FROM duplicate_group g
             JOIN group_member m ON m.group_id = g.id
             WHERE g.scan_id = ?1",
        )
        .map_err(sqlite_error)?;
    let rows = stmt
        .query_map(params![scan_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(sqlite_error)?;
    for row in rows {
        let (group_id, member_id, path, count) = row.map_err(sqlite_error)?;
        let absolute = PathBuf::from(&path);
        if parent_rel(&root, &absolute).as_deref() != Some(rel_path.as_str()) {
            continue;
        }
        membership.insert(
            path,
            (group_id, member_id, u32_from_usize(count as usize)?),
        );
    }
    let entries = fs::read_dir(&dir).map_err(|err| StoreError::Io {
        path: dir.clone(),
        message: err.to_string(),
    })?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| StoreError::Io {
            path: dir.clone(),
            message: err.to_string(),
        })?;
        let file_type = entry.file_type().map_err(|err| StoreError::Io {
            path: entry.path(),
            message: err.to_string(),
        })?;
        if !file_type.is_file() || file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let relative_path = relative_to_root(&root, &path);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let key = path.to_string_lossy().into_owned();
        let joined = membership.get(&key).copied();
        files.push(ListedFolderFile {
            name,
            relative_path,
            path,
            member_id: joined.map(|(_, member_id, _)| member_id),
            group_id: joined.map(|(group_id, _, _)| group_id),
            group_copy_count: joined.map(|(_, _, count)| count),
        });
    }
    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    Ok(files)
}

pub fn fill_content_created(listed: Vec<ListedFolderFile>) -> Vec<FolderFile> {
    let dates = content_created_many(&listed.iter().map(|file| file.path.clone()).collect::<Vec<_>>());
    listed
        .into_iter()
        .zip(dates)
        .map(|(file, content_created)| FolderFile {
            name: file.name,
            relative_path: file.relative_path,
            content_created,
            member_id: file.member_id,
            group_id: file.group_id,
            group_copy_count: file.group_copy_count,
        })
        .collect()
}

fn content_created_many(paths: &[PathBuf]) -> Vec<Option<String>> {
    if paths.is_empty() {
        return Vec::new();
    }
    const CHUNK: usize = 48;
    let chunks: Vec<(usize, &[PathBuf])> = paths.chunks(CHUNK).enumerate().collect();
    let chunk_count = chunks.len();
    let jobs = Mutex::new(chunks.into_iter());
    let mut grouped = vec![Vec::new(); chunk_count];
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let workers = chunk_count.clamp(1, 8);
        for _ in 0..workers {
            let tx = tx.clone();
            let jobs = &jobs;
            scope.spawn(move || {
                loop {
                    let next = jobs.lock().expect("content date jobs").next();
                    let Some((index, chunk)) = next else {
                        break;
                    };
                    let _ = tx.send((index, dates_for_chunk(chunk)));
                }
            });
        }
        drop(tx);
        while let Ok((index, dates)) = rx.recv() {
            grouped[index] = dates;
        }
    });
    grouped.into_iter().flatten().collect()
}

fn dates_for_chunk(paths: &[PathBuf]) -> Vec<Option<String>> {
    let output = Command::new("mdls")
        .arg("-name")
        .arg("kMDItemContentCreationDate")
        .args(paths)
        .output();
    let Ok(output) = output else {
        return vec![None; paths.len()];
    };
    if !output.status.success() {
        return vec![None; paths.len()];
    }
    let text = String::from_utf8(output.stdout).unwrap_or_default();
    let mut dates = Vec::with_capacity(paths.len());
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let value = line.split_once('=').map(|(_, value)| value).unwrap_or(line);
        dates.push(parse_mdls_date(value));
    }
    dates.resize(paths.len(), None);
    dates
}

pub fn group_detail(store: &Store, group_id: i64) -> Result<GroupDetail, StoreError> {
    let conn = store.connection();
    let header = conn
        .query_row(
            "SELECT g.scan_id, g.largest_path, s.root
             FROM duplicate_group g
             JOIN scan s ON s.id = g.scan_id
             WHERE g.id = ?1",
            params![group_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()
        .map_err(sqlite_error)?;
    let Some((scan_id, largest_path, root)) = header else {
        return Err(StoreError::Sqlite(format!("unknown group {group_id}")));
    };
    let root = PathBuf::from(root);

    let mut stmt = conn
        .prepare(
            "SELECT id, path, size, percent, kind, checked
             FROM group_member
             WHERE group_id = ?1",
        )
        .map_err(sqlite_error)?;
    let mut members = stmt
        .query_map(params![group_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_error)?;
    if members.is_empty() {
        return Err(StoreError::Sqlite(format!(
            "group {group_id} has no members"
        )));
    }

    let resolved = resolved_folders(store, scan_id)?;
    let mut stored = Vec::with_capacity(members.len());
    for (id, path, size, percent, kind, checked) in members.drain(..) {
        stored.push(StoredMember {
            id,
            path,
            size: u64_from_sql(size)?,
            percent: u8::try_from(percent)
                .map_err(|_| StoreError::Sqlite("member percent is out of range".to_string()))?,
            kind: member_kind(&kind)?,
            checked: checked != 0,
        });
    }
    stored.sort_by(|left, right| {
        right
            .percent
            .cmp(&left.percent)
            .then_with(|| left.path.cmp(&right.path))
    });

    let bars = bar_indexes(&root, &stored)?;
    let preview_member_id = preview_member(&stored, &largest_path);
    let views = stored
        .iter()
        .map(|member| {
            let path = Path::new(&member.path);
            let relative_path = relative_to_root(&root, path);
            let parent = parent_rel(&root, path).unwrap_or_default();
            let (file_created, file_modified) = file_times(path);
            MemberView {
                id: member.id,
                relative_path,
                size: member.size,
                percent: member.percent,
                kind: member.kind,
                checked: member.checked,
                resolved: resolved.get(&parent).copied().unwrap_or(false),
                bar: bars.get(&parent).copied(),
                content_created: content_created(path),
                file_created,
                file_modified,
            }
        })
        .collect();

    Ok(GroupDetail {
        group_id,
        preview_member_id,
        members: views,
    })
}

fn sync_folders(
    store: &Store,
    scan_id: i64,
    root: &Path,
    dirs: &[PathBuf],
) -> Result<(), StoreError> {
    let conn = store.connection();
    let mut seen = HashSet::new();
    for dir in dirs {
        let rel_path = relative_to_root(root, dir);
        let name = folder_name(root, &rel_path);
        seen.insert(rel_path.clone());
        conn.execute(
            "INSERT INTO folder (scan_id, rel_path, name, resolved)
             VALUES (?1, ?2, ?3, 0)
             ON CONFLICT(scan_id, rel_path) DO UPDATE SET name = excluded.name",
            params![scan_id, rel_path, name],
        )
        .map_err(sqlite_error)?;
    }

    let mut stmt = conn
        .prepare("SELECT id, rel_path FROM folder WHERE scan_id = ?1")
        .map_err(sqlite_error)?;
    let existing = stmt
        .query_map(params![scan_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_error)?;

    let mut ids = HashMap::new();
    for (id, rel_path) in existing {
        if !seen.contains(&rel_path) {
            conn.execute("DELETE FROM folder WHERE id = ?1", params![id])
                .map_err(sqlite_error)?;
            continue;
        }
        ids.insert(rel_path, id);
    }

    for (rel_path, id) in &ids {
        let parent_id = parent_key(rel_path)
            .and_then(|parent| ids.get(parent))
            .copied();
        conn.execute(
            "UPDATE folder SET parent_id = ?1 WHERE id = ?2",
            params![parent_id, id],
        )
        .map_err(sqlite_error)?;
    }
    Ok(())
}

fn load_folders(store: &Store, scan_id: i64) -> Result<Vec<StoredFolder>, StoreError> {
    let conn = store.connection();
    let mut stmt = conn
        .prepare(
            "SELECT id, parent_id, rel_path, name, resolved
             FROM folder
             WHERE scan_id = ?1
             ORDER BY rel_path ASC",
        )
        .map_err(sqlite_error)?;
    let folders = stmt
        .query_map(params![scan_id], |row| {
            Ok(StoredFolder {
                id: row.get(0)?,
                parent_id: row.get(1)?,
                rel_path: row.get(2)?,
                name: row.get(3)?,
                resolved: row.get::<_, i64>(4)? != 0,
            })
        })
        .map_err(sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_error)?;
    Ok(folders)
}

fn direct_counts(
    store: &Store,
    scan_id: i64,
    root: &Path,
) -> Result<HashMap<String, u32>, StoreError> {
    let conn = store.connection();
    let mut stmt = conn
        .prepare(
            "SELECT m.path, g.id
             FROM group_member m
             JOIN duplicate_group g ON g.id = m.group_id
             WHERE g.scan_id = ?1",
        )
        .map_err(sqlite_error)?;
    let rows = stmt
        .query_map(params![scan_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_error)?;
    let mut groups_by_folder: HashMap<String, std::collections::HashSet<i64>> = HashMap::new();
    for (path, group_id) in rows {
        let Some(parent) = parent_rel(root, Path::new(&path)) else {
            continue;
        };
        groups_by_folder.entry(parent).or_default().insert(group_id);
    }
    let mut counts: HashMap<String, u32> = HashMap::new();
    for (folder, groups) in groups_by_folder {
        let count = u32::try_from(groups.len()).map_err(|_| {
            StoreError::Sqlite("duplicate group count does not fit in u32".to_string())
        })?;
        counts.insert(folder, count);
    }
    Ok(counts)
}

fn subtree_has_duplicate(
    id: i64,
    folders: &HashMap<i64, &StoredFolder>,
    counts: &HashMap<String, u32>,
    children: &HashMap<i64, Vec<i64>>,
    memo: &mut HashMap<i64, bool>,
) -> bool {
    if let Some(known) = memo.get(&id) {
        return *known;
    }
    let Some(folder) = folders.get(&id) else {
        return false;
    };
    let mut found = counts.get(&folder.rel_path).copied().unwrap_or(0) > 0;
    if let Some(kids) = children.get(&id) {
        for child in kids {
            if subtree_has_duplicate(*child, folders, counts, children, memo) {
                found = true;
            }
        }
    }
    memo.insert(id, found);
    found
}

fn folder_location(store: &Store, folder_id: i64) -> Result<(i64, String), StoreError> {
    let row = store
        .connection()
        .query_row(
            "SELECT scan_id, rel_path FROM folder WHERE id = ?1",
            params![folder_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(sqlite_error)?;
    row.ok_or_else(|| StoreError::Sqlite(format!("unknown folder {folder_id}")))
}

fn scan_root(store: &Store, scan_id: i64) -> Result<PathBuf, StoreError> {
    let root = store
        .connection()
        .query_row(
            "SELECT root FROM scan WHERE id = ?1",
            params![scan_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_error)?;
    root.map(PathBuf::from)
        .ok_or_else(|| StoreError::Sqlite(format!("unknown scan {scan_id}")))
}

fn resolved_folders(store: &Store, scan_id: i64) -> Result<HashMap<String, bool>, StoreError> {
    let conn = store.connection();
    let mut stmt = conn
        .prepare("SELECT rel_path, resolved FROM folder WHERE scan_id = ?1")
        .map_err(sqlite_error)?;
    let rows = stmt
        .query_map(params![scan_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? != 0))
        })
        .map_err(sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_error)?;
    Ok(rows.into_iter().collect())
}

struct WalkedDirs {
    dirs: Vec<PathBuf>,
    file_counts: HashMap<String, u32>,
}

fn collect_dirs(root: &Path) -> Result<WalkedDirs, StoreError> {
    let mut dirs = Vec::new();
    let mut file_counts: HashMap<String, usize> = HashMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        dirs.push(dir.clone());
        let entries = fs::read_dir(&dir).map_err(|err| StoreError::Io {
            path: dir.clone(),
            message: err.to_string(),
        })?;
        for entry in entries {
            let entry = entry.map_err(|err| StoreError::Io {
                path: dir.clone(),
                message: err.to_string(),
            })?;
            let path = entry.path();
            let file_type = entry.file_type().map_err(|err| StoreError::Io {
                path: path.clone(),
                message: err.to_string(),
            })?;
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push(path);
                continue;
            }
            if file_type.is_file() {
                let rel = relative_to_root(root, &dir);
                *file_counts.entry(rel).or_insert(0) += 1;
            }
        }
    }
    dirs.sort();
    let file_counts = file_counts
        .into_iter()
        .map(|(path, count)| Ok((path, u32_from_usize(count)?)))
        .collect::<Result<HashMap<_, _>, _>>()?;
    Ok(WalkedDirs { dirs, file_counts })
}

fn preview_member(members: &[StoredMember], largest_path: &str) -> i64 {
    let mut best = &members[0];
    for member in members.iter().skip(1) {
        let larger = member.size > best.size;
        let same_size = member.size == best.size;
        let matches_largest = member.path == largest_path && best.path != largest_path;
        let smaller_path = member.path < best.path && best.path != largest_path;
        if larger || (same_size && (matches_largest || smaller_path)) {
            best = member;
        }
    }
    best.id
}

fn bar_indexes(root: &Path, members: &[StoredMember]) -> Result<HashMap<String, u8>, StoreError> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for member in members {
        let Some(parent) = parent_rel(root, Path::new(&member.path)) else {
            continue;
        };
        *counts.entry(parent).or_insert(0) += 1;
    }
    let mut folders: Vec<String> = counts
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .map(|(path, _)| path)
        .collect();
    folders.sort();
    let mut indexes = HashMap::new();
    for (index, path) in folders.into_iter().enumerate() {
        let index = u8::try_from(index)
            .map_err(|_| StoreError::Sqlite("folder bar index does not fit in u8".to_string()))?;
        indexes.insert(path, index);
    }
    Ok(indexes)
}

fn folder_name(root: &Path, rel_path: &str) -> String {
    if rel_path.is_empty() {
        return root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    Path::new(rel_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel_path.to_string())
}

fn parent_key(rel_path: &str) -> Option<&str> {
    if rel_path.is_empty() {
        None
    } else {
        match rel_path.rfind('/') {
            Some(index) => Some(&rel_path[..index]),
            None => Some(""),
        }
    }
}

fn parent_rel(root: &Path, path: &Path) -> Option<String> {
    let parent = path.parent()?;
    if parent == root || parent.starts_with(root) {
        Some(relative_to_root(root, parent))
    } else {
        None
    }
}

fn relative_to_root(root: &Path, path: &Path) -> String {
    if path == root {
        return String::new();
    }
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

fn u32_from_usize(value: usize) -> Result<u32, StoreError> {
    u32::try_from(value).map_err(|_| StoreError::Sqlite("count does not fit in u32".to_string()))
}

fn u64_from_sql(value: i64) -> Result<u64, StoreError> {
    u64::try_from(value).map_err(|_| StoreError::Sqlite("stored integer is negative".to_string()))
}

fn member_kind(kind: &str) -> Result<MemberKind, StoreError> {
    match kind {
        "exact" => Ok(MemberKind::Exact),
        "similar" => Ok(MemberKind::Similar),
        "name" => Ok(MemberKind::Name),
        _ => Err(StoreError::Sqlite(format!("unknown member kind {kind}"))),
    }
}

fn file_times(path: &Path) -> (Option<String>, Option<String>) {
    let Ok(meta) = path.metadata() else {
        return (None, None);
    };
    (
        meta.created().ok().and_then(iso_utc),
        meta.modified().ok().and_then(iso_utc),
    )
}

fn iso_utc(time: SystemTime) -> Option<String> {
    let secs = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(iso_from_secs(secs))
}

fn iso_from_secs(secs: u64) -> String {
    let (year, month, day, hour, minute, second) = civil_utc(secs);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_utc(secs: u64) -> (i32, u8, u8, u8, u8, u8) {
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let hour = (tod / 3_600) as u8;
    let minute = ((tod % 3_600) / 60) as u8;
    let second = (tod % 60) as u8;
    let (year, month, day) = civil_from_days(days);
    (year, month, day, hour, minute, second)
}

/// Days since 1970-01-01 to a civil date. Algorithm by Howard Hinnant.
fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u8;
    let year = if month <= 2 { year + 1 } else { year };
    (year as i32, month, day)
}

fn content_created(path: &Path) -> Option<String> {
    let output = Command::new("mdls")
        .args(["-name", "kMDItemContentCreationDate", "-raw"])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    parse_mdls_date(&text)
}

fn parse_mdls_date(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('\0');
    if raw.is_empty() || raw == "(null)" {
        return None;
    }
    let mut parts = raw.split_whitespace();
    let date = parts.next()?;
    let time = parts.next()?;
    let offset = parts.next()?;
    if date.len() != 10 || time.len() != 8 || offset.len() != 5 {
        return None;
    }
    let sign = offset.chars().next()?;
    if sign != '+' && sign != '-' {
        return None;
    }
    let hours = &offset[1..3];
    let minutes = &offset[3..5];
    if !hours.chars().all(|ch| ch.is_ascii_digit()) || !minutes.chars().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    Some(format!("{date}T{time}{sign}{hours}:{minutes}"))
}

#[cfg(test)]
mod tests {
    use super::parse_mdls_date;

    #[test]
    fn spotlight_content_created_becomes_an_iso_date() {
        assert_eq!(
            parse_mdls_date("2023-11-06 21:19:13 +0000\0"),
            Some("2023-11-06T21:19:13+00:00".to_string())
        );
        assert_eq!(parse_mdls_date("(null)"), None);
        assert_eq!(parse_mdls_date(""), None);
    }

    #[test]
    fn unix_epoch_is_1970_01_01() {
        assert_eq!(super::iso_from_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::iso_from_secs(86_400), "1970-01-02T00:00:00Z");
    }
}

fn sqlite_error(err: rusqlite::Error) -> StoreError {
    StoreError::Sqlite(err.to_string())
}
