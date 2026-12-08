# Lookalike photo matching (embedding)

## Intent

Exact matching finds identical bytes. Name matching finds renamed copies. Lookalike matching finds photos that are the same picture to a person even when the bytes differ: a burst or series of the same scene, a rotation, a crop, a recompress, or a camera shot of a print of the digital original.

Quality matters more than scan time. There will not be a second tuning pass after the library is reviewed, so the join rules and the anti-fixtures below are the product bar.

## Goals

- Join lookalike photos into the same groups as exact and name matches.
- Catch series / burst frames of the same scene, quarter-turns and mirrors, crops of a larger original, mild edits/recompress, and digital ↔ printed-then-rephotographed pairs (color cast and small angle skew allowed).
- Score each similar member against the largest file in the group and show a whole-number percent.
- Keep scanning stoppable; cache embeddings so a later scan of unchanged files does not re-decode.
- Aim to keep different subjects that only share a backdrop or layout out of the same group. The pairs under `assets/lookalike-traps/` are the known hard false-positive shape (worst cases the scorer is likely to over-merge). It is OK if some of them still slip through as residual false positives; they are not a hard release gate that every pair must fail.

## Non-goals

- Similar videos. Videos stay exact-only.
- A user-facing slider for cutoffs in this version.
- Uploading photos or calling a cloud vision API.
- Replacing exact BLAKE3 or name matching.
- Zero false positives on backdrop-similar different subjects.

## Anti-goals

- A library review where half the photos collapse into one another because the bar is too loose.
- A scan that forces every photo through a second full decode just to write UI thumbnails.

## Constraints

- Runs locally on macOS inside the existing Rust scanner + localhost page.
- Photos are formats the current decoder path can open (`image` crate, else `sips`).
- One decode per photo when building an embedding; reuse that decode for a UI thumb when one is needed.
- Exact hashes stay cryptographic (BLAKE3). Lookalike uses a separate embedding vector. You cannot “round” BLAKE3 for similarity.
- Color may be weak or waived when structure is strong enough for print-rephoto pairs.
- First full scan of ~100k photos may take hours; that is accepted. Rescans of unchanged files should be fast via cache.

## Approaches

1. **ONNX CNN embedding in Rust (chosen).** Decode once, run a small vision network, compare vectors (plus orientations and a crop path when scale differs). Soft color signal. Best chance at print-rephoto + series without living on aHash tile false positives.
2. **Local features (ORB/AKAZE) + geometry.** Strong on photo-of-print; more engineering; weaker “same scene series” feel without extra work.
3. **Bring back aHash/tiles with a higher bar.** Fast to restore; fails the trap set and print-rephoto unless thresholds are loosened until traps pass again.

## Join rules (product)

Displayed percent is against the largest file in the group (by size, path tie-break), as today for exact rows.

A candidate joins as `similar` when **structure** clears the bar below. Color is soft.

| Signal | Role | Bar |
|--------|------|-----|
| Structure | Primary. Embedding similarity of the picture layout/content, after trying whole-frame orientations; if the candidate is meaningfully smaller, also try matching it inside the larger frame. | Join when structure ≥ **75%**. |
| Color | Soft. Histogram / mean-color agreement. | Prefer color ≥ **45%**. If structure ≥ **88%**, color may be ignored (print / white-balance drift). If structure is 75–87% and color &lt; 45%, do **not** join. |
| Exact | Unchanged | Same BLAKE3 → `exact` at 100%. |
| Name | Unchanged | Name-only → `name`, no percent. |

**Must join (true positives):** near-identical recompress; quarter-turn / mirror; center or side crop of the same shot; burst/series of the same scene from nearly the same viewpoint; digital original vs a slightly skewed, color-shifted photo of its print.

**Residual false-positive examples** (`assets/lookalike-traps/`): pairs a person would not call the same picture, but a visual matcher may still join — pumpkin↔orange on gray, apple↔ball on white, empty beach↔lake horizons, near-identical empty screenshots, similar studio dog portraits. Prefer they stay apart when structure+color rules allow; known slips are acceptable. Use them as regression *observations* (report scores), not as must-fail CI gates.

## Architecture

```
walk → exact hash (BLAKE3, cached)
     → name groups (existing)
     → for each photo: decode once → ONNX embedding (+ color signature), cache by path/size/mtime
     → assemble: merge exact / name / lookalike clusters
     → store groups; UI thumbs only for members that need a generated JPEG
```

- New module `crates/core/src/similar.rs` (embedding + color + score).
- Scan stage `Comparing` reports embedding progress (`photos_compared` / stage totals).
- Model weights ship with the app (checked-in or downloaded once into Application Support). Inference via ONNX Runtime (`ort`) on CPU. Exact model file is a builder choice as long as fixtures pass.
- Pairwise search uses an index (e.g. bucket / BK-tree / FAISS-style brute on float vectors with a candidate cutoff) so compare time stays secondary to decode.
- Groups still require ≥2 members. Reclaimable bytes unchanged in meaning. Similar rows show the structure percent (color does not get its own UI number in v1).

## UI / API

- No new pages. Similar members keep kind `similar` and a percent.
- Progress can show comparing photos while embeddings run.
- Trap and true-positive fixtures are automated tests, not a settings screen.

## What the builder decides

- Exact ONNX model and embedding size, as long as must-join / must-not-join fixtures pass.
- How orientations and crop-window search are sampled.
- Exact color-signature formula.
- Vector index details.
- Whether model bytes live in-repo or under Application Support on first run.

## How we know it works

Automated tests build or load:

1. True positives: recompress, 90° turn, crop, and (synthetic or fixture) print-like color+skew pair → one group, similar ≥75% (or exact when bytes match).
2. Trap pairs above: tests may record similarity scores for visibility; they do not fail the build if a pair still joins.
3. Cache: second scan of unchanged photos does not re-run ONNX (embedding cache hit).
4. Stop during comparing keeps partial results without deleting originals.
5. Existing exact + name tests still pass.
