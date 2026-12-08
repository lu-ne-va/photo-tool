# Scan History Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Persist up to three successful scan runs globally, show them on reload for the user to open, and treat opening a saved run or finishing a new scan as selecting the same kind of active data source for the review UI.

**Architecture:** Introduce a first-class `scan` row per finished run. Folders, groups, members, and thumbnails hang off `scan_id` (not `scope`). In-flight progress is keyed by a server `runId` in memory; on successful finish the server persists a `scan` and returns `scanId`. History list and eviction only consider successful (`stopped = 0`) scans. Review API routes and React panes bind only to an active `scanId`.

**Tech Stack:** Rust `core` + SQLite (`rusqlite`), Axum `server`, React/Vitest `web`.

**Spec:** [docs/superpowers/specs/2026-12-06-scan-history-design.md](../specs/2026-12-06-scan-history-design.md)

## Global Constraints

- Keep at most **3** successful finished scans **globally**.
- Evict the oldest successful scan only when a new scan **finishes successfully**.
- Stopped and failed scans never appear in the history list and never consume a history slot.
- Do **not** auto-open a scan on page load; show the list (when any) and let the user open one or start a new scan.
- Opening a saved scan and finishing a new scan are both “select active data source”; review components must not branch on history vs fresh.
- Checkboxes, resolved folders, submitted renames, and completed deletes are part of the saved scan state.
- Hash / embedding caches stay global and are not deleted by scan eviction.
- Same root scanned twice successfully → two history rows.

## Review Focus

- Fourth successful finish deletes the oldest successful scan’s DB rows **and** its thumbnail directory; the other two remain usable.
- A stopped finish can still be reviewed in the **same** browser session, but after reload it does not appear in the list.
- A failed scan leaves history unchanged (still the previous ≤3).
- Migrating an existing scope-based DB yields reopenable history without blanking current groups.
- Landing never auto-selects a scan even when `GET /api/scans` returns rows and `lastRoot` is set.

## File map

| File | Responsibility |
|------|----------------|
| `crates/core/src/store.rs` | `scan` table, migration from `scope`, `write_scan` → new scan, `list_saved_scans`, `delete_scan`, `prune_saved_scans`, progress by `scan_id` |
| `crates/core/src/query.rs` | `folder_tree(store, scan_id)`, folder sync keyed by `scan_id` |
| `crates/core/src/scan.rs` | `ScanOutcome.scan_id`, thumbnails under `scan_id`, call prune after successful write |
| `crates/core/src/lib.rs` | Re-export new types/`list_saved_scans` |
| `crates/core/tests/store_scan_history.rs` | List / prune / migration / stopped exclusion |
| `crates/core/tests/scan.rs` (and siblings as needed) | Outcome exposes `scan_id`; second success does not wipe first |
| `crates/server/src/main.rs` | `runId` for live progress; `GET /api/scans`; folders by `scan_id`; progress includes `scanId` when persisted |
| `crates/server/tests/api.rs` | History list + reopen + eviction behavior |
| `web/src/App.tsx` | Landing list, active `scanId`, back to list, poll `runId` |
| `web/src/components/ScanList.tsx` | Presentational list of saved scans |
| `web/src/App.test.tsx` / `ScanList` tests | No auto-open; open history; source-agnostic panes |

---

### Task 1: Scan table, list, delete, prune, migrate

**Files:**
- Modify: `crates/core/src/store.rs`
- Modify: `crates/core/src/lib.rs` (export `ScanSummary`, `list_saved_scans` if public)
- Test: `crates/core/tests/store_scan_history.rs`

**Interfaces:**
- Produces:
  - `pub struct ScanSummary { pub id: i64, pub root: PathBuf, pub folder_name: String, pub finished_at_ms: i64 }`
  - `pub fn list_saved_scans(store: &Store) -> Result<Vec<ScanSummary>, StoreError>` — successful only (`stopped = 0`), newest `finished_at_ms` first, at most 3
  - `pub fn delete_scan(store: &Store, scan_id: i64) -> Result<(), StoreError>` — deletes folders, groups, members for that scan; removes thumbnail dir `{db_parent}/{scan_id}/`
  - `pub fn prune_saved_scans(store: &Store) -> Result<(), StoreError>` — while successful count &gt; 3, `delete_scan` oldest by `finished_at_ms`
  - On `open_store`: create `scan` table; migrate existing `scope`-owned groups/folders into ≤3 `scan` rows; rekey `duplicate_group.scope_id` / `folder.scope_id` → `scan_id`; delete any `stopped = 1` scans; keep global caches

`scan` columns: `id`, `root TEXT NOT NULL`, `folder_name TEXT NOT NULL`, `finished_at_ms INTEGER NOT NULL`, `stopped INTEGER NOT NULL DEFAULT 0`, plus the progress counters currently on `scope` (`files_seen`, `files_hashed`, `photos_compared`, `photos_matched`, `skipped`).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn list_saved_scans_returns_newest_successful_at_most_three() { /* insert 4 successful + 1 stopped; assert len 3, no stopped, order by finished_at_ms desc */ }

#[test]
fn prune_saved_scans_deletes_oldest_successful_and_thumb_dir() { /* 4 successes with thumb files; prune; oldest id gone; thumb dir gone; others remain */ }

#[test]
fn open_store_migrates_scope_groups_into_scan_history() { /* legacy DB shape with scope_id on groups; reopen; list_saved_scans non-empty; folder_tree works via new scan id */ }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p core --test store_scan_history -- --nocapture`  
Expected: FAIL (missing types/functions or old schema)

- [ ] **Step 3: Implement schema, migration, `list_saved_scans`, `delete_scan`, `prune_saved_scans` in `store.rs`; export from `lib.rs`**

Migration approach: if `duplicate_group` still has `scope_id`, for each scope that has groups create one `scan` (folder_name = last path component of root, `finished_at_ms` = now or row order), `UPDATE` groups/folders to `scan_id`, drop old columns / recreate tables as needed. Then if more than 3 successful, prune.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p core --test store_scan_history -- --nocapture`  
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/store.rs crates/core/src/lib.rs crates/core/tests/store_scan_history.rs
git commit -m "$(cat <<'EOF'
feat: add scan history table with list, prune, and scope migration

EOF
)"
```

---

### Task 2: Persist each finish as a new scan; wire scan pipeline

**Files:**
- Modify: `crates/core/src/store.rs` (`write_scan`, `groups`, `progress`)
- Modify: `crates/core/src/scan.rs` (`ScanOutcome`, `ensure_thumbnail`, `thumbnail_dir`, success → prune)
- Modify: `crates/core/src/query.rs` (`folder_tree` and helpers: `scope_id` → `scan_id`)
- Test: `crates/core/tests/store_scan_history.rs` (add cases) and update `crates/core/tests/scan.rs` / `query.rs` as they break

**Interfaces:**
- Consumes: Task 1 prune/delete/list
- Produces:
  - `Store::write_scan(...) -> Result<(i64 /* scan_id */, Vec<(i64, PathBuf)>), StoreError>` — **inserts a new scan** and its groups/folders ownership; does **not** delete another scan’s groups
  - `Store::progress(&self, scan_id: i64) -> Result<Progress, StoreError>`
  - `Store::groups(&self, scan_id: i64) -> Result<Vec<Group>, StoreError>`
  - `pub fn folder_tree(store: &Store, scan_id: i64) -> Result<Vec<FolderNode>, StoreError>`
  - `pub struct ScanOutcome { pub scan_id: i64, pub stopped: bool, pub lookalike_unavailable: Option<String> }` (replace `scope_id`)
  - `pub fn ensure_thumbnail(database: &Path, scan_id: i64, member_id: i64, source: &Path) -> Result<PathBuf, ScanError>`
  - After `write_scan` when `!stopped`, call `prune_saved_scans`
  - When `stopped`, scan row is stored for same-session review but excluded from `list_saved_scans`; next `open_store` (or explicit GC already in Task 1) removes stopped rows so reload drops them

- [ ] **Step 1: Write/extend failing tests**

```rust
#[test]
fn second_successful_write_keeps_first_scan_groups() { /* write_scan A; write_scan B; groups(A) and groups(B) both non-empty */ }

#[test]
fn stopped_scan_is_not_listed_but_has_scan_id() { /* write_scan stopped=true; list empty or without that id; progress(scan_id) ok */ }
```

Update any test that asserts `ScanOutcome.scope_id` or `folder_tree(..., scope_id)` to `scan_id`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p core --test store_scan_history --test scan --test query -- --nocapture`  
Expected: FAIL on new assertions / renamed fields

- [ ] **Step 3: Implement new `write_scan`, rekey query/thumbnails, rename `ScanOutcome.scan_id`, prune on success**

`folder_name` at insert = last component of canonical root (fallback to full root if empty). `finished_at_ms` = Unix ms at write time.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p core -- --nocapture`  
Expected: PASS (fix any remaining `scope_id` review call sites in core tests)

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/store.rs crates/core/src/scan.rs crates/core/src/query.rs crates/core/tests
git commit -m "$(cat <<'EOF'
feat: persist each finished scan as its own result set

EOF
)"
```

---

### Task 3: HTTP API — run progress, scan list, scan-scoped folders

**Files:**
- Modify: `crates/server/src/main.rs`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `list_saved_scans`, `folder_tree(store, scan_id)`, `ScanOutcome.scan_id`
- Produces HTTP:
  - `GET /api/scans` → `{ scans: [{ id, folderName, finishedAtMs, root }] }` (successful only, ≤3, newest first)
  - `POST /api/scans` `{ root }` → `{ runId }` (in-memory progress key; **not** a history id)
  - `GET /api/runs/:run_id` → progress JSON; when finished and a scan was persisted, include `scanId`; `finished: true`
  - `POST /api/runs/:run_id/stop` (and keep a bulk stop if present)
  - `GET /api/scans/:scan_id/folders` → same folder payload as today’s scope folders
  - Remove or stop using `GET /api/scopes/:scope_id/folders` and `GET /api/scans/:scope_id` once callers are updated
  - Live map: `HashMap<i64, Arc<ScanRun>>` keyed by `runId`; on thread completion set `scan_id: Option<i64>` on the run from `ScanOutcome` (None on hard error before write)

Progress JSON keeps existing camelCase fields; add optional `scanId`.

- [ ] **Step 1: Write the failing API tests**

```rust
#[test]
fn scans_list_empty_then_one_after_successful_finish() { /* GET /api/scans empty; POST scan; poll run until finished; GET /api/scans len 1; folders via scanId */ }

#[test]
fn fourth_successful_scan_evicts_oldest_from_list() { /* three finishes; fourth; list ids are the newest three */ }

#[test]
fn stopped_scan_does_not_appear_in_list() { /* start; stop; finished; GET /api/scans still empty */ }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p server --test api -- --nocapture`  
Expected: FAIL (routes/shape)

- [ ] **Step 3: Implement routes and run/scan split in `main.rs`; update any helpers that read stopped/progress by scope**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p server --test api -- --nocapture`  
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/server/src/main.rs crates/server/tests/api.rs
git commit -m "$(cat <<'EOF'
feat: expose scan history and run-scoped progress APIs

EOF
)"
```

---

### Task 4: Landing list + active scan as data source (web)

**Files:**
- Create: `web/src/components/ScanList.tsx`
- Modify: `web/src/App.tsx`
- Test: `web/src/App.test.tsx`, `web/src/components/ScanList.test.tsx` (create)

**Interfaces:**
- Consumes: `GET /api/scans`, `POST /api/scans` → `runId`, `GET /api/runs/:runId` (progress + `scanId`), `GET /api/scans/:scanId/folders`, existing folder/group/member routes unchanged
- Produces UI behavior:
  - On mount: fetch `/api/scans`; store list; **do not** set active scan
  - `ScanList`: props `{ scans: { id, folderName, finishedAtMs }[]; onSelect(id: number) }` — show folder name + formatted datetime; click calls `onSelect`
  - Selecting a scan OR receiving `scanId` from a finished run → `setActiveScanId`, load folders, show panes (same path)
  - Header control “Scans” (or equivalent) clears active scan / panes and shows landing again (list + choose folder)
  - Replace `scopeId` state with `runId` (while scanning) and `activeScanId` (review); `markResolved` / trash refresh folders via `/api/scans/${activeScanId}/folders`

- [ ] **Step 1: Write the failing tests**

```tsx
test("reload shows saved scans and does not open panes", async () => {
  // GET /api/scans returns one item; no POST /api/scans; panes not shown; list shows folder name
})

test("clicking a saved scan loads folders like a finished run", async () => {
  // click list row → GET /api/scans/9/folders → folder buttons visible
})

test("Scans control returns to landing without auto-reopening", async () => {
  // open scan; click Scans; panes hidden; list still visible
})
```

Update existing App tests that stub `scopeId` / `/api/scans/7` / `/api/scopes/7/folders` to `runId` + `/api/runs/7` + `scanId` + `/api/scans/:id/folders`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cd web && npm test -- --run App.test.tsx ScanList.test.tsx`  
Expected: FAIL

- [ ] **Step 3: Implement `ScanList` and App landing/active-scan flow**

Format `finishedAtMs` with `Intl.DateTimeFormat` (local) or existing `format.ts` if a helper fits.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd web && npm test -- --run`  
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web/src/App.tsx web/src/App.test.tsx web/src/components/ScanList.tsx web/src/components/ScanList.test.tsx
git commit -m "$(cat <<'EOF'
feat: show saved scans on load and open them as the active source

EOF
)"
```

---

## Self-review notes (author)

- Spec coverage: last-3 global, eviction on success, no auto-open, stopped/failed excluded, complete state, data-source switching, migration, thumbnails — all tasked.
- `scope` table may remain for nothing review-related; `last_root` settings unchanged.
- Review components (`GroupList`, `GroupDetail`, …) stay unaware of history; only `App` chooses `activeScanId`.
