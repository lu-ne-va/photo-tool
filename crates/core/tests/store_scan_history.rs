use core::{
    list_saved_scans, open_store, prune_saved_scans, run_scan, LookalikeThresholds, MatchOptions,
    MemberKind,
};
use rusqlite::params;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDb {
    dir: PathBuf,
}

impl TempDb {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("photo-tool-scan-history-{nanos}-{id}"));
        Self { dir }
    }

    fn path(&self) -> PathBuf {
        self.dir.join("nested").join("cache.sqlite")
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn insert_scan(
    db_path: &Path,
    root: &str,
    folder_name: &str,
    finished_at_ms: i64,
    stopped: bool,
) -> i64 {
    let conn = rusqlite::Connection::open(db_path).unwrap();
    conn.execute(
        "INSERT INTO scan (root, folder_name, finished_at_ms, stopped, complete)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            root,
            folder_name,
            finished_at_ms,
            i64::from(stopped),
            i64::from(!stopped),
        ],
    )
    .unwrap();
    conn.last_insert_rowid()
}

#[test]
fn list_saved_scans_excludes_incomplete_scans() {
    let db = TempDb::new();
    let store = open_store(&db.path()).unwrap();
    let conn = rusqlite::Connection::open(&db.path()).unwrap();
    conn.execute(
        "INSERT INTO scan (root, folder_name, finished_at_ms, stopped, complete)
         VALUES ('/vol/done', 'done', 2000, 0, 1),
                ('/vol/partial', 'partial', 3000, 0, 0),
                ('/vol/stopped', 'stopped', 4000, 1, 0)",
        [],
    )
    .unwrap();
    let scans = list_saved_scans(&store).unwrap();
    assert_eq!(scans.len(), 1);
    assert_eq!(scans[0].folder_name, "done");
}

#[test]
fn list_saved_scans_returns_newest_successful_at_most_three() {
    let db = TempDb::new();
    let store = open_store(&db.path()).unwrap();

    insert_scan(&db.path(), "/vol/a", "a", 1000, false);
    insert_scan(&db.path(), "/vol/b", "b", 4000, false);
    insert_scan(&db.path(), "/vol/c", "c", 3000, false);
    insert_scan(&db.path(), "/vol/d", "d", 2000, false);
    insert_scan(&db.path(), "/vol/stopped", "stopped", 5000, true);

    let scans = list_saved_scans(&store).unwrap();
    assert_eq!(scans.len(), 3);
    assert_eq!(scans[0].finished_at_ms, 4000);
    assert_eq!(scans[1].finished_at_ms, 3000);
    assert_eq!(scans[2].finished_at_ms, 2000);
    assert!(scans.iter().all(|s| s.root != PathBuf::from("/vol/stopped")));
    assert!(scans.iter().all(|s| s.root != PathBuf::from("/vol/a")));
}

#[test]
fn prune_saved_scans_deletes_oldest_successful_and_thumb_dir() {
    let db = TempDb::new();
    let store = open_store(&db.path()).unwrap();
    let db_path = db.path();
    let db_parent = db_path.parent().unwrap();

    let oldest = insert_scan(&db.path(), "/vol/old", "old", 1000, false);
    insert_scan(&db.path(), "/vol/mid", "mid", 2000, false);
    insert_scan(&db.path(), "/vol/newer", "newer", 3000, false);
    let newest = insert_scan(&db.path(), "/vol/newest", "newest", 4000, false);

    let thumb_dir = db_parent.join(oldest.to_string());
    fs::create_dir_all(&thumb_dir).unwrap();
    fs::write(thumb_dir.join("1.jpg"), b"jpeg").unwrap();

    prune_saved_scans(&store).unwrap();

    assert!(!thumb_dir.exists());
    let remaining = list_saved_scans(&store).unwrap();
    assert_eq!(remaining.len(), 3);
    assert!(remaining.iter().all(|s| s.id != oldest));
    assert!(remaining.iter().any(|s| s.id == newest));
}

#[test]
fn open_store_migrates_scope_groups_into_scan_history() {
    let db = TempDb::new();
    fs::create_dir_all(db.path().parent().unwrap()).unwrap();
    let root = "/Volumes/Photos/Library";
    {
        let conn = rusqlite::Connection::open(&db.path()).unwrap();
        conn.execute_batch(
            "CREATE TABLE scope (
                id INTEGER PRIMARY KEY,
                root TEXT NOT NULL UNIQUE,
                stopped INTEGER NOT NULL DEFAULT 0,
                files_seen INTEGER NOT NULL DEFAULT 0,
                files_hashed INTEGER NOT NULL DEFAULT 0,
                photos_compared INTEGER NOT NULL DEFAULT 0,
                photos_matched INTEGER NOT NULL DEFAULT 0,
                skipped INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE duplicate_group (
                id INTEGER PRIMARY KEY,
                scope_id INTEGER NOT NULL,
                largest_path TEXT NOT NULL,
                reclaimable_bytes INTEGER NOT NULL,
                position INTEGER NOT NULL
            );
            CREATE TABLE group_member (
                id INTEGER PRIMARY KEY,
                group_id INTEGER NOT NULL,
                path TEXT NOT NULL,
                size INTEGER NOT NULL,
                percent INTEGER NOT NULL,
                kind TEXT NOT NULL,
                position INTEGER NOT NULL,
                checked INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE folder (
                id INTEGER PRIMARY KEY,
                scope_id INTEGER NOT NULL,
                parent_id INTEGER,
                rel_path TEXT NOT NULL,
                name TEXT NOT NULL,
                resolved INTEGER NOT NULL DEFAULT 0,
                UNIQUE (scope_id, rel_path)
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scope (id, root, stopped, files_hashed)
             VALUES (1, ?1, 0, 2)",
            params![root],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO duplicate_group (scope_id, largest_path, reclaimable_bytes, position)
             VALUES (1, ?1, 100, 0)",
            params![format!("{root}/a.jpg")],
        )
        .unwrap();
        let group_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO group_member (group_id, path, size, percent, kind, position)
             VALUES (?1, ?2, 10, 0, 'exact', 0)",
            params![group_id, format!("{root}/b.jpg")],
        )
        .unwrap();
    }

    let store = open_store(&db.path()).unwrap();
    let scans = list_saved_scans(&store).unwrap();
    assert_eq!(scans.len(), 1);
    assert_eq!(scans[0].id, 1);
    assert_eq!(scans[0].root, PathBuf::from(root));
    assert_eq!(scans[0].folder_name, "Library");

    let groups = store.groups(scans[0].id).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].members.len(), 1);
    assert_eq!(groups[0].members[0].kind, MemberKind::Exact);
}

#[test]
fn migrate_legacy_scope_preserves_non_contiguous_scope_ids() {
    let db = TempDb::new();
    fs::create_dir_all(db.path().parent().unwrap()).unwrap();
    let root_a = "/Volumes/Alpha/Photos";
    let root_b = "/Volumes/Beta/Archive";
    {
        let conn = rusqlite::Connection::open(&db.path()).unwrap();
        conn.execute_batch(
            "CREATE TABLE scope (
                id INTEGER PRIMARY KEY,
                root TEXT NOT NULL UNIQUE,
                stopped INTEGER NOT NULL DEFAULT 0,
                files_seen INTEGER NOT NULL DEFAULT 0,
                files_hashed INTEGER NOT NULL DEFAULT 0,
                photos_compared INTEGER NOT NULL DEFAULT 0,
                photos_matched INTEGER NOT NULL DEFAULT 0,
                skipped INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE duplicate_group (
                id INTEGER PRIMARY KEY,
                scope_id INTEGER NOT NULL,
                largest_path TEXT NOT NULL,
                reclaimable_bytes INTEGER NOT NULL,
                position INTEGER NOT NULL
            );
            CREATE TABLE group_member (
                id INTEGER PRIMARY KEY,
                group_id INTEGER NOT NULL,
                path TEXT NOT NULL,
                size INTEGER NOT NULL,
                percent INTEGER NOT NULL,
                kind TEXT NOT NULL,
                position INTEGER NOT NULL,
                checked INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE folder (
                id INTEGER PRIMARY KEY,
                scope_id INTEGER NOT NULL,
                parent_id INTEGER,
                rel_path TEXT NOT NULL,
                name TEXT NOT NULL,
                resolved INTEGER NOT NULL DEFAULT 0,
                UNIQUE (scope_id, rel_path)
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scope (id, root, stopped) VALUES (2, ?1, 0), (5, ?2, 0)",
            params![root_a, root_b],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO duplicate_group (scope_id, largest_path, reclaimable_bytes, position)
             VALUES (2, ?1, 10, 0), (5, ?2, 20, 0)",
            params![format!("{root_a}/a.jpg"), format!("{root_b}/x.jpg")],
        )
        .unwrap();
    }

    let store = open_store(&db.path()).unwrap();
    let scans = list_saved_scans(&store).unwrap();
    assert_eq!(scans.len(), 2);
    let scan_a = scans.iter().find(|s| s.id == 2).expect("scope 2 scan");
    let scan_b = scans.iter().find(|s| s.id == 5).expect("scope 5 scan");
    assert_eq!(scan_a.root, PathBuf::from(root_a));
    assert_eq!(scan_b.root, PathBuf::from(root_b));

    let groups_a = store.groups(2).unwrap();
    let groups_b = store.groups(5).unwrap();
    assert_eq!(groups_a.len(), 1);
    assert_eq!(groups_b.len(), 1);
    assert!(groups_a[0].largest_path.to_string_lossy().ends_with("a.jpg"));
    assert!(groups_b[0].largest_path.to_string_lossy().ends_with("x.jpg"));
}

#[test]
fn second_successful_write_keeps_first_scan_groups() {
    let db = TempDb::new();
    let root = db.dir.join("photos");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.jpg"), b"same").unwrap();
    fs::write(root.join("b.jpg"), b"same").unwrap();
    let store = open_store(&db.path()).unwrap();

    let first = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(!first.stopped);
    let second = run_scan(&store, &root, &MatchOptions::default(), &AtomicBool::new(false), |_| {}).unwrap();
    assert!(!second.stopped);
    assert_ne!(first.scan_id, second.scan_id);

    assert!(!store.groups(first.scan_id).unwrap().is_empty());
    assert!(!store.groups(second.scan_id).unwrap().is_empty());
}

#[test]
fn stopped_scan_is_not_listed_but_has_scan_id() {
    let db = TempDb::new();
    let root = db.dir.join("photos");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.jpg"), b"x").unwrap();
    fs::write(root.join("b.jpg"), vec![0u8; 2_000_000]).unwrap();
    let store = open_store(&db.path()).unwrap();
    let stop = AtomicBool::new(false);
    let outcome = run_scan(&store, &root, &MatchOptions::default(), &stop, |progress| {
        if progress.files_seen >= 1 {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert!(outcome.stopped);
    let listed = list_saved_scans(&store).unwrap();
    assert!(listed.iter().all(|s| s.id != outcome.scan_id));
    store.progress(outcome.scan_id).unwrap();
}

#[test]
fn open_store_deletes_stopped_scans_and_dependent_rows() {
    let db = TempDb::new();
    let store = open_store(&db.path()).unwrap();
    let stopped = insert_scan(&db.path(), "/vol/stop", "stop", 9000, true);
    {
        let conn = rusqlite::Connection::open(&db.path()).unwrap();
        conn.execute(
            "INSERT INTO duplicate_group (scan_id, largest_path, reclaimable_bytes, position)
             VALUES (?1, '/vol/stop/a.jpg', 1, 0)",
            params![stopped],
        )
        .unwrap();
        let group_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO group_member (group_id, path, size, percent, kind, position)
             VALUES (?1, '/vol/stop/b.jpg', 1, 0, 'exact', 0)",
            params![group_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO folder (scan_id, parent_id, rel_path, name, resolved)
             VALUES (?1, NULL, '', 'stop', 0)",
            params![stopped],
        )
        .unwrap();
    }
    let thumb_dir = db.path().parent().unwrap().join(stopped.to_string());
    fs::create_dir_all(&thumb_dir).unwrap();
    fs::write(thumb_dir.join("1.jpg"), b"x").unwrap();
    drop(store);

    let store = open_store(&db.path()).unwrap();
    assert!(list_saved_scans(&store).unwrap().is_empty());
    assert!(!thumb_dir.exists());
    drop(store);
    let conn = rusqlite::Connection::open(&db.path()).unwrap();
    let groups: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM duplicate_group WHERE scan_id = ?1",
            params![stopped],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(groups, 0);
}

#[test]
fn completed_scan_summary_includes_match_options() {
    let db = TempDb::new();
    let root = db.dir.join("photos");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.jpg"), b"same-bytes").unwrap();
    fs::write(root.join("b.jpg"), b"same-bytes").unwrap();

    let mut options = MatchOptions::default();
    options.match_names = false;
    options.match_lookalikes = true;
    options.lookalike = LookalikeThresholds {
        structure_join: 80,
        color_soft: 50,
        structure_color_waive: 90,
    };

    let store = open_store(&db.path()).unwrap();
    run_scan(
        &store,
        &root,
        &options,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();

    let scans = list_saved_scans(&store).unwrap();
    assert_eq!(scans.len(), 1);
    let summary = &scans[0];
    assert_eq!(summary.root, fs::canonicalize(&root).unwrap());
    assert!(!summary.match_names);
    assert!(summary.match_lookalikes);
    assert_eq!(summary.structure_join, 80);
    assert_eq!(summary.color_soft, 50);
    assert_eq!(summary.structure_color_waive, 90);
}