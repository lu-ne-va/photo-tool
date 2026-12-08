# Scan history (last 3 runs)

## Intent

After a page reload, the user can see that previous successful scans are available and choose one to continue reviewing, or start a new scan. The app never auto-opens a past scan. Each saved run keeps a complete review state so reopening it feels like switching to that run’s data source, not like reconstructing a partial session.

## Goals

- Persist every **successful** finished scan as a complete review state in the database.
- Keep at most **3** saved scans **globally** (across all roots).
- When a new scan finishes successfully and that would make a 4th, delete the oldest saved scan and all of its review data.
- On page load, if any saved scans exist, show them (folder name + date/time). Do not open one automatically.
- The user can open a saved scan **or** start a new scan.
- Opening a saved scan uses the same review workflow as a just-finished scan (folders, groups, detail, resolve, rename, check, trash).
- Choosing a saved scan and finishing a new scan are both just ways to select the **active data source**. Review UI components do not care which path produced that source.

## Non-goals

- Auto-restoring the last scan on load.
- Keeping stopped or failed scans in history.
- Unlimited history or per-root history limits.
- Syncing or exporting scan history.
- Preserving ephemeral UI (open rename field, typed-but-unsubmitted text).

## Anti-goals

- Review components that branch on “history vs live scan.”
- Losing committed review work (resolve, rename, trash) when reopening a saved run.
- Evicting a good saved scan because a newer run was started and then stopped or failed.

## Constraints

- Existing stack: Rust core + SQLite + local Axum API + React review UI.
- Today, results are keyed by `scope` (one row per root). A rescan of the same root **replaces** that scope’s groups/folders. There is no scan-run identity.
- Hash and embedding caches stay global and are not part of scan history eviction.
- Thumbnails today live under a directory keyed by `scope_id` and are wiped on rescan of that scope.
- Checkboxes are already stored in SQLite; carrying them with a saved run is the simpler path and is in scope.

## Approaches

1. **First-class scan runs (chosen).** Each successful finish creates a `scan` row. Folders, groups, members, resolve/check state, and thumbnails belong to that `scan_id`. The UI binds to an active scan (or “none” on the landing screen). Opening history or finishing a new scan only changes which scan is active. Evict oldest when a successful finish would exceed 3.

2. **Snapshot-on-finish beside the current overwrite model.** Live path stays one result set per root; history is a separate frozen copy. Rejected: continued review on an old run needs a second write path or hydrate/mutate dance; fights “one data source” for the UI.

3. **List recent scopes only (no per-run versions).** Rejected: rescanning the same folder overwrites history; does not meet “last 3 runs.”

## Product decisions

- History holds **successful finished** scans only. Stopped and failed runs never appear and never consume a slot.
- Eviction runs on **successful finish**, not on scan start.
- Same root scanned twice successfully → **two** history entries (two runs).
- List row shows **folder name** (last component of the root path) and **finished date/time**.
- Landing: show available scans when any exist; always offer starting a new scan; never auto-select a scan.
- Reopened scan restores committed state: groups/members, resolved folders, submitted renames, completed deletes, and checkboxes.
- Incomplete UI is not stored (unsubmitted rename text, etc.).

## Data model

### New: `scan`

One row per successful finished run (and, while a run is in progress, optionally an in-progress row that is **not** listed in history until success — builder may keep in-progress state in memory as today and only insert the durable `scan` row on success; either is fine as long as failed/stopped never remain in the history list).

Suggested columns:

- `id`
- `root` (absolute canonical path scanned)
- `folder_name` (display name derived from `root` at finish time)
- `finished_at` (timestamp used for ordering and display)
- Progress counters needed for any post-finish display (optional if unused)

### Re-key review data from `scope` to `scan`

Review tables that today hang off `scope_id` (`duplicate_group`, `folder`, and anything else that is result-set-specific) hang off `scan_id` instead.

- `scope` may remain as the stable identity of a root for caches / “last root” if useful, but **review results are not owned by scope**.
- Global caches (`file_hash`, `photo_embedding`) stay as they are.

### Thumbnails

Store thumbnails per `scan_id` (directory or equivalent). Deleting a scan deletes its thumbnails. A new successful scan does not wipe another scan’s thumbs.

### Eviction

After a successful finish:

1. Persist the new scan’s full review state.
2. If saved successful scans &gt; 3, delete oldest by `finished_at` (and all dependent rows + thumbs) until 3 remain.

### Migration (builder call)

Existing DB rows under `scope` that already have review data should become at most one historical `scan` per such scope so current libraries are not blanked on upgrade. If that yields more than 3, keep the newest 3 by available ordering and drop the rest. Details left to the builder.

## API / backend shape

Expose scan identity as the data source key for review routes (or an equivalent that the frontend treats as opaque).

Needed capabilities:

- `GET` list of saved scans (id, folder name, finished at, root as needed) — newest first, max 3.
- Start scan (existing); on success the new scan appears in that list and may become the active source the same way opening a history item would.
- Load folders/groups/detail/mutations **for the active scan**, same handlers whether the scan was just finished or picked from history.
- Progress polling for an in-flight run stays separate from the history list.

Exact route spelling is left to the builder; the requirement is one active scan id for review, not parallel code paths.

## UI shape

### Landing (no active scan)

- Way to start a new scan (existing choose-folder / scan controls).
- If saved scans exist, a list of them: folder name + date/time; click selects that scan as the active data source and shows the review UI.

### Active scan

- Same three-pane review workflow as today.
- Components receive data from APIs keyed by the active scan; they do not know if it came from history or a fresh finish.
- How the user returns to the landing list (e.g. a clear “scans” / back control) is left to the builder as long as reload still lands on the choice screen, not auto-opened.

```
[ landing ]
  Start a new scan → (pick folder) → progress → review (active scan = new)
  Library / Photos     2026-12-06 3:15 PM  → review (active scan = that id)
  Backup               2026-12-05 11:02 AM → review (active scan = that id)
```

## What’s left to the builder

- Exact SQLite migration steps and whether in-progress runs use a DB row or memory-only until success.
- Exact HTTP routes and JSON field names.
- Landing layout polish within the existing visual language.
- Control to leave an active scan and return to the landing list.
- Whether `scope` is kept, slimmed, or removed once scans own review data.
- Test coverage for eviction, history list, reopen workflow, and migration.

## Assumptions for the builder to treat as decided

- Approach A (first-class scan runs).
- Global limit 3; eviction on successful finish only.
- No auto-open on reload.
- Stopped/failed excluded from history.
- Checkboxes carried with the scan.
- Same root, two successes → two history rows.
- UI: active scan = data source; review components stay source-agnostic.
