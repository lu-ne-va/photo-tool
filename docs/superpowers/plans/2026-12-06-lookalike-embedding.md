# Lookalike Embedding Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add ONNX embedding–based lookalike photo grouping to the local Mac duplicate tool, with soft color gating, caching, and stoppable scan progress.

**Architecture:** After exact BLAKE3 and name matching, each photo is decoded once, embedded with a small ONNX CNN (plus a color signature), and cached by path/size/mtime. `with_lookalike_matches` merges photos whose structure percent clears the join bars into existing groups (or new ones). UI keeps kind `similar` and shows the structure percent.

**Tech Stack:** Rust `core` crate, `image`, `ort` (ONNX Runtime), SQLite via `rusqlite`, existing server/web (no new pages).

**Spec:** [docs/superpowers/specs/2026-12-06-lookalike-embedding-design.md](../specs/2026-12-06-lookalike-embedding-design.md)

## Global Constraints

- macOS local only; decode via `image`, else `sips -s format jpeg`.
- Structure join ≥ **75%**; color prefer ≥ **45%**; if structure ≥ **88%**, color may be ignored; if structure 75–87% and color &lt; 45%, do not join.
- One decode per photo when embedding; do not decode again solely for UI thumbs when the bitmap is already in hand (or defer thumbs as today for non-browser formats).
- Trap pairs under `assets/lookalike-traps/` are observation-only, not must-fail CI.
- Exact BLAKE3 and name matching stay as they are; lookalike cannot “round” BLAKE3.
- Workspace path for this branch: `/Users/kate_luneva/.t3/worktrees/photo-tool/lookalike-embedding` on branch `lookalike-embedding`.

## Review Focus

- HEIC/RAW that only decode through `sips` still get an embedding and can join lookalikes.
- Stop mid-embedding stores groups from embeddings finished so far and does not delete originals.
- A second scan of unchanged photos hits the embedding cache (no ONNX re-run).
- Name-only and exact members keep their kinds when a lookalike joins the same group.
- Crop path: a clearly smaller center crop of the same JPEG still joins at ≥75% structure.

## File map

| File | Responsibility |
|------|----------------|
| `crates/core/src/similar.rs` | Decode helper, color signature, ONNX embed, `structure_percent` / `color_percent` / `lookalike_score`, join decision |
| `crates/core/src/group.rs` | `with_lookalike_matches` merging lookalikes into `Group`s |
| `crates/core/src/store.rs` | `embedding` cache table |
| `crates/core/src/scan.rs` | Run embed pass, progress `photos_compared`, wire lookalike after name match |
| `crates/core/src/lib.rs` | Module exports |
| `crates/core/Cargo.toml` | `ort` (+ any small deps) |
| `assets/models/` | Checked-in ONNX weights (builder picks MobileNetV2-class embed ONNX ≤ ~15MB) |
| `crates/core/tests/similar.rs` | Score + join-rule + true-positive fixtures |
| `crates/core/tests/group_lookalike.rs` | Group merge behavior |
| `crates/core/tests/scan_lookalike.rs` | Cache + stop + scan integration |
| `assets/lookalike-traps/` | Already present; observation tests only |

---

### Task 1: Join decision and color signature

**Files:**
- Create: `crates/core/src/similar.rs`
- Modify: `crates/core/src/lib.rs` (add `mod similar` and re-exports)
- Modify: `crates/core/Cargo.toml` only if needed later; not in this task
- Test: `crates/core/tests/similar.rs`

**Interfaces:**
- Produces:
  - `pub const STRUCTURE_JOIN: u8 = 75`
  - `pub const COLOR_SOFT: u8 = 45`
  - `pub const STRUCTURE_COLOR_WAIVE: u8 = 88`
  - `pub fn lookalike_joins(structure: u8, color: u8) -> bool`
  - `pub struct ColorSignature` (opaque; `PartialEq` not required)
  - `pub fn color_signature(img: &image::DynamicImage) -> ColorSignature`
  - `pub fn color_percent(left: &ColorSignature, right: &ColorSignature) -> u8` — whole-number agreement 0–100 from a coarse RGB histogram / mean-color distance (builder picks formula; tests pin behavior below)

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn join_bars_match_spec() {
    assert!(lookalike_joins(75, 45));
    assert!(lookalike_joins(88, 0)); // color waived
    assert!(!lookalike_joins(75, 44));
    assert!(!lookalike_joins(74, 100));
    assert!(lookalike_joins(87, 45));
    assert!(!lookalike_joins(87, 44));
}

#[test]
fn similar_colored_images_score_high_and_opposite_colors_score_low() {
    // build two 64x64 solid red DynamicImages vs red vs blue via image crate
    let red = /* solid red */;
    let red2 = /* solid red */;
    let blue = /* solid blue */;
    let a = color_signature(&red);
    let b = color_signature(&red2);
    let c = color_signature(&blue);
    assert!(color_percent(&a, &b) >= 90);
    assert!(color_percent(&a, &c) < 45);
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p core --test similar -- --nocapture`
Expected: FAIL (`lookalike_joins` / `color_signature` missing)

- [ ] **Step 3: Implement join bars and color signature in `crates/core/src/similar.rs`; export from `lib.rs`**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p core --test similar -- --nocapture`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/similar.rs crates/core/src/lib.rs crates/core/tests/similar.rs
git commit -m "feat: define lookalike join bars and color signature"
```

---

### Task 2: ONNX embedding and structure percent

**Files:**
- Create: `assets/models/` — one MobileNetV2-style ONNX that maps a `1x3x224x224` float tensor to an L2-normalizable embedding vector (document the download/export command in the commit message; check the `.onnx` into the repo or fetch into `assets/models` during test setup if git-lfs is unavailable — prefer checked-in file under 15MB)
- Modify: `crates/core/Cargo.toml` — add `ort` with appropriate features for macOS CPU
- Modify: `crates/core/src/similar.rs`
- Test: `crates/core/tests/similar.rs`

**Interfaces:**
- Consumes: `color_signature`, `color_percent`, `lookalike_joins`
- Produces:
  - `pub struct Embedding(pub Vec<f32>)` — L2-normalized
  - `pub fn decode_photo(path: &Path) -> Result<DynamicImage, SimilarError>` — `image::open`, else `sips` JPEG temp (same pattern as today’s scan thumb decode)
  - `pub fn embed_image(img: &DynamicImage) -> Result<Embedding, SimilarError>` — preprocess to 224×224 RGB float NCHW, run ONNX, L2-normalize
  - `pub fn structure_percent(left: &Embedding, right: &Embedding) -> u8` — ` (cosine.clamp(0.0, 1.0) * 100.0) as u8 `
  - `pub fn photo_features(path: &Path) -> Result<PhotoFeatures, SimilarError>` where `PhotoFeatures { embedding: Embedding, color: ColorSignature, width: u32, height: u32 }`
  - `pub fn lookalike_score(candidate: &PhotoFeatures, reference: &PhotoFeatures) -> u8` — best structure over: identity, 90/180/270, horizontal flip of the *candidate* embedding against the reference; if `candidate` pixel count is &lt; 70% of `reference`, also embed reference center-half and four quadrant crops and take the best structure against the candidate. Returned value is that best **structure** percent (UI percent). Joining still uses `lookalike_joins(structure, color_percent(...))` separately.
  - `pub fn similar_error_on_garbage` path covered by test

- [ ] **Step 1: Write the failing tests** (extend `similar.rs` test)

```rust
#[test]
fn recompress_turn_and_crop_clear_structure_join() {
    // Generate a detailed JPEG (not solid color): e.g. gradient + shapes via image crate.
    // Write original, recompressed (lower quality), rotate90, and center crop (half box).
    let original_feat = photo_features(&original).unwrap();
    assert!(structure_percent(&photo_features(&recompressed).unwrap().embedding, &original_feat.embedding) >= STRUCTURE_JOIN);
    assert!(lookalike_score(&photo_features(&turned).unwrap(), &original_feat) >= STRUCTURE_JOIN);
    assert!(lookalike_score(&photo_features(&crop).unwrap(), &original_feat) >= STRUCTURE_JOIN);
}

#[test]
fn print_like_color_shift_still_joins_when_structure_high() {
    // Same drawing, shifted channels / brightness on a copy → structure high, color maybe low;
    // lookalike_joins(structure, color) must be true via waive or soft color.
    let a = photo_features(&base).unwrap();
    let b = photo_features(&shifted).unwrap();
    let structure = lookalike_score(&b, &a);
    let color = color_percent(&a.color, &b.color);
    assert!(lookalike_joins(structure, color));
}

#[test]
fn garbage_bytes_named_jpg_cannot_be_embedded() {
    assert!(photo_features(&garbage).is_err());
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p core --test similar -- --nocapture`
Expected: FAIL (missing embed / model)

- [ ] **Step 3: Add `ort`, vendor the ONNX file, implement decode + embed + `lookalike_score`**

Session init: load model once (lazy `OnceLock`). Model path: prefer `CARGO_MANIFEST_DIR/../../assets/models/<name>.onnx` in tests/dev; in the running app resolve next to the executable or under Application Support (builder picks one and documents it in a one-line comment at the loader).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p core --test similar -- --nocapture`
Expected: PASS. If crop fails, enlarge the crop to ≥50% of each dimension of the original and keep the ≥75 assertion.

- [ ] **Step 5: Commit**

```bash
git add assets/models crates/core
git commit -m "feat: embed photos with ONNX for lookalike structure scores"
```

---

### Task 3: Merge lookalikes into groups

**Files:**
- Modify: `crates/core/src/group.rs`
- Modify: `crates/core/src/lib.rs` (export new items)
- Test: `crates/core/tests/group_lookalike.rs`

**Interfaces:**
- Consumes: `Group`, `Member`, `MemberKind`, `lookalike_joins`, scores via callback
- Produces:
  - `pub struct LookalikePhoto { pub path: PathBuf, pub size: u64 }`
  - `pub fn with_lookalike_matches(groups: Vec<Group>, photos: &[LookalikePhoto], score: impl Fn(&Path, &Path) -> Option<(u8 /*structure*/, u8 /*color*/)>) -> Vec<Group>`
  - Behavior:
    1. Start from `groups` (already exact + name).
    2. For each photo not yet satisfying a join, find the best existing group whose **largest** member (`group.largest_path`) returns `Some((s,c))` with `lookalike_joins(s,c)`; if several, pick highest `s`, then larger reference file size, then path.
    3. If none, allow a photo to pair with another unscored photo that clears the bars (larger file is reference); create a new group.
    4. On join: add `Member { kind: Similar, percent: structure, ... }`. Do not downgrade existing Exact/Name members.
    5. Recompute `largest_path` and `reclaimable_bytes` as today (`set_largest`; reclaimable = sum(sizes) − largest size for members that are Exact copies of largest stay contributing as before — keep existing reclaimable rules for exact; for similar-only additions, add the similar member’s full size to reclaimable when it is not the largest).
    6. Drop groups with &lt; 2 members. Sort groups as existing helpers do.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn lookalike_joins_unique_photos_into_one_group_with_similar_percent() {
    let photos = vec![
        LookalikePhoto { path: PathBuf::from("big.jpg"), size: 1000 },
        LookalikePhoto { path: PathBuf::from("crop.jpg"), size: 400 },
    ];
    let score = |c: &Path, r: &Path| {
        if c.ends_with("crop.jpg") && r.ends_with("big.jpg") { Some((81, 50)) }
        else if c.ends_with("big.jpg") && r.ends_with("crop.jpg") { Some((81, 50)) }
        else { None }
    };
    let groups = with_lookalike_matches(vec![], &photos, score);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].largest_path, PathBuf::from("big.jpg"));
    let similar = groups[0].members.iter().find(|m| m.path.ends_with("crop.jpg")).unwrap();
    assert_eq!(similar.kind, MemberKind::Similar);
    assert_eq!(similar.percent, 81);
}

#[test]
fn soft_color_blocks_borderline_structure() {
    let photos = vec![
        LookalikePhoto { path: PathBuf::from("a.jpg"), size: 100 },
        LookalikePhoto { path: PathBuf::from("b.jpg"), size: 90 },
    ];
    let score = |_c: &Path, _r: &Path| Some((80, 40)); // 75–87 and color < 45
    let groups = with_lookalike_matches(vec![], &photos, score);
    assert!(groups.is_empty());
}

#[test]
fn lookalike_attaches_to_existing_exact_group_without_dropping_exact() {
    // one exact pair + third photo scoring ≥75 vs largest → three members, two Exact one Similar
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test group_lookalike -- --nocapture`
Expected: FAIL

- [ ] **Step 3: Implement `with_lookalike_matches` in `group.rs`**

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p core --test group_lookalike -- --nocapture`
Expected: PASS  
Also: `cargo test -p core --test group -- --nocapture` Expected: PASS (name/exact unchanged)

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/group.rs crates/core/src/lib.rs crates/core/tests/group_lookalike.rs
git commit -m "feat: merge lookalike photos into duplicate groups"
```

---

### Task 4: Embedding cache in SQLite

**Files:**
- Modify: `crates/core/src/store.rs`
- Test: `crates/core/tests/store_embedding.rs` (or extend an existing store test file if one exists)

**Interfaces:**
- Produces:
  - Table `photo_embedding (path TEXT, size INTEGER, modified_ms INTEGER, embedding BLOB, color BLOB, width INTEGER, height INTEGER, PRIMARY KEY (path, size, modified_ms))`
  - `pub fn cached_embedding(&self, path: &Path, size: u64, modified_ms: i64) -> Option<PhotoFeatures>`
  - `pub fn save_embedding(&self, path: &Path, size: u64, modified_ms: i64, features: &PhotoFeatures)`
  - BLOB format: little-endian `f32` bytes for the vector; color blob = whatever `ColorSignature` serialization the implementer defines (length-prefixed histogram bins is fine)

- [ ] **Step 1: Write the failing test** — save and load round-trips a synthetic `PhotoFeatures`; missing row returns `None`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test store_embedding -- --nocapture`
Expected: FAIL

- [ ] **Step 3: Create table in `Store::open` / migrate path and implement cache methods**

- [ ] **Step 4: Run test to verify it passes**

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/store.rs crates/core/tests/store_embedding.rs
git commit -m "feat: cache photo embeddings in sqlite"
```

---

### Task 5: Wire lookalike into `run_scan`

**Files:**
- Modify: `crates/core/src/scan.rs`
- Modify: `crates/core/src/lib.rs` if progress exports change
- Test: `crates/core/tests/scan_lookalike.rs`
- Modify: `crates/server` only if progress JSON must expose new fields — **only if** `Progress` gains fields; keep wire format camelCase. Prefer reusing `photosCompared` as the embedding counter (already in store/API). Do not add UI stages unless already present on this branch.

**Interfaces:**
- Consumes: `photo_features` / cache, `with_name_matches`, `with_lookalike_matches`, `lookalike_score`, `color_percent`, `lookalike_joins`
- Scan order after exact hashes:
  1. Build `NameCandidate` list and `groups = with_name_matches(groups_from_exact(exact), &photos)`.
  2. For each photo path (stoppable): `cached_embedding` or `photo_features` + `save_embedding`; increment `photos_compared`; `on_progress`.
  3. `groups = with_lookalike_matches(groups, &lookalike_photos, |c,r| { ... lookalike_score + color_percent ... })` using only photos that have features (if stopped early, only those embedded).
  4. `write_scan` as today; thumbnails as today when not stopped.

- [ ] **Step 1: Write the failing integration test**

```rust
#[test]
fn scan_groups_recompress_as_similar_and_second_scan_uses_embedding_cache() {
    // temp dir with original.jpg + recompress.jpg (same scene, different bytes)
    // run_scan twice; first creates a group with Similar; second photos_compared may still count loop iterations but ONNX must not be required — assert cached_embedding hits by checking save_embedding row count does not grow (store query) OR spy via features built == 0 on second pass (prefer: count files in photo_embedding stable and files_hashed behavior unchanged)
}

#[test]
fn stop_during_compare_keeps_partial_groups() {
    // stop after first embedding; run_scan returns stopped: true; no panic; DB has scope
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test scan_lookalike -- --nocapture`
Expected: FAIL

- [ ] **Step 3: Wire the embed + lookalike pass into `run_scan`**

- [ ] **Step 4: Run tests**

Run: `cargo test -p core --test scan_lookalike -- --nocapture` → PASS  
Run: `cargo test -p core -- --nocapture` → PASS  
Run: `cargo test -p server -- --nocapture` → PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core crates/server
git commit -m "feat: run lookalike embedding during scan"
```

---

### Task 6: Trap observation + true-positive fixture check

**Files:**
- Modify: `crates/core/tests/similar.rs` or Create: `crates/core/tests/lookalike_fixtures.rs`
- Uses: `assets/lookalike-traps/*.jpg`

**Interfaces:** none new

- [ ] **Step 1: Write tests**

```rust
#[test]
fn trap_pairs_record_scores_but_do_not_fail_if_they_join() {
    // For each known pair, compute lookalike_score + color_percent + lookalike_joins.
    // eprintln! the numbers. Never assert!(!joins(...)).
}

#[test]
fn assets_traps_are_readable() {
    // every trap-*.jpg under CARGO_MANIFEST_DIR/../../assets/lookalike-traps decodes
}
```

- [ ] **Step 2: Run tests** — PASS (observation test always passes if files decode)

- [ ] **Step 3: Commit**

```bash
git add crates/core/tests
git commit -m "test: observe lookalike scores on trap fixtures"
```

---

## Self-review notes

- Spec true positives → Tasks 2 and 5–6.  
- Soft color / waive → Tasks 1 and 3.  
- Cache / stop / one-shot quality → Tasks 4–5.  
- Traps as residual → Task 6 observation only.  
- Exact + name preserved → Task 3 + regression in Task 5.  
- No UI slider / no cloud → not in plan.  
- Model file exact name left to builder under `assets/models/`, pinned by Task 2 tests.
