# Scan Match Options Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the user toggle name and lookalike matching and edit lookalike thresholds before a scan, skip those stages when off (red “(skipped)” in progress), and show the options used on each saved-scan tile.

**Architecture:** A `MatchOptions` value travels with `POST /api/scans` into `run_scan`. Exact matching always runs; name/lookalike stages are skipped when disabled; lookalike join uses the three thresholds. Options are stored on the `scan` row when the run is persisted and returned from `GET /api/scans` for read-only tiles. Progress carries skip flags so the UI can mark stages without guessing.

**Tech Stack:** Rust `core` + SQLite, Axum `server`, React/Vitest `web`.

**Spec:** [docs/superpowers/specs/2026-12-07-scan-match-options-design.md](../specs/2026-12-07-scan-match-options-design.md)

## Global Constraints

- Exact BLAKE3 matching always runs; no checkbox.
- Defaults: `matchNames` / `matchLookalikes` **true**; structure join **75**, color soft **45**, structure color-waive **88**.
- Landing form resets to those defaults on page load (no preference memory).
- Lookalike % inputs always visible; **disabled** when lookalikes unchecked; still send their values; server ignores thresholds when lookalikes is false.
- Invalid options (any % outside 0–100, or waive &lt; join) → reject create-scan with a clear error (no clamp).
- Skipped stages on progress list: **red** + **`(skipped)`** — names off → `naming`; lookalikes off → `embedding` and `matching`.
- Saved-scan tiles show read-only options; older rows without stored options → Exact · Names · Lookalikes (75 / 45 / 88).

## Review Focus

- Create-scan with lookalikes off never embeds or lookalike-joins (exact/name-only groups only).
- Create-scan with names off never merges by filename stem.
- Thresholds 80/50/90 change join decisions vs defaults for a borderline pair.
- Progress JSON includes skip flags from the first poll so the UI can paint skipped stages before those stages would have run.
- Saved tile for a names-off / lookalikes-on scan does not claim “Names” was on.

## File map

| File | Responsibility |
|------|----------------|
| `crates/core/src/similar.rs` | `LookalikeThresholds`, parameterized join |
| `crates/core/src/group.rs` | Pass thresholds into lookalike merge |
| `crates/core/src/scan.rs` | `MatchOptions`, `run_scan` skips + progress skip flags |
| `crates/core/src/store.rs` | Persist/load options on `scan` / `ScanSummary` |
| `crates/core/src/lib.rs` | Exports |
| `crates/core/tests/similar.rs` / `scan.rs` / `store_scan_history.rs` | Threshold + skip + persist tests |
| `crates/server/src/main.rs` | Request validation, pass options, list JSON |
| `crates/server/tests/api.rs` | API options + list fields |
| `web/src/components/ScanMatchOptions.tsx` | Landing form |
| `web/src/components/ScanProgress.tsx` | Red skipped stages |
| `web/src/components/ScanList.tsx` | Read-only options on tiles |
| `web/src/App.tsx` | Wire form into create-scan / progress |

---

### Task 1: MatchOptions + parameterized lookalike join

**Files:**
- Modify: `crates/core/src/similar.rs`
- Modify: `crates/core/src/group.rs` (`joining_structure` / `with_lookalike_matches_until` take thresholds)
- Modify: `crates/core/src/lib.rs` (exports)
- Modify: `crates/core/src/scan.rs` only if needed to keep compiling (`MatchOptions` may live in `scan.rs` — prefer `scan.rs` for `MatchOptions`, thresholds in `similar.rs`)
- Test: `crates/core/tests/similar.rs` (extend)

**Interfaces:**
- Produces:
  - `pub struct LookalikeThresholds { pub structure_join: u8, pub color_soft: u8, pub structure_color_waive: u8 }` with `Default` → 75 / 45 / 88
  - `pub fn lookalike_joins_with(structure: u8, color: u8, t: &LookalikeThresholds) -> bool`
  - Keep `pub fn lookalike_joins(structure: u8, color: u8) -> bool` as `lookalike_joins_with(..., &LookalikeThresholds::default())` so existing tests stay valid
  - `pub struct MatchOptions { pub match_names: bool, pub match_lookalikes: bool, pub lookalike: LookalikeThresholds }` with `Default` → both flags true + default thresholds
  - `impl MatchOptions { pub fn validate(&self) -> Result<(), String> }` — each threshold 0–100 inclusive; `structure_color_waive >= structure_join`; error strings human-readable
  - `with_lookalike_matches_until` (and any internal join helper) accepts `&LookalikeThresholds` and uses `lookalike_joins_with`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn lookalike_joins_with_custom_thresholds() {
    let strict = LookalikeThresholds { structure_join: 80, color_soft: 50, structure_color_waive: 90 };
    assert!(!lookalike_joins_with(75, 45, &strict)); // would pass defaults
    assert!(lookalike_joins_with(80, 50, &strict));
    assert!(lookalike_joins_with(90, 0, &strict)); // waive
}

#[test]
fn match_options_reject_waive_below_join_and_out_of_range() {
    let mut opts = MatchOptions::default();
    opts.lookalike.structure_color_waive = 70; // < 75 join
    assert!(opts.validate().is_err());
    opts = MatchOptions::default();
    opts.lookalike.structure_join = 101;
    assert!(opts.validate().is_err());
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p core --test similar lookalike_joins_with_custom_thresholds match_options_reject -- --nocapture`  
Expected: FAIL (types/functions missing)

- [ ] **Step 3: Implement thresholds, `lookalike_joins_with`, `MatchOptions::validate`; thread thresholds through lookalike group merge; export from `lib.rs`**

Put `MatchOptions` in `scan.rs` or a small `options` module — if in `scan.rs`, export it from `lib.rs`. Keep default `lookalike_joins` behavior unchanged.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p core --test similar -- --nocapture`  
Expected: PASS (update `group_lookalike` / call sites that need the new `with_lookalike_matches_until` parameter — pass `&LookalikeThresholds::default()`)

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/similar.rs crates/core/src/group.rs crates/core/src/scan.rs crates/core/src/lib.rs crates/core/tests
git commit -m "$(cat <<'EOF'
feat: add MatchOptions and parameterized lookalike thresholds

EOF
)"
```

---

### Task 2: run_scan skips stages; persist options; progress skip flags

**Files:**
- Modify: `crates/core/src/scan.rs` (`Progress`, `run_scan`)
- Modify: `crates/core/src/store.rs` (`write_scan` / insert, `ScanSummary`, `list_saved_scans`)
- Test: `crates/core/tests/scan.rs` and/or `store_scan_history.rs`

**Interfaces:**
- Consumes: Task 1 `MatchOptions`, `LookalikeThresholds`, `lookalike_joins_with`
- Produces:
  - `Progress` gains `pub skip_naming: bool`, `pub skip_lookalikes: bool` (keep `Copy`; set at start of `run_scan` from options)
  - `pub fn run_scan(store: &Store, root: &Path, options: &MatchOptions, stop: &AtomicBool, on_progress: impl Fn(Progress)) -> Result<ScanOutcome, ScanError>`
  - When `!options.match_names`: do not call name matching; leave groups as exact-only going into lookalike (or skip straight to lookalike/embed path); set `skip_naming = true`
  - When `!options.match_lookalikes`: skip embedding + lookalike merge; set `skip_lookalikes = true`; do not require model
  - When lookalikes on: pass `&options.lookalike` into merge
  - `write_scan` / insert stores: `match_names`, `match_lookalikes`, `structure_join`, `color_soft`, `structure_color_waive` on `scan` (ensure_column / CREATE defaults = 1/1/75/45/88 for old rows)
  - `ScanSummary` includes those five fields (bools + three u8)
  - `list_saved_scans` returns them (DB defaults cover pre-feature rows)

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn run_scan_with_names_disabled_skips_name_groups() { /* two differently named identical-byte files → still exact group; progress.skip_naming true */ }

#[test]
fn run_scan_with_lookalikes_disabled_sets_skip_flags_and_skips_embedding() { /* options.match_lookalikes=false; capture progress; assert skip_lookalikes; no lookalike kind members if only similar would have joined */ }

#[test]
fn completed_scan_summary_includes_match_options() { /* write/complete a scan with custom options; list_saved_scans shows them */ }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p core --test scan --test store_scan_history -- --nocapture`  
Expected: FAIL on new assertions / `run_scan` arity

- [ ] **Step 3: Implement `run_scan` options, Progress skip flags, SQLite columns, `ScanSummary` fields; update all `run_scan(` call sites to pass `&MatchOptions::default()`**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p core -- --nocapture`  
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core
git commit -m "$(cat <<'EOF'
feat: honor match options in run_scan and persist them on scans

EOF
)"
```

---

### Task 3: HTTP API — create-scan options + list fields + progress skips

**Files:**
- Modify: `crates/server/src/main.rs`
- Test: `crates/server/tests/api.rs`

**Interfaces:**
- Consumes: `MatchOptions::validate`, `run_scan(..., &options, ...)`, `ScanSummary` option fields, `Progress.skip_*`
- Produces:
  - `ScanRequest` (camelCase): `root`, `matchNames`, `matchLookalikes`, `structureJoin`, `colorSoft`, `structureColorWaive` (bools/numbers; if omitted, use defaults so old clients keep working — or require fields; prefer defaults via `#[serde(default)]`)
  - `POST /api/scans`: validate → 400 `{ message }` on failure; else start run with options
  - `progress_json`: add `skipNaming`, `skipLookalikes` from `Progress`
  - `scan_summary_json`: add `matchNames`, `matchLookalikes`, `structureJoin`, `colorSoft`, `structureColorWaive`

- [ ] **Step 1: Write the failing API tests**

```rust
#[test]
fn create_scan_rejects_waive_below_join() { /* POST with structureJoin 75, structureColorWaive 70 → 400 */ }

#[test]
fn create_scan_with_lookalikes_off_progress_reports_skip_lookalikes() { /* poll until finished; some progress JSON had skipLookalikes true */ }

#[test]
fn scans_list_includes_match_options_from_completed_run() { /* finish with matchNames false; GET /api/scans entry has matchNames false */ }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p server --test api -- --nocapture`  
Expected: FAIL

- [ ] **Step 3: Implement request parsing, validation, thread options into `run_scan_thread`, extend progress/list JSON**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p server --test api -- --nocapture`  
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/server
git commit -m "$(cat <<'EOF'
feat: accept and return scan match options on the API

EOF
)"
```

---

### Task 4: Landing form, skipped progress UI, saved-scan tiles

**Files:**
- Create: `web/src/components/ScanMatchOptions.tsx` (+ test)
- Modify: `web/src/components/ScanProgress.tsx` (+ test)
- Modify: `web/src/components/ScanList.tsx` (+ test)
- Modify: `web/src/App.tsx` (+ `App.test.tsx` stubs)

**Interfaces:**
- Consumes: API shapes from Task 3
- Produces:
  - `ScanMatchOptions` controlled form: checkboxes “Find same names” / “Find lookalikes” (default checked); three number inputs default 75/45/88; lookalike inputs `disabled` when lookalikes unchecked; `onChange` / value props as needed
  - `ScanProgress` accepts `skipNaming` / `skipLookalikes` (or `skippedStages: string[]`); for those stage ids render label in red (`text-red-600` or existing destructive token) + ` (skipped)` — do not show “Done” for skipped
  - `ScanListItem` includes option fields; tile third line e.g. `Exact · Names · Lookalikes (75 / 45 / 88)` omitting Names/Lookalikes when false; always show Exact
  - `App`: hold options state initialized to defaults; render form on landing; `POST /api/scans` body includes options (send threshold values even when lookalikes disabled); pass skip flags from progress snapshot into `ScanProgress`

- [ ] **Step 1: Write the failing tests**

```tsx
// ScanMatchOptions.test.tsx
it("disables threshold inputs when lookalikes is unchecked", ...)

// ScanProgress.test.tsx
it("shows naming embedding matching as red skipped when flags set", ...)

// ScanList.test.tsx
it("shows read-only match options on the tile", ...)

// App.test.tsx: POST body includes matchNames/matchLookalikes/thresholds; progress stub with skipLookalikes paints skipped
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cd web && npm test -- --run ScanMatchOptions.test.tsx ScanProgress.test.tsx ScanList.test.tsx App.test.tsx`  
Expected: FAIL

- [ ] **Step 3: Implement form, progress skipped styling, tile summary, App wiring**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd web && npm test -- --run`  
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web
git commit -m "$(cat <<'EOF'
feat: scan match options form, skipped stages, and tile summary

EOF
)"
```

---

## Self-review notes (author)

- Spec coverage: landing controls, defaults, disabled inputs, skip stages UI, API, persistence, tiles, validation — tasked.
- `lookalike_joins` default wrapper preserves existing similar tests.
- Review Focus items pinned in Tasks 2–4 tests.
