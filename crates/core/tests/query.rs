use core::{
    files_for_folder, folder_tree, group_detail, groups_for_folder, open_store, rename_member,
    run_scan, FolderNode, FolderTag, MatchOptions, Store,
};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir {
    base: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("photo-tool-query-{label}-{nanos}-{id}"));
        fs::create_dir_all(&base).unwrap();
        Self { base }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.join(rel)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

struct Library {
    store: Store,
    _dir: TempDir,
    db: PathBuf,
    scan_id: i64,
    january_id: i64,
    backup_id: i64,
    group_id: i64,
    member_id: i64,
}

fn jpeg_bytes() -> Vec<u8> {
    let image = RgbImage::from_pixel(16, 16, Rgb([12, 80, 160]));
    let mut cursor = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut cursor, 90);
    encoder
        .encode(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    cursor.into_inner()
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

/// `library/2019/january` has two identical photos, `library/2019/february` has one unique
/// file, and `library/backup` has one copy of the january photo.
fn library(label: &str) -> Library {
    let dir = TempDir::new(label);
    let root = dir.path("library");
    let bytes = jpeg_bytes();
    write_file(&root.join("2019/january/photo.jpg"), &bytes);
    write_file(&root.join("2019/january/photo-b.jpg"), &bytes);
    write_file(&root.join("2019/february/only.txt"), b"unique-february");
    write_file(&root.join("backup/photo.jpg"), &bytes);

    let db = dir.path("cache.sqlite");
    let store = open_store(&db).unwrap();
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(!outcome.stopped);
    let scan_id = outcome.scan_id;
    let nodes = folder_tree(&store, scan_id).unwrap();
    let january_id = id_named(&nodes, "january");
    let backup_id = id_named(&nodes, "backup");
    let rows = groups_for_folder(&store, january_id).unwrap();
    let group_id = rows[0].group_id;
    let detail = group_detail(&store, group_id).unwrap();
    let member_id = detail.members[0].id;

    Library {
        store,
        _dir: dir,
        db,
        scan_id,
        january_id,
        backup_id,
        group_id,
        member_id,
    }
}

fn id_named(nodes: &[FolderNode], name: &str) -> i64 {
    nodes.iter().find(|node| node.name == name).unwrap().id
}

fn count(nodes: &[FolderNode], name: &str) -> u32 {
    nodes
        .iter()
        .find(|node| node.name == name)
        .unwrap()
        .direct_duplicate_files
}

fn files(nodes: &[FolderNode], name: &str) -> u32 {
    nodes
        .iter()
        .find(|node| node.name == name)
        .unwrap()
        .direct_file_count
}

fn tag(nodes: &[FolderNode], name: &str) -> Option<FolderTag> {
    nodes.iter().find(|node| node.name == name).unwrap().tag
}

#[test]
fn counters_are_groups_in_the_folder_and_clear_covers_the_subtree() {
    let lib = library("counters");
    let nodes = folder_tree(&lib.store, lib.scan_id).unwrap();
    assert_eq!(count(&nodes, "january"), 1);
    assert_eq!(count(&nodes, "2019"), 0);
    assert_eq!(files(&nodes, "january"), 2);
    assert_eq!(files(&nodes, "february"), 1);
    assert_eq!(files(&nodes, "2019"), 0);
    assert_eq!(files(&nodes, "backup"), 1);
    assert_eq!(files(&nodes, "library"), 0);
    assert_eq!(tag(&nodes, "february"), Some(FolderTag::Clear));
    assert_eq!(tag(&nodes, "2019"), None);
}

#[test]
fn resolved_stays_when_duplicates_remain() {
    let lib = library("resolved");
    lib.store.set_resolved(lib.backup_id, true).unwrap();
    assert_eq!(
        tag(&folder_tree(&lib.store, lib.scan_id).unwrap(), "backup"),
        Some(FolderTag::Resolved)
    );
    assert!(count(&folder_tree(&lib.store, lib.scan_id).unwrap(), "backup") >= 1);
}

#[test]
fn resolved_does_not_carry_to_the_next_scan() {
    let lib = library("resolved-next");
    lib.store.set_resolved(lib.backup_id, true).unwrap();
    let outcome = run_scan(
        &lib.store,
        &lib._dir.path("library"),
        &MatchOptions::default(),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert!(!outcome.stopped);
    let nodes = folder_tree(&lib.store, outcome.scan_id).unwrap();
    assert_eq!(tag(&nodes, "backup"), None);
    let detail = group_detail(
        &lib.store,
        groups_for_folder(&lib.store, id_named(&nodes, "january"))
            .unwrap()[0]
            .group_id,
    )
    .unwrap();
    assert!(detail.members.iter().all(|member| !member.resolved));
}

#[test]
fn one_middle_row_when_two_files_from_the_folder_share_a_group() {
    let lib = library("middle");
    let rows = groups_for_folder(&lib.store, lib.january_id).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].files_from_folder, 2);
    assert!(rows[0].copy_count >= 2);
}

#[test]
fn folder_files_include_a_loose_file_and_group_membership() {
    let lib = library("folder-files");
    let loose = lib._dir.path("library").join("2019").join("january").join("only.jpg");
    std::fs::write(&loose, b"loose").unwrap();
    let files = files_for_folder(&lib.store, lib.january_id).unwrap();
    let lone = files.iter().find(|file| file.name == "only.jpg").unwrap();
    assert_eq!(lone.relative_path, "2019/january/only.jpg");
    assert_eq!(lone.member_id, None);
    assert_eq!(lone.group_id, None);
    assert_eq!(lone.group_copy_count, None);
    let grouped: Vec<_> = files.iter().filter(|file| file.group_id.is_some()).collect();
    assert!(grouped.len() >= 2);
    assert!(grouped.iter().all(|file| file.group_copy_count.unwrap() >= 2));
    assert!(files.iter().all(|file| !file.relative_path.contains("backup")));
}

#[test]
fn bars_mark_only_folders_with_two_or_more_files_and_members_sort_by_percent() {
    let lib = library("bars");
    let detail = group_detail(&lib.store, lib.group_id).unwrap();
    let percents: Vec<_> = detail.members.iter().map(|member| member.percent).collect();
    let mut sorted = percents.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(percents, sorted);
    let january: Vec<_> = detail
        .members
        .iter()
        .filter(|member| member.relative_path.starts_with("2019/january/"))
        .collect();
    assert!(january.len() >= 2);
    assert!(january.iter().all(|member| member.bar.is_some()));
    assert!(detail
        .members
        .iter()
        .filter(|member| member.relative_path.starts_with("backup/"))
        .all(|member| member.bar.is_none()));
}

#[test]
fn a_renamed_copy_keeps_its_new_name_when_the_group_is_opened_from_the_other_folder() {
    let lib = library("rename");
    let detail = group_detail(&lib.store, lib.group_id).unwrap();
    let january = detail
        .members
        .iter()
        .find(|member| member.relative_path == "2019/january/photo.jpg")
        .unwrap();
    let relative = rename_member(&lib.store, january.id, " sunrise ").unwrap();
    assert_eq!(relative, "2019/january/sunrise.jpg");
    assert!(rename_member(&lib.store, january.id, "photo-b").is_err());
    let from_backup = groups_for_folder(&lib.store, lib.backup_id).unwrap();
    let again = group_detail(&lib.store, from_backup[0].group_id).unwrap();
    assert!(again
        .members
        .iter()
        .any(|member| member.relative_path == "2019/january/sunrise.jpg"));
    assert!(again
        .members
        .iter()
        .any(|member| member.relative_path == "backup/photo.jpg"));
}

#[test]
fn checks_survive_reopen() {
    let lib = library("checks");
    lib.store.set_checked(lib.member_id, true).unwrap();
    let again = open_store(&lib.db).unwrap();
    assert!(group_detail(&again, lib.group_id)
        .unwrap()
        .members
        .iter()
        .any(|member| member.id == lib.member_id && member.checked));
}
