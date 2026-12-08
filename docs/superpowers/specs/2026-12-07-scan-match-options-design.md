# Scan match options (exact always; name & lookalike optional)

## Intent

Before choosing a folder, the user can control which matching stages run and how strict lookalike joining is. Exact content matching always runs. Name matching and lookalike matching are optional. Lookalike thresholds are editable when lookalikes are enabled. Each completed scan stores the options it used; saved-scan tiles show those options read-only.

## Goals

- On the landing screen (before Choose folder / Scan), show:
  - Checkbox **Find same names** (default **checked**)
  - Checkbox **Find lookalikes** (default **checked**)
  - Three number inputs for lookalike thresholds (defaults = today’s constants), **visible always**, **disabled** when Find lookalikes is unchecked:
    - Structure join — default **75**
    - Color soft bar — default **45**
    - Structure color-waive — default **88**
- Exact BLAKE3 matching is **always** included; no checkbox.
- Form values reset to those built-in defaults on page load (do not remember last session as new defaults).
- When a stage is skipped because its checkbox is off, the scan progress list shows that stage in **red** with **`(skipped)`**.
  - Names off → **Comparing names** skipped
  - Lookalikes off → **Embedding photos** and **Matching lookalikes** skipped
- `POST /api/scans` accepts the options for that run; the scanner honors them.
- Completed scans persist the options used; `GET /api/scans` (and tiles) expose them read-only on each saved-scan list tile (with folder name and time).

## Non-goals

- Persisting landing-form choices across reloads as user preferences.
- Editing options on a saved scan or re-running with different options from history.
- Exposing model path (`PHOTO_TOOL_MODEL`) or other env/tooling knobs in this UI.
- Turning off exact matching.

## Anti-goals

- UI that claims name/lookalike are off while the server still runs them.
- Saved tiles that omit what that run used, so two scans of the same folder look identical when options differed.
- Changing default threshold numbers away from 75 / 45 / 88.

## Constraints

- Existing stack: Rust core + SQLite + Axum + React progress list / saved-scan list.
- Lookalike join rule today: join if structure ≥ waive (88), else if structure ≥ join (75) **and** color ≥ soft (45).
- Scan progress stages today: listing → reading → hashing → naming → embedding → matching → saving → thumbnails.
- Completed scans already have a `scan` row and tile UI (`ScanList`).

## Approaches

1. **Options on the scan (chosen).** Landing form → create-scan body → server run uses options → skipped stages reported in progress → options stored on the scan at successful finish → tiles show read-only snapshot. Matches “per-run truth” and existing scan history.

2. **Global prefs copied at start.** Rejected: product keeps built-in defaults on each load, not remembered prefs.

3. **UI-only toggles.** Rejected: would not skip work or change joins.

## Product decisions

- Defaults = current behavior: both checkboxes on; 75 / 45 / 88.
- Lookalike % inputs visible but disabled when lookalikes unchecked.
- Exact always on.
- Skipped stages: red label + `(skipped)` on the progress list (naming; embedding + matching when lookalike off).
- Saved-scan **tiles** show read-only options (not only after opening a scan).
- Input validation (builder call unless product says otherwise): percentages are integers 0–100; waive should be ≥ join for the rule to make sense — if invalid, reject create-scan with a clear error or clamp; prefer reject with message.

## Data / API shape (outline)

**Create scan** (in addition to `root`):

- `matchNames`: bool  
- `matchLookalikes`: bool  
- `structureJoin`: u8 (0–100)  
- `colorSoft`: u8 (0–100)  
- `structureColorWaive`: u8 (0–100)  

**Progress:** existing stage fields, plus enough for the UI to know which stages are skipped for this run (e.g. a `skippedStages` string list, or booleans `namesSkipped` / `lookalikesSkipped`). Builder picks the wire shape; UI must render red `(skipped)`.

**Saved scan summary:** include the same option fields (read-only) on list payloads so tiles can render without a second fetch.

**DB:** store options on the `scan` row (or equivalent) when the run is persisted; incomplete/stopped handling follows existing complete-scan rules.

## UI shape

```
[ Find same names ✓ ]
[ Find lookalikes ✓ ]
  Structure join        [ 75 ]
  Color soft bar        [ 45 ]
  Structure color-waive [ 88 ]

[ Choose folder ]  path…  [ Scan ]

Saved scans
  --Unstructured
  Dec 7, 2026, 7:04 AM
  Exact · Names · Lookalikes (75 / 45 / 88)
```

When lookalikes unchecked, % inputs remain visible and disabled. Progress list marks skipped stages in red with `(skipped)`.

## What’s left to the builder

- Exact JSON field names and progress skipped-stage encoding.
- Whether disabled lookalike inputs still send defaults or last-edited values (recommend: send the values in the inputs even when disabled, so re-enabling doesn’t surprise; server ignores thresholds when lookalikes is false).
- Tile copy layout (one line vs chips) within existing visual language.
- Migration for older saved scans with no stored options: treat as “Exact · Names · Lookalikes (75 / 45 / 88)” (then-current defaults) or “Unknown”; prefer defaults-as-assumed for pre-feature rows.
- Tests: create-scan options, skipped stages in progress UI, tile read-only display, join thresholds honored when lookalikes on.

## Assumptions treated as decided

- Approach A (options on the scan).
- Defaults 75 / 45 / 88; checkboxes default on.
- No cross-reload preference memory.
- % inputs visible + disabled when lookalikes off.
- Skipped stages red + `(skipped)`.
- Read-only options on saved-scan tiles.
