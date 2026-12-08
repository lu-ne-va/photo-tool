# Folder File List Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show every direct file in the open folder in the middle column, collapse same-group files into one tile, and delete only files from that folder.

**Architecture:** `GET /api/folders/:id/files` lists the directory and attaches group membership. The browser collapses and sorts that payload. Group tiles keep today's markup. Files with no group are green tiles. The copies column shows "Loading copies" until the opened list is painted.

**Tech Stack:** Rust `core` query plus axum routes, React 19, existing `GroupList` / `GroupDetail` / `App` review screen.

## Global Constraints

- List only direct files in the open folder. Do not list files inside child folders.
- Files from the open folder that share a group appear once, as today's group tile.
- A file with no group is its own tile: thumb, file name, very light green background. It counts as one copy.
- A group tile's sort date is the earliest content date among this folder's files in that group. Undated rows sort after dated rows, then by name A to Z. Ties break by name A to Z.
- Default sort is A to Z. The control offers A to Z, Z to A, newest content date, oldest content date, fewest copies, and most copies.
- A group tile's copy count is the group's total number of copies, including other folders.
- Middle-column Delete removes only files from the open folder. A checked group deletes only this folder's files in that group. Copies in other folders stay.
- The copies column's Delete selected and Mark resolved stay as they are.
- Switching folders clears the middle-column checkboxes.
- Clicking a tile clears the copies column and shows "Loading copies" until the new list is painted. An older response must not replace a newer selection.
- `group` selects a group tile. `path` selects a green tile. `file` remains the viewer item.

---

### Task 1: List direct files for a folder

**Files:**
- Modify: `crates/core/src/query.rs`
- Modify: `crates/core/src/lib.rs`
- Test: `crates/core/tests/query.rs`

**Interfaces:**
- Consumes: `folder_location`, `scan_root`, `content_created`, `parent_rel`, `relative_to_root` in `query.rs`
- Produces: `files_for_folder(store, folder_id) -> Result<Vec<FolderFile>, StoreError>`

- [ ] **Step 1: Write the failing test**

Add this test to `crates/core/tests/query.rs`. The existing `library` helper already builds a scan with two January copies in one group and a backup copy.

```rust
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
```

Import `files_for_folder` next to `groups_for_folder`.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test -p core --test query folder_files_include_a_loose_file -- --exact`

Expected: FAIL because `files_for_folder` is not defined.

- [ ] **Step 3: Implement the query**

Add and export this from `crates/core/src/query.rs`, and re-export `files_for_folder` and `FolderFile` from `crates/core/src/lib.rs`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFile {
    pub name: String,
    pub relative_path: String,
    pub content_created: Option<String>,
    pub member_id: Option<i64>,
    pub group_id: Option<i64>,
    pub group_copy_count: Option<u32>,
}

pub fn files_for_folder(store: &Store, folder_id: i64) -> Result<Vec<FolderFile>, StoreError> {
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
        files.push(FolderFile {
            name,
            relative_path,
            content_created: content_created(&path),
            member_id: joined.map(|(_, member_id, _)| member_id),
            group_id: joined.map(|(group_id, _, _)| group_id),
            group_copy_count: joined.map(|(_, _, count)| count),
        });
    }
    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    Ok(files)
}
```

Match stored member paths the same way `groups_for_folder` stores them. If the test's loose file is missing from the result, print one stored path and compare separators before changing the key.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test -p core --test query folder_files_include_a_loose_file -- --exact`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/query.rs crates/core/src/lib.rs crates/core/tests/query.rs
git commit -m "$(cat <<'EOF'
List every direct file in a folder with its group membership.

EOF
)"
```

---

### Task 2: Serve the folder file list

**Files:**
- Modify: `crates/server/src/main.rs`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `files_for_folder`
- Produces: `GET /api/folders/:folder_id/files` JSON array of `{ name, relativePath, contentCreated, memberId, groupId, groupCopyCount }`

- [ ] **Step 1: Write the failing test**

In `crates/server/tests/api.rs`, follow the existing scan setup used by the folder groups test. After that scan, write one extra JPEG into the folder that has duplicate copies, then:

```rust
let files = get_json(addr, &format!("/api/folders/{folder_id}/files"));
let loose = files
    .as_array()
    .unwrap()
    .iter()
    .find(|file| file["name"] == "only.jpg")
    .unwrap();
assert_eq!(loose["memberId"], json!(null));
assert_eq!(loose["groupId"], json!(null));
assert!(files.as_array().unwrap().iter().any(|file| file["groupId"].is_i64()));
assert!(files
    .as_array()
    .unwrap()
    .iter()
    .all(|file| !file["relativePath"].as_str().unwrap().contains("backup")));
```

Use the folder id helper that test already uses for `GET /api/folders/{id}/groups`.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test -p server --test api folder_files -- --exact`

Expected: FAIL with 404.

- [ ] **Step 3: Add the route**

Register `.route("/api/folders/:folder_id/files", get(folder_files))` next to the groups route. Handle it like `folder_groups`, mapping each `FolderFile` to camelCase JSON. Null options stay JSON null.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test -p server --test api folder_files -- --exact`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/server/src/main.rs crates/server/tests/api.rs
git commit -m "$(cat <<'EOF'
Serve the direct files in a folder.

EOF
)"
```

---

### Task 3: Preview and thumb a file by folder path

**Files:**
- Modify: `crates/server/src/main.rs`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `folder_location`, `scan_root`, `ensure_thumbnail`, `content_type_for`
- Produces: `GET /api/folders/:folder_id/file/thumb?path=` and `GET /api/folders/:folder_id/file/preview?path=`

- [ ] **Step 1: Write the failing test**

Request the loose file from Task 2:

```rust
let thumb = client
    .get(format!(
        "/api/folders/{folder_id}/file/thumb?path={}",
        urlencoding::encode("2019/january/only.jpg")
    ))
    .send()
    .unwrap();
assert_eq!(thumb.status(), 200);
let outside = client
    .get(format!(
        "/api/folders/{folder_id}/file/preview?path={}",
        urlencoding::encode("../secret.jpg")
    ))
    .send()
    .unwrap();
assert_eq!(outside.status(), 404);
```

Use the same HTTP client the API tests already use. Add the `urlencoding` dependency only if the crate is not already available. Otherwise encode the path with `urlencoding` from an existing crate or by using a path without spaces and `percent-encoding` already in the tree. If neither exists, percent-encode `/` as `%2F` in the test string.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test -p server --test api folder_file_media -- --exact`

Expected: FAIL with 404 for the thumb.

- [ ] **Step 3: Resolve the path and serve it**

Add `file_in_folder(database, folder_id, relative_path) -> Result<PathBuf, ApiError>`.

Reject the request with 404 when `relative_path` is empty, starts with `/`, contains `\\`, or any component is `..` or `.`. Join it onto the scan root. The parent of the result, made relative to the root, must equal the folder's `rel_path`. The result must be a regular file.

Thumb calls `ensure_thumbnail` when the file is also a group member. For a loose file, pass a thumbnail cache key of `0` only if `ensure_thumbnail` requires a member id. In that case, read the original when the browser can show it, and return 404 for a loose file the browser cannot show rather than inventing a member row.

Preview streams a video the same way `preview` does, and returns the file bytes otherwise.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test -p server --test api folder_file_media -- --exact`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/server/src/main.rs crates/server/tests/api.rs crates/server/Cargo.toml
git commit -m "$(cat <<'EOF'
Serve a folder file's thumb and preview by its relative path.

EOF
)"
```

---

### Task 4: Trash loose files by path

**Files:**
- Modify: `crates/server/src/main.rs`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `file_in_folder` from Task 3, `move_to_trash`
- Produces: `POST /api/folders/:folder_id/trash` with `{ "paths": ["2019/january/only.jpg"] }` returning `{ "trashed": [paths], "errors": [{ "path", "message" }] }`

- [ ] **Step 1: Write the failing test**

```rust
let denied = post_json(
    addr,
    &format!("/api/folders/{folder_id}/trash"),
    &json!({ "paths": ["../secret.jpg"] }),
);
assert_eq!(denied["errors"][0]["path"], "../secret.jpg");
assert!(!loose_path.exists());
```

First post the loose file's relative path and assert the file is gone and listed in `trashed`. Then post the `..` path and assert the error names that path and no file outside the folder was removed.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test -p server --test api trash_loose_folder_file -- --exact`

Expected: FAIL with 404.

- [ ] **Step 3: Implement the route**

Resolve each path with `file_in_folder`. On success, `move_to_trash` that one absolute path. A rejected path becomes an error and is not deleted. Do not delete group members here. Group-member deletion stays on `POST /api/groups/:group_id/trash`.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test -p server --test api trash_loose_folder_file -- --exact`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/server/src/main.rs crates/server/tests/api.rs
git commit -m "$(cat <<'EOF'
Trash a loose file only when it is inside the open folder.

EOF
)"
```

---

### Task 5: Collapse and sort rows in the browser

**Files:**
- Create: `web/src/folderFiles.ts`
- Create: `web/src/folderFiles.test.ts`

**Interfaces:**
- Consumes: the JSON fields from Task 2
- Produces:

```ts
export type FolderFile = {
  name: string
  relativePath: string
  contentCreated: string | null
  memberId: number | null
  groupId: number | null
  groupCopyCount: number | null
}

export type FileSort =
  | "name-asc"
  | "name-desc"
  | "date-newest"
  | "date-oldest"
  | "copies-asc"
  | "copies-desc"

export type FolderRow =
  | {
      kind: "group"
      id: string
      groupId: number
      name: string
      relativePath: string
      filesFromFolder: number
      copyCount: number
      contentCreated: string | null
      memberIds: number[]
    }
  | {
      kind: "file"
      id: string
      name: string
      relativePath: string
      contentCreated: string | null
    }

export function folderRows(files: FolderFile[], sort: FileSort): FolderRow[]
```

- [ ] **Step 1: Write the failing test**

```ts
import { expect, test } from "vitest"
import { folderRows, type FolderFile } from "./folderFiles"

const files: FolderFile[] = [
  { name: "b.jpg", relativePath: "trip/b.jpg", contentCreated: "2020-02-02T00:00:00Z", memberId: 2, groupId: 9, groupCopyCount: 4 },
  { name: "a.jpg", relativePath: "trip/a.jpg", contentCreated: "2020-01-01T00:00:00Z", memberId: 1, groupId: 9, groupCopyCount: 4 },
  { name: "c.jpg", relativePath: "trip/c.jpg", contentCreated: null, memberId: null, groupId: null, groupCopyCount: null },
  { name: "d.jpg", relativePath: "trip/d.jpg", contentCreated: "2024-05-05T00:00:00Z", memberId: null, groupId: null, groupCopyCount: null },
]

test("one group row uses the earliest date and the first name", () => {
  const rows = folderRows(files, "name-asc")
  expect(rows.map((row) => row.name)).toEqual(["a.jpg", "c.jpg", "d.jpg"])
  const group = rows[0]
  expect(group.kind).toBe("group")
  if (group.kind !== "group") return
  expect(group.filesFromFolder).toBe(2)
  expect(group.copyCount).toBe(4)
  expect(group.contentCreated).toBe("2020-01-01T00:00:00Z")
  expect(group.memberIds).toEqual([1, 2])
})

test("date and copy sorts put undated rows last and count a loose file as one", () => {
  expect(folderRows(files, "date-newest").map((row) => row.name)).toEqual(["d.jpg", "a.jpg", "c.jpg"])
  expect(folderRows(files, "date-oldest").map((row) => row.name)).toEqual(["a.jpg", "d.jpg", "c.jpg"])
  expect(folderRows(files, "copies-asc").map((row) => row.name)).toEqual(["c.jpg", "d.jpg", "a.jpg"])
  expect(folderRows(files, "copies-desc").map((row) => row.name)).toEqual(["a.jpg", "c.jpg", "d.jpg"])
  expect(folderRows(files, "name-desc").map((row) => row.name)).toEqual(["d.jpg", "c.jpg", "a.jpg"])
})
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `npx vitest run src/folderFiles.test.ts`

Expected: FAIL because the module does not exist.

- [ ] **Step 3: Implement collapse and sort**

Group files with the same non-null `groupId`. The row name and `relativePath` are the alphabetically first `name`, then `relativePath`. `contentCreated` is the minimum ISO string among members that have one, or null. `memberIds` follows that same name order. Loose files become `kind: "file"` with `id` `file:${relativePath}`. Group row `id` is `group:${groupId}`.

Sort by the selected key. Date sorts compare parsed times. A missing date sorts after every present date in both date directions. Copy count is `copyCount` for a group and `1` for a file. Equal keys sort by `name` A to Z.

- [ ] **Step 4: Run the test to verify it passes**

Run: `npx vitest run src/folderFiles.test.ts`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web/src/folderFiles.ts web/src/folderFiles.test.ts
git commit -m "$(cat <<'EOF'
Collapse a folder's files into group tiles and loose files.

EOF
)"
```

---

### Task 6: Render the mixed list, sort control, and checkboxes

**Files:**
- Modify: `web/src/components/GroupList.tsx`
- Modify: `web/src/components/Column.tsx`
- Modify: `web/src/components/GroupList.test.tsx`

**Interfaces:**
- Consumes: `FolderRow`, `FileSort` from `web/src/folderFiles.ts`
- Produces: `GroupList` props

```ts
type GroupListProps = {
  rows: FolderRow[]
  selectedId: string | null
  sort: FileSort
  onSort: (sort: FileSort) => void
  checkedIds: ReadonlySet<string>
  onChecked: (id: string, checked: boolean) => void
  onSelect: (row: FolderRow) => void
  onOpenFile: (row: FolderRow) => void
  onDelete: () => void
  deleteDisabled: boolean
  onResolve: () => void
  resolveDisabled?: boolean
}
```

- [ ] **Step 1: Write the failing test**

```tsx
test("a loose file is green and its checkbox does not open it", async () => {
  const onSelect = vi.fn()
  const onChecked = vi.fn()
  const user = userEvent.setup()
  render(
    <GroupList
      rows={[{ kind: "file", id: "file:trip/c.jpg", name: "c.jpg", relativePath: "trip/c.jpg", contentCreated: null }]}
      selectedId={null}
      sort="name-asc"
      onSort={() => {}}
      checkedIds={new Set()}
      onChecked={onChecked}
      onSelect={onSelect}
      onOpenFile={() => {}}
      onDelete={() => {}}
      deleteDisabled
      onResolve={() => {}}
    />,
  )
  expect(screen.getByRole("option", { name: /c\.jpg/ }).className).toMatch(/bg-emerald-50/)
  await user.click(screen.getByRole("checkbox", { name: "Select c.jpg" }))
  expect(onChecked).toHaveBeenCalledWith("file:trip/c.jpg", true)
  expect(onSelect).not.toHaveBeenCalled()
  expect(screen.getByRole("button", { name: "Delete" })).toBeDisabled()
})
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `npx vitest run src/components/GroupList.test.tsx`

Expected: FAIL because the new props are missing.

- [ ] **Step 3: Render both tile kinds**

Keep the virtualized list box. Row height stays 56. A group row keeps the current text: name, then `{filesFromFolder} in this folder · {copyCount} copies`. A file row shows the name only and adds `bg-emerald-50` on the tile.

The thumb button calls `onOpenFile(row)` and stops the list-box selection. The rest of the option calls `onSelect(row)`. The checkbox is `Checkbox` with `aria-label={`Select ${row.name}`}`, `onClick` and `onPointerDown` stopping propagation, and `onCheckedChange` calling `onChecked`.

Put a `<select aria-label="Sort files">` in the column header through a new optional `actions` prop on `Column`. Options, in order, are A to Z (`name-asc`), Z to A (`name-desc`), Newest (`date-newest`), Oldest (`date-oldest`), Fewest copies (`copies-asc`), and Most copies (`copies-desc`).

The footer keeps Mark resolved and adds `<Button>Delete</Button>` disabled when `deleteDisabled` is true.

Thumb URL for a group row is `/api/members/${memberIds[0]}/thumb`. Thumb URL for a file row is `/api/folders/${folderId}/file/thumb?path=${encodeURIComponent(relativePath)}`. Pass `folderId` into `GroupList`.

- [ ] **Step 4: Run the test to verify it passes**

Run: `npx vitest run src/components/GroupList.test.tsx`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web/src/components/GroupList.tsx web/src/components/GroupList.test.tsx web/src/components/Column.tsx
git commit -m "$(cat <<'EOF'
Show loose files beside group tiles and check them for deletion.

EOF
)"
```

---

### Task 7: Load the folder, open a tile, and delete the selection

**Files:**
- Modify: `web/src/App.tsx`
- Modify: `web/src/reviewLocation.ts`
- Modify: `web/src/App.test.tsx`
- Modify: `web/src/components/GroupDetail.tsx` only if the synthetic member needs a path-based thumb URL. Prefer building that URL in `App` and passing a normal `GroupDetailData` whose single member uses the path thumb and preview URLs already understood by `photos.ts`. If `photos.ts` only knows member URLs, add `thumbUrl` and `previewUrl` optional fields on `Member` and use them when present.

**Interfaces:**
- Consumes: `folderRows`, `FolderFile`, `FileSort`, `GroupList` props from Tasks 5 and 6
- Produces: the review screen behavior in the spec

- [ ] **Step 1: Write the failing tests**

In `web/src/App.test.tsx`, extend the folder fixture fetch so `/api/folders/1/files` returns two grouped files and one loose file:

```ts
[
  { name: "a.jpg", relativePath: "january/a.jpg", contentCreated: "2020-01-01T00:00:00Z", memberId: 1, groupId: 3, groupCopyCount: 2 },
  { name: "b.jpg", relativePath: "january/b.jpg", contentCreated: "2020-03-03T00:00:00Z", memberId: 2, groupId: 3, groupCopyCount: 2 },
  { name: "c.jpg", relativePath: "january/c.jpg", contentCreated: null, memberId: null, groupId: null, groupCopyCount: null },
]
```

Assert one option named for `a.jpg` and one green option named `c.jpg`. Click `c.jpg` and assert the location contains `path=january%2Fc.jpg` and the copies header says `1 files` after the loader. Click the checkbox `Select a.jpg`, click Delete, confirm with Move to Trash, and assert the group trash body contains member id `1` and not a member from another folder. Render again with a checked box, click the other folder, and assert `Select a.jpg` is unchecked.

For the loader, delay the `/api/groups/3` response and assert `Loading copies` is present before resolving it. Reject that response and assert the loader is gone and the error is shown.

- [ ] **Step 2: Run the test to verify it fails**

Run: `npx vitest run src/App.test.tsx`

Expected: FAIL because `/api/folders/1/files` is not requested.

- [ ] **Step 3: Wire the screen**

Replace the middle-column groups fetch with `/api/folders/${folderId}/files`. Keep `groups_for_folder` on the server for the folder counts. Store the `FolderFile[]`, a `FileSort` state defaulting to `name-asc`, and a `Set<string>` of checked row ids.

`selectFolder` already replaces the search params with only `folder`. Also clear the checked set there.

`selectGroup` sets `group`, deletes `path` and `file`, sets `copiesLoading` true, and sets `detail` null. `selectLoose(relativePath)` sets `path`, deletes `group` and `file`, sets `copiesLoading` true, and on the next frame builds this `GroupDetailData`:

```ts
{
  groupId: 0,
  previewMemberId: 0,
  members: [{
    id: 0,
    relativePath,
    size: 0,
    percent: 0,
    kind: "name",
    checked: false,
    resolved: false,
    bar: null,
    contentCreated,
    thumbUrl: `/api/folders/${folderId}/file/thumb?path=${encodeURIComponent(relativePath)}`,
    previewUrl: `/api/folders/${folderId}/file/preview?path=${encodeURIComponent(relativePath)}`,
  }],
}
```

Then set `copiesLoading` false. Group loading sets `copiesLoading` false inside `startTransition` after `setDetail`, so the loader stays through the paint. Ignore a response whose group id is no longer the URL group.

The copies header shows `Loading copies` while `copiesLoading` is true. A failed group request clears the loader and shows the error. A response for a group id that is no longer selected is ignored.

Delete collects member ids from checked group rows and paths from checked file rows. Post member ids to the existing group trash endpoint once per group id. Post paths to `POST /api/folders/${folderId}/trash`. Show the same Move to Trash confirmation before either request. Refresh files, folders, and the open detail afterward. Show each error and leave the failed file in the list.

- [ ] **Step 4: Run the test to verify it passes**

Run: `npx vitest run src/App.test.tsx src/components/GroupDetail.test.tsx src/folderFiles.test.ts`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web/src/App.tsx web/src/App.test.tsx web/src/reviewLocation.ts web/src/components/GroupDetail.tsx web/src/photos.ts
git commit -m "$(cat <<'EOF'
Open a folder's files, show a copies loader, and delete only that folder.

EOF
)"
```
