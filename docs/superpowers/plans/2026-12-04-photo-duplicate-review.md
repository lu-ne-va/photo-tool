# Photo duplicate review implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a local Mac tool that scans one folder for exact files and lookalike photos, then lets a person review one folder and one duplicate group at a time and move checked copies to the Trash.

**Architecture:** A Rust library walks the folder, hashes bytes, scores photos, and writes groups into SQLite. An HTTP server on `127.0.0.1` serves that database and the original files. A React page is the only screen. The page never decides grouping, percents, folder tags, or which files share a color bar; those come from the library.

**Tech Stack:** Rust (library + server), BLAKE3, SQLite, React, Vite, Tailwind, shadcn/ui on Base UI (`@base-ui/react`).

**Spec:** [docs/superpowers/specs/2026-12-04-photo-duplicate-review-design.md](../specs/2026-12-04-photo-duplicate-review-design.md)

## Global Constraints

- The only scan input is one folder path. There is no file list, second folder, or match settings at scan time.
- The scope is every regular file under that folder at every depth. A file outside it is not compared.
- Shortcuts are skipped and never followed.
- Ignore file names `.DS_Store` and names starting with `._`.
- Exact copies use BLAKE3 of the full contents. Two files share an exact group only when that hash matches. Group by size, then a first block, then the full hash.
- The first block is 4096 bytes.
- Lookalike matching is photos only. A video joins a group only when the file bytes match.
- A photo joins a group when its score against that group's largest file is at least 70%. The cutoff is fixed. There is no slider.
- The displayed percent is a whole number, the best score against the largest file.
- An exact copy of the largest file is 100% and labeled exact. Every other photo is labeled similar.
- Groups contain at least two files.
- On a spinning disk the scanner reads one file at a time.
- Hashes are cached by path, size, and modification time.
- Results live in SQLite under `~/Library/Application Support/photo-tool/`, keyed by the scanned folder. Thumbnails live beside that database.
- The server listens only on `127.0.0.1`, port `17321`.
- Deletes go to the macOS Trash. Only checked files are moved. One failure leaves that file in place and is reported.
- The page is React, Tailwind, and shadcn/ui initialized with `shadcn init --base base`. Do not add Radix.
- Checkboxes, the Delete button, the confirm step, the large preview, and the progress indicator come from that kit.
- Rows in a group stay ordered by match percent, highest first.
- A folder color bar appears only when that folder contributes two or more files to the open group. Path text is green only when that file's folder is Resolved.

## Review Focus

These are the inputs most likely to cause a wrong delete or a false duplicate. Each one has a test in the task that owns it.

- A shortcut pointing at a file outside the chosen folder is followed, and that outside file is hashed and offered for deletion. Expected: the shortcut and the outside file are absent from the file list and from every group.
- Two files of equal size and different bytes are treated as exact copies. Expected: they are not in an exact group.
- A photo scores under 70 against the group's largest file but matches some other member. Expected: it stays out of that group.
- A trash request names a member that is not checked. Expected: that file stays on disk.
- The scan is stopped after some groups exist. Expected: those groups are readable, and files not yet hashed are still on disk.

## File structure

- `Cargo.toml` — workspace.
- `crates/core/src/walk.rs` — which files are in scope.
- `crates/core/src/hash.rs` — BLAKE3 exact groups.
- `crates/core/src/similar.rs` — photo percent, including turns, mirrors, and tiles.
- `crates/core/src/group.rs` — build groups from exact clusters and photo scores.
- `crates/core/src/store.rs` — SQLite, cache, checks, resolved flags.
- `crates/core/src/scan.rs` — one scan, progress, stop, thumbnails.
- `crates/core/src/query.rs` — folder tree, middle list, group detail, color bars.
- `crates/core/src/trash.rs` — macOS Trash.
- `crates/server/src/main.rs` — HTTP on `127.0.0.1:17321` and the static page.
- `web/` — Vite React page.

---

### Task 1: Scope walk

**Files:**
- Create: `Cargo.toml`
- Create: `crates/core/Cargo.toml`
- Create: `crates/core/src/lib.rs`
- Create: `crates/core/src/walk.rs`
- Test: `crates/core/tests/walk.rs`

**Interfaces:**
- Consumes: nothing
- Produces:
  - `pub struct FileEntry { pub path: PathBuf, pub size: u64, pub modified_ms: i64 }`
  - `pub enum WalkError { NotADirectory(PathBuf), Io { path: PathBuf, message: String } }`
  - `pub fn list_files(root: &Path) -> Result<Vec<FileEntry>, WalkError>`
  - Returned paths are absolute. Entries are sorted by path. `modified_ms` is the file modification time in Unix milliseconds.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn lists_nested_regular_files_and_skips_shortcuts_and_apple_clutter() {
    // root/2019/photo.jpg, root/backup/photo.jpg, root/clips/movie.mp4
    // root/.DS_Store, root/._junk, root/link -> /tmp outside file
    let files = list_files(&root).unwrap();
    let names: Vec<_> = files.iter().map(|f| f.path.file_name().unwrap().to_owned()).collect();
    assert!(names.contains(&OsString::from("photo.jpg")));
    assert!(names.contains(&OsString::from("movie.mp4")));
    assert!(!names.iter().any(|n| n == ".DS_Store" || n.to_string_lossy().starts_with("._")));
    assert!(!files.iter().any(|f| f.path.ends_with("outside.jpg")));
}

#[test]
fn missing_root_is_not_a_directory() {
    let err = list_files(Path::new("/no/such/photo-tool-root")).unwrap_err();
    assert!(matches!(err, WalkError::NotADirectory(_)));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test walk -- --nocapture`
Expected: FAIL compiling, `list_files` is not defined.

- [ ] **Step 3: Implement `list_files` in `crates/core/src/walk.rs`**

Walk with `symlink_metadata` / `DirEntry::file_type`. Do not follow symlinks. Skip non-files, `.DS_Store`, and `._*` names. Read size and modified time from the symlink-free metadata.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test walk -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml crates/core
git commit -m "feat: list regular files inside one folder"
```

---

### Task 2: Exact groups

**Files:**
- Create: `crates/core/src/hash.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/hash.rs`

**Interfaces:**
- Consumes: `FileEntry` from Task 1
- Produces:
  - `pub struct ContentHash(pub String)` — lowercase BLAKE3 hex of the full file
  - `pub struct ExactGroup { pub hash: ContentHash, pub size: u64, pub paths: Vec<PathBuf> }`
  - `pub fn group_exact(files: &[FileEntry]) -> Result<Vec<ExactGroup>, HashError>`
  - `pub enum HashError { Io { path: PathBuf, message: String } }`
  - Groups contain two or more paths, sorted by path. The vec is sorted by `paths[0]`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn identical_bytes_group_and_same_size_different_bytes_do_not() {
    // pair of identical jpeg bytes in different folders
    // pair of identical mp4 bytes
    // pair of identical non-image bytes named note.txt
    // two files of equal length and different bytes
    let groups = group_exact(&files).unwrap();
    assert_eq!(groups.len(), 3);
    assert!(groups.iter().all(|g| g.paths.len() == 2));
    assert!(!groups.iter().any(|g| g.paths.iter().any(|p| p.ends_with("different-a.bin"))));
}

#[test]
fn unique_size_is_not_hashed_into_a_group() {
    let groups = group_exact(&files_with_one_singleton).unwrap();
    assert!(groups.is_empty());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test hash -- --nocapture`
Expected: FAIL, `group_exact` is not defined.

- [ ] **Step 3: Implement `group_exact` in `crates/core/src/hash.rs`**

Bucket by `size`. Hash the first 4096 bytes only for sizes that occur more than once. Hash the full file with BLAKE3 only when that partial hash also matches another file of the same size. Read one file at a time. A unique full hash is not a group.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test hash -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat: group exact copies by BLAKE3"
```

---

### Task 3: SQLite cache

**Files:**
- Create: `crates/core/src/store.rs`
- Modify: `crates/core/Cargo.toml`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/store.rs`

**Interfaces:**
- Consumes: `ContentHash`
- Produces:
  - `pub struct Store`
  - `pub fn app_support_dir() -> PathBuf` — `~/Library/Application Support/photo-tool`
  - `pub fn open_store(path: &Path) -> Result<Store, StoreError>`
  - `Store::cached_hash(&self, path: &Path, size: u64, modified_ms: i64) -> Option<ContentHash>`
  - `Store::save_hash(&self, path: &Path, size: u64, modified_ms: i64, hash: &ContentHash) -> Result<(), StoreError>`
  - `Store::set_last_root(&self, root: &Path) -> Result<(), StoreError>`
  - `Store::last_root(&self) -> Option<PathBuf>`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn hash_cache_hits_only_when_size_and_mtime_match() {
    let store = open_store(&db).unwrap();
    store.save_hash(path, 10, 1000, &hash).unwrap();
    assert_eq!(store.cached_hash(path, 10, 1000), Some(hash.clone()));
    assert_eq!(store.cached_hash(path, 10, 1001), None);
    assert_eq!(store.cached_hash(path, 11, 1000), None);
}

#[test]
fn remembers_the_last_root() {
    store.set_last_root(Path::new("/Volumes/Library")).unwrap();
    assert_eq!(store.last_root().unwrap(), PathBuf::from("/Volumes/Library"));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test store -- --nocapture`
Expected: FAIL, `open_store` is not defined.

- [ ] **Step 3: Implement `Store` in `crates/core/src/store.rs`**

Use `rusqlite`. Create the file's parent directories. Table `file_hash(path TEXT, size INTEGER, modified_ms INTEGER, blake3 TEXT, PRIMARY KEY(path, size, modified_ms))`. Table `settings(key TEXT PRIMARY KEY, value TEXT)` with key `last_root`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test store -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat: cache file hashes in sqlite"
```

---

### Task 4: Photo similarity

**Files:**
- Create: `crates/core/src/similar.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/similar.rs`

**Interfaces:**
- Consumes: nothing from earlier tasks besides `Path`
- Produces:
  - `pub const JOIN_PERCENT: u8 = 70`
  - `pub fn similarity_percent(candidate: &Path, reference: &Path) -> Result<u8, SimilarError>`
  - The number is the best whole-number match of the candidate against the reference, using the whole image, quarter-turns, mirrors, and tiles of the larger file.
  - `Err` when either file cannot be decoded. Callers treat that as "no lookalike score."

- [ ] **Step 1: Write the failing test**

Generate JPEGs with the `image` crate inside the test: one photo, a recompressed copy, a 90-degree turn, a center crop, and a checkerboard that does not resemble the photo.

```rust
#[test]
fn recompress_turn_and_crop_score_at_least_70_and_unrelated_does_not() {
    assert!(similarity_percent(&recompressed, &original).unwrap() >= 70);
    assert!(similarity_percent(&turned, &original).unwrap() >= 70);
    assert!(similarity_percent(&crop, &original).unwrap() >= 70);
    assert!(similarity_percent(&checkerboard, &original).unwrap() < 70);
}

#[test]
fn garbage_bytes_named_jpg_cannot_be_scored() {
    assert!(similarity_percent(&garbage_jpg, &original).is_err());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test similar -- --nocapture`
Expected: FAIL, `similarity_percent` is not defined.

- [ ] **Step 3: Implement `similarity_percent` in `crates/core/src/similar.rs`**

Decode with the `image` crate. If that fails, decode through `sips -s format jpeg` into a temp file and decode that JPEG, so HEIC and RAW use the macOS image stack. Compare an 8×8 average hash of the candidate (and its three quarter-turns and mirror) with the hash of the reference and with hashes of the reference's four quadrants and center half. Percent is `((64 - hamming) * 100) / 64`. Return the maximum.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test similar -- --nocapture`
Expected: PASS. If a generated crop scores under 70, tighten the crop so it is a strict center portion of the same picture, and keep the assertion at 70.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat: score lookalike photos against a reference"
```

---

### Task 5: Assemble groups

**Files:**
- Create: `crates/core/src/group.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/group.rs`

**Interfaces:**
- Consumes: `ExactGroup`, `ContentHash`
- Produces:
  - `pub enum MemberKind { Exact, Similar }`
  - `pub struct Member { pub path: PathBuf, pub size: u64, pub percent: u8, pub kind: MemberKind }`
  - `pub struct Group { pub largest_path: PathBuf, pub members: Vec<Member>, pub reclaimable_bytes: u64 }`
  - `pub struct ScoredPhoto { pub path: PathBuf, pub size: u64, pub hash: ContentHash }`
  - `pub fn assemble_groups(exact: Vec<ExactGroup>, photos: &[ScoredPhoto], score: impl Fn(&Path, &Path) -> Option<u8>) -> Vec<Group>`
  - `score` returns `None` when the photo cannot be decoded.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn exact_copy_is_100_and_lookalike_uses_score_against_largest() {
    // exact group: big.jpg and big-copy.jpg, hash H, sizes 1000
    // small.jpg scores 81 against big.jpg and cannot join via big-copy alone
    let groups = assemble_groups(exact, &[small], |c, r| {
        if c.ends_with("small.jpg") && r.ends_with("big.jpg") { Some(81) } else { Some(40) }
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
    let groups = assemble_groups(exact, &[intruder], |c, r| {
        if r.ends_with("big.jpg") { Some(69) } else { Some(95) }
    });
    assert!(!groups[0].members.iter().any(|m| m.path.ends_with("intruder.jpg")));
}

#[test]
fn smaller_exact_pair_joins_the_larger_group_as_similar() {
    // small-a and small-b share hash S and both score 80 against big.jpg
    let groups = assemble_groups(exact, photos, score_80_against_big);
    assert_eq!(groups.len(), 1);
    for name in ["small-a.jpg", "small-b.jpg"] {
        let m = member(&groups[0], name);
        assert_eq!((m.percent, m.kind), (80, MemberKind::Similar));
    }
}

#[test]
fn groups_sort_by_reclaimable_bytes_descending() {
    // group A reclaimable 10, group B reclaimable 50
    assert!(groups[0].reclaimable_bytes > groups[1].reclaimable_bytes);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test group -- --nocapture`
Expected: FAIL, `assemble_groups` is not defined.

- [ ] **Step 3: Implement `assemble_groups` in `crates/core/src/group.rs`**

Start from exact groups of two or more files. The reference file is the max size, tie broken by the lexicographically first path. A photo joins the group whose reference returns the highest `score` of at least 70. When one file of an exact cluster joins, the rest of that hash joins too. Kind is `Exact` only when the member hash equals the reference hash; otherwise `Similar`. Percent for an exact match of the reference is 100. Otherwise percent is `score` against the reference. Drop groups smaller than two. `reclaimable_bytes` is the sum of member sizes minus the reference size. Sort groups by `reclaimable_bytes` descending. Sort members by percent descending, then path.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test group -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat: assemble exact and lookalike groups"
```

---

### Task 6: Scan run

**Files:**
- Create: `crates/core/src/scan.rs`
- Modify: `crates/core/src/store.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/scan.rs`

**Interfaces:**
- Consumes: `list_files`, `group_exact`, `similarity_percent`, `assemble_groups`, `Store`
- Produces:
  - `pub struct Progress { pub files_seen: u64, pub files_hashed: u64, pub photos_compared: u64, pub skipped: u64 }`
  - `pub struct ScanOutcome { pub scope_id: i64, pub stopped: bool }`
  - `pub fn run_scan(store: &Store, root: &Path, stop: &AtomicBool, on_progress: impl Fn(Progress)) -> Result<ScanOutcome, ScanError>`
  - `Store::scope_id(&self, root: &Path) -> Result<i64, StoreError>` replaces rows for that canonical root on a finished scan and keeps partial groups when `stopped` is true.
  - `Store::groups(&self, scope_id: i64) -> Result<Vec<Group>, StoreError>`
  - `Store::progress(&self, scope_id: i64) -> Result<Progress, StoreError>`
  - Thumbnail files are written next to the database as `{scope_id}/{file_id}.jpg` for decoded photos.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn scan_groups_fixture_and_skips_unreadable_and_shortcut() {
    // identical jpegs, identical mp4s, identical note.txt, recompressed, turn, crop,
    // checkerboard, symlink to an outside file, one chmod 0o000 file
    let outcome = run_scan(&store, &root, &AtomicBool::new(false), |_| {}).unwrap();
    assert!(!outcome.stopped);
    let groups = store.groups(outcome.scope_id).unwrap();
    assert!(has_exact_pair(&groups, "photo.jpg"));
    assert!(has_exact_pair(&groups, "movie.mp4"));
    assert!(has_exact_pair(&groups, "note.txt"));
    assert!(member_percent(&groups, "crop.jpg") >= 70);
    assert!(member_percent(&groups, "turned.jpg") >= 70);
    assert!(member_percent(&groups, "recompressed.jpg") >= 70);
    assert!(!groups.iter().any(|g| g.members.iter().any(|m| m.path.ends_with("checker.jpg"))));
    assert!(!groups.iter().any(|g| g.members.iter().any(|m| m.path.ends_with("outside.jpg"))));
    assert!(store.progress(outcome.scope_id).unwrap().skipped >= 1);
}

#[test]
fn unchanged_file_is_not_hashed_again() {
    run_scan(&store, &root, &AtomicBool::new(false), |_| {}).unwrap();
    let hashed = Arc::new(AtomicU64::new(0));
    run_scan(&store, &root, &AtomicBool::new(false), |p| hashed.store(p.files_hashed, Ordering::SeqCst)).unwrap();
    assert_eq!(hashed.load(Ordering::SeqCst), 0);
}

#[test]
fn stop_keeps_the_pair_already_hashed_and_leaves_every_file_on_disk() {
    // a-one.jpg and a-two.jpg are identical and sort first.
    // later.jpg is a distinct large file.
    let before = list_files(&root).unwrap();
    let stop = AtomicBool::new(false);
    let outcome = run_scan(&store, &root, &stop, |p| {
        if p.files_hashed >= 2 { stop.store(true, Ordering::SeqCst); }
    }).unwrap();
    assert!(outcome.stopped);
    let groups = store.groups(outcome.scope_id).unwrap();
    assert!(has_exact_pair(&groups, "a-one.jpg"));
    for entry in &before { assert!(entry.path.exists()); }
}
```

On stop, assemble and store groups from the files hashed so far. `later.jpg` is not required to be in a group. Every path that existed before the scan still exists.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test scan -- --nocapture`
Expected: FAIL, `run_scan` is not defined.

- [ ] **Step 3: Implement `run_scan` in `crates/core/src/scan.rs`**

List files, then for each file check `stop` before reading it. Use `cached_hash` and count a file in `files_hashed` only when BLAKE3 runs. On open or hash error, increment `skipped` and continue. Score a photo only when both it and a reference decode. Write groups for this canonical root. On stop, assemble groups from the files hashed so far, store them, and return `stopped: true`. A later scan of the same root with `stopped == false` replaces that scope's groups. Call `on_progress` after each file.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test scan -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat: scan one folder into stored groups"
```

---

### Task 7: Folder tree and group queries

**Files:**
- Create: `crates/core/src/query.rs`
- Modify: `crates/core/src/store.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/query.rs`

**Interfaces:**
- Consumes: a `Store` filled by `run_scan`
- Produces:
  - `pub enum FolderTag { Clear, Resolved }`
  - `pub struct FolderNode { pub id: i64, pub parent_id: Option<i64>, pub name: String, pub direct_duplicate_files: u32, pub tag: Option<FolderTag> }`
  - `pub fn folder_tree(store: &Store, scope_id: i64) -> Result<Vec<FolderNode>, StoreError>`
  - `pub struct FolderGroupRef { pub group_id: i64, pub file_name: String, pub files_from_folder: u32, pub copy_count: u32, pub thumb_member_id: i64 }`
  - `pub fn groups_for_folder(store: &Store, folder_id: i64) -> Result<Vec<FolderGroupRef>, StoreError>` sorted by the group's reclaimable bytes descending
  - `pub struct MemberView { pub id: i64, pub relative_path: String, pub size: u64, pub percent: u8, pub kind: MemberKind, pub checked: bool, pub resolved: bool, pub bar: Option<u8> }`
  - `pub struct GroupDetail { pub group_id: i64, pub preview_member_id: i64, pub members: Vec<MemberView> }`
  - `pub fn group_detail(store: &Store, group_id: i64) -> Result<GroupDetail, StoreError>`
  - `Store::set_resolved(&self, folder_id: i64, resolved: bool) -> Result<(), StoreError>`
  - `Store::set_checked(&self, member_id: i64, checked: bool) -> Result<(), StoreError>`

- [ ] **Step 1: Write the failing test**

Build a temp tree `library/2019/january` (two photos in one group), `library/2019/february` (one unique file), `library/backup` (one copy, marked resolved).

```rust
#[test]
fn counters_are_direct_files_and_clear_covers_the_subtree() {
    let nodes = folder_tree(&store, scope_id).unwrap();
    assert_eq!(count(&nodes, "january"), 2);
    assert_eq!(count(&nodes, "2019"), 0);
    assert_eq!(tag(&nodes, "february"), Some(FolderTag::Clear));
    assert_eq!(tag(&nodes, "2019"), None);
}

#[test]
fn resolved_stays_when_duplicates_remain() {
    store.set_resolved(backup_id, true).unwrap();
    assert_eq!(tag(&folder_tree(&store, scope_id).unwrap(), "backup"), Some(FolderTag::Resolved));
    assert!(count(&folder_tree(&store, scope_id).unwrap(), "backup") >= 1);
}

#[test]
fn one_middle_row_when_two_files_from_the_folder_share_a_group() {
    let rows = groups_for_folder(&store, january_id).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].files_from_folder, 2);
    assert!(rows[0].copy_count >= 2);
}

#[test]
fn bars_mark_only_folders_with_two_or_more_files_and_members_sort_by_percent() {
    let detail = group_detail(&store, group_id).unwrap();
    let percents: Vec<_> = detail.members.iter().map(|m| m.percent).collect();
    let mut sorted = percents.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(percents, sorted);
    let january: Vec<_> = detail.members.iter().filter(|m| m.relative_path.starts_with("2019/january/")).collect();
    assert!(january.len() >= 2);
    assert!(january.iter().all(|m| m.bar.is_some()));
    assert!(detail.members.iter().filter(|m| m.relative_path.starts_with("backup/")).all(|m| m.bar.is_none()));
}

#[test]
fn checks_survive_reopen() {
    store.set_checked(member_id, true).unwrap();
    let again = open_store(&db).unwrap();
    assert!(group_detail(&again, group_id).unwrap().members.iter().any(|m| m.id == member_id && m.checked));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test query -- --nocapture`
Expected: FAIL, `folder_tree` is not defined.

- [ ] **Step 3: Implement the queries in `crates/core/src/query.rs`**

`direct_duplicate_files` counts group members whose parent directory is that folder. `Clear` when this folder and every descendant have a zero count and the folder is not resolved. `Resolved` replaces `Clear`. `file_name` is the lexicographically first file name from the selected folder in that group. `bar` is `Some(i)` for a parent folder that has at least two members in the group; `i` is the index of that folder after sorting folder paths. `preview_member_id` is the member from the selected folder named by `file_name` when the caller passes a folder; for `group_detail` it is the largest file's member id. `relative_path` is relative to the scope root.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test query -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat: query folder tree and one duplicate group"
```

---

### Task 8: Trash

**Files:**
- Create: `crates/core/src/trash.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/trash.rs`

**Interfaces:**
- Consumes: nothing
- Produces:
  - `pub struct TrashOutcome { pub path: PathBuf, pub trashed: bool, pub message: Option<String> }`
  - `pub fn move_to_trash(paths: &[PathBuf]) -> Vec<TrashOutcome>`
  - One entry per input path, same order. `trashed == false` leaves the file in place and sets `message`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn moves_only_the_named_file_to_the_trash() {
    let outcomes = move_to_trash(&[checked.clone()]);
    assert_eq!(outcomes.len(), 1);
    assert!(outcomes[0].trashed);
    assert!(!checked.exists());
    assert!(unchecked.exists());
}
```

Use a disposable file in a temp directory. Do not call `move_to_trash` on `unchecked`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test trash -- --nocapture`
Expected: FAIL, `move_to_trash` is not defined.

- [ ] **Step 3: Implement `move_to_trash` in `crates/core/src/trash.rs`**

Use the `trash` crate, which calls the macOS Trash API. Trash each path independently. On error, push `trashed: false` with `error.to_string()` and leave that path alone.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test trash -- --nocapture`
Expected: PASS, and the temp file is in the Trash rather than unlinked in place.

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "feat: move files to the macOS Trash"
```

---

### Task 9: Local HTTP server

**Files:**
- Create: `crates/server/Cargo.toml`
- Create: `crates/server/src/main.rs`
- Modify: `Cargo.toml`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `open_store`, `app_support_dir`, `run_scan`, `folder_tree`, `groups_for_folder`, `group_detail`, `set_resolved`, `set_checked`, `move_to_trash`, `last_root`
- Produces: a process bound to `127.0.0.1:17321`. JSON uses camelCase fields matching the Rust query structs: `directDuplicateFiles`, `filesFromFolder`, `copyCount`, `relativePath`, `thumbMemberId`, `previewMemberId`.
  - `GET /api/settings` → `{ "lastRoot": string | null }`
  - `POST /api/scans` `{ "root": string }` → `{ "scopeId": number }` and runs the scan on a background thread
  - `GET /api/scans/:scopeId` → `Progress` plus `stopped`
  - `POST /api/scans/:scopeId/stop`
  - `GET /api/scopes/:scopeId/folders` → `FolderNode[]`
  - `POST /api/folders/:folderId/resolved` `{ "resolved": bool }`
  - `GET /api/folders/:folderId/groups` → `FolderGroupRef[]`
  - `GET /api/groups/:groupId` → `GroupDetail`
  - `POST /api/members/:memberId/checked` `{ "checked": bool }`
  - `POST /api/groups/:groupId/trash` `{ "memberIds": number[] }` → `{ "trashed": number[], "errors": [{ "memberId": number, "message": string }] }`
  - `GET /api/members/:memberId/thumb` and `GET /api/members/:memberId/preview` return the thumbnail and the original bytes

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn server_binds_loopback_and_trashes_only_checked_members() {
    let addr = start_test_server();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    // scan a temp scope with two exact copies, check only member A
    let body = trash(addr, group_id, &[member_a, member_b]);
    assert_eq!(body["trashed"], json!([member_a]));
    assert!(!path_a.exists());
    assert!(path_b.exists());
}
```

The test server binds `127.0.0.1:0` so it does not collide with port 17321. The binary's default listener is `127.0.0.1:17321`. Assert the test listener IP is `127.0.0.1`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p server --test api -- --nocapture`
Expected: FAIL, the server binary is not defined.

- [ ] **Step 3: Implement the routes in `crates/server/src/main.rs`**

`POST /api/groups/:groupId/trash` loads each member id, trashes it only when `checked` is true, and returns the unchecked id in `errors` with message `not checked`. After a successful trash, delete that member. Delete the group when fewer than two members remain. Preview reads the original path. Thumb reads the cached thumbnail. Do not open a browser when the env var `PHOTO_TOOL_OPEN=0`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p server --test api -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml crates/server
git commit -m "feat: serve scan results on localhost"
```

---

### Task 10: Review page

**Files:**
- Create: `web/` via Vite React TypeScript
- Create: `web/src/components/FolderTree.tsx`
- Create: `web/src/components/GroupList.tsx`
- Create: `web/src/components/GroupDetail.tsx`
- Create: `web/src/components/DeleteDialog.tsx`
- Create: `web/src/components/ScanProgress.tsx`
- Create: `web/src/App.tsx`
- Test: `web/src/components/FolderTree.test.tsx`
- Test: `web/src/components/GroupList.test.tsx`
- Test: `web/src/components/GroupDetail.test.tsx`
- Test: `web/src/components/DeleteDialog.test.tsx`

**Interfaces:**
- Consumes: the JSON from Task 9
- Produces: the three-part screen
  - `FolderTree({ folders, selectedId, onSelect })`
  - `GroupList({ groups, selectedId, onSelect, onResolve })`
  - `GroupDetail({ detail, previewMemberId, onPreview, onToggle, onDelete })`
  - `DeleteDialog({ open, fileCount, byteCount, onConfirm, onCancel })`
  - `ScanProgress({ filesSeen, filesHashed, photosCompared, skipped, onStop })`

- [ ] **Step 1: Write the failing test**

```tsx
test("shows the direct counter and Clear versus Resolved", () => {
  const folders = [
    { id: 1, parentId: null, name: "2019", directDuplicateFiles: 0, tag: null },
    { id: 2, parentId: 1, name: "january", directDuplicateFiles: 2, tag: null },
    { id: 3, parentId: 1, name: "february", directDuplicateFiles: 0, tag: "clear" },
    { id: 4, parentId: null, name: "backup", directDuplicateFiles: 1, tag: "resolved" },
  ]
  render(<FolderTree folders={folders} selectedId={2} onSelect={() => {}} />)
  expect(screen.getByText("january").parentElement).toHaveTextContent("2")
  expect(screen.getByText("february").parentElement).toHaveTextContent("Clear")
  expect(screen.getByText("backup").parentElement).toHaveTextContent("Resolved")
})

test("one row names the group and how many files from the folder are in it", () => {
  render(<GroupList groups={[{ id: 3, fileName: "photo.jpg", filesFromFolder: 2, copyCount: 4, thumbUrl: "/t" }]} selectedId={3} onSelect={() => {}} onResolve={() => {}} />)
  expect(screen.getByText("photo.jpg")).toBeInTheDocument()
  expect(screen.getByText("2 in this folder · 4 copies")).toBeInTheDocument()
})

test("same bar and green resolved path follow the member fields", () => {
  const detail = {
    groupId: 3,
    previewMemberId: 1,
    members: [
      { id: 1, relativePath: "2019/january/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: false, resolved: false, bar: 0 },
      { id: 2, relativePath: "backup/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: false, resolved: true, bar: null },
      { id: 3, relativePath: "2019/january/photo-2.jpg", size: 3100000, percent: 92, kind: "similar", checked: false, resolved: false, bar: 0 },
    ],
  }
  render(<GroupDetail detail={detail} previewMemberId={1} onPreview={() => {}} onToggle={() => {}} onDelete={() => {}} />)
  expect(screen.getByText("2019/january/photo.jpg").closest("[data-bar]")?.getAttribute("data-bar")).toBe("0")
  expect(screen.getByText("2019/january/photo-2.jpg").closest("[data-bar]")?.getAttribute("data-bar")).toBe("0")
  expect(screen.getByText("backup/photo.jpg").closest("[data-bar]")).toBeNull()
  expect(screen.getByText("backup/photo.jpg").className).toMatch(/resolved/)
  expect(screen.getAllByRole("checkbox")).toHaveLength(3)
  expect(screen.getByRole("button", { name: "Delete selected" })).toBeDisabled()
})

test("confirm step states the file count and the byte count", () => {
  render(<DeleteDialog open fileCount={2} byteCount={4600} onConfirm={() => {}} onCancel={() => {}} />)
  expect(screen.getByText("Move 2 files (4600 bytes) to the Trash?")).toBeInTheDocument()
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- --run src/components/FolderTree.test.tsx src/components/GroupList.test.tsx src/components/GroupDetail.test.tsx src/components/DeleteDialog.test.tsx`
Expected: FAIL, the components are not defined.

- [ ] **Step 3: Scaffold `web/` and implement the four components**

`npm create vite@latest web -- --template react-ts`, then `npx shadcn@latest init --base base` and add button, checkbox, dialog, and progress. Do not add Radix. Render folders as a tree from `parentId`. The middle row text is `{filesFromFolder} in this folder · {copyCount} copies`. Group rows render in the order received. `data-bar` is the `bar` number or absent when `bar` is null. A resolved path has class `resolved` and a Resolved badge. The large preview `img` uses the selected member's preview URL. Clicking a row preview calls `onPreview(memberId)`. Delete is enabled only when some member is `checked`. The dialog copy is exactly `Move ${fileCount} files (${byteCount} bytes) to the Trash?`. `App` loads the last root, starts a scan, shows `ScanProgress` with a Stop control, then the three panes. After the scan, the panes stay up and the skipped count stays visible. A video member has no `img`. Mark resolved calls `POST /api/folders/:id/resolved`. The initial large preview is the selected middle row's `thumbMemberId`.

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- --run`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web
git commit -m "feat: review folders and one duplicate group"
```

---

### Task 11: Wire delete and preview

**Files:**
- Modify: `web/src/App.tsx`
- Modify: `crates/server/src/main.rs` only if a preview or trash response field is missing
- Test: `web/src/App.test.tsx`

**Interfaces:**
- Consumes: Task 9 routes and Task 10 components
- Produces: the running page's delete and preview behavior

- [ ] **Step 1: Write the failing test**

```tsx
test("confirming delete posts only the checked member ids", async () => {
  fetchMock.mockResponseOnce(JSON.stringify({ trashed: [2], errors: [] }))
  render(<App />)
  // fixture group is already loaded, member 2 is checked, member 1 is not
  await user.click(screen.getByRole("button", { name: "Delete selected" }))
  await user.click(screen.getByRole("button", { name: "Move to Trash" }))
  const body = JSON.parse(fetchMock.mock.calls.at(-1)[1].body)
  expect(body.memberIds).toEqual([2])
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- --run src/App.test.tsx`
Expected: FAIL, confirm does not post the checked ids.

- [ ] **Step 3: Implement the handlers in `web/src/App.tsx`**

Delete selected opens `DeleteDialog` with the checked count and the sum of their `size`. Confirm posts those member ids only. On `errors`, leave those rows on screen and show each `message`. On success, reload the group; hide it when the response group is gone. Clicking a thumbnail sets the large preview to that member without leaving the page.

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- --run && cargo test --workspace`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web crates/server
git commit -m "feat: trash checked copies from the open group"
```
