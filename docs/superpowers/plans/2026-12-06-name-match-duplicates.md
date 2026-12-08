# Name-match duplicates Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Group photos whose names contain one another, including rotated, cropped, or re-saved copies, and label those rows `name` with no percent.

**Architecture:** Exact byte groups stay as they are. After they are built, photo file names are compared without extension, case, or spaces. A shorter name matches when it sits entirely inside a longer one and is strictly longer than the leftover characters. Matching photos are unioned, including through a chain, and merged into the exact group that already holds one of them. A photo that is only in the group by name is `MemberKind::Name` with percent 0. The row hides that percent.

**Tech Stack:** Rust (`crates/core`, `crates/server`), React (`web/src/components/GroupDetail.tsx`, `web/src/components/MemberLightbox.tsx`).

**Spec:** `docs/superpowers/specs/2026-12-06-name-match-duplicates-design.md`

## Global Constraints

- Case-insensitive. Extension ignored. Spaces do not count toward either length.
- One full name must sit inside the other. The matching name must be strictly longer than the extra characters.
- Matches chain: `photo-1`, `photo-1(copy)`, and `photo-1(copy)(copy)` are one group.
- `img-354` matches `img-3540`. `photo` does not match `photograph`. `img` does not match `img-354`.
- Name matching applies to photos only. A non-photo joins a group only when its bytes match.
- Exact members stay `exact` at percent 100. Name-only members are kind `name` and the row shows no percent.
- A name-only file adds nothing to `reclaimable_bytes`. Each identical-byte set still contributes `size * (copies - 1)`.

## Review Focus

- A name in the middle of another name, `xxphoto-1yy.jpg` and `photo-1.jpg`, is a match when the length rule passes. Task 1.
- Accented letters are not folded: `Café.jpg` does not match `Cafe.jpg`. Task 1.
- `photo-1.jpg` does not by itself satisfy the length rule against `photo-1(copy)(copy).jpg`, but the chain still makes one group. Task 2.
- `clip.mov` and `notes.txt` named like a photo do not join that photo's name group. Task 2.
- Adding a name-only file does not increase `reclaimable_bytes`. Task 2.

---

### Task 1: Name comparison

**Files:**
- Modify: `crates/core/src/group.rs`
- Test: `crates/core/tests/group.rs`

**Interfaces:**
- Consumes: nothing
- Produces: `pub fn file_names_match(left: &str, right: &str) -> bool`. `left` and `right` are file names or paths. The function uses the final path component, drops one trailing extension, lowercases, and removes spaces before comparing.

- [ ] **Step 1: Write the failing test**

Add tests in `crates/core/tests/group.rs` that call `file_names_match` and expect:

- `photo-1.JPG` matches `PHOTO-1(copy).jpeg`
- `photo-1.jpg` matches `photo-1(copy)(copy).jpg` is false (the direct pair fails the length rule; chaining is Task 2)
- `img-354.jpg` matches `img-354 (copy).png`
- `img-354.jpg` matches `xximg-354yy.jpg`
- `img-354.jpg` matches `img-3540.jpg`
- `photo.jpg` does not match `photograph.jpg`
- `img.jpg` does not match `img-354.jpg`
- `Café.jpg` does not match `Cafe.jpg`

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test group file_names_match -- --nocapture`

Expected: FAIL because `file_names_match` is not defined.

- [ ] **Step 3: Implement `file_names_match(left: &str, right: &str) -> bool` in `crates/core/src/group.rs`**

Export it from `crates/core/src/lib.rs`. Compare the normalized stems. Equal stems match. Otherwise the shorter stem must occur inside the longer one, and `shorter.len() > longer.len() - shorter.len()`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test group file_names_match -- --nocapture`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/group.rs crates/core/src/lib.rs crates/core/tests/group.rs
git commit -m "Add the photo file-name match rule."
```

### Task 2: Merge name matches into duplicate groups

**Files:**
- Modify: `crates/core/src/group.rs`
- Modify: `crates/core/src/scan.rs` (the `groups_from_exact` call)
- Modify: `crates/core/src/store.rs` (`kind_text`, `member_kind`)
- Modify: `crates/core/src/query.rs` (`member_kind`)
- Modify: `crates/server/src/main.rs` (the `kind` JSON match)
- Test: `crates/core/tests/group.rs`
- Test: `crates/core/tests/scan.rs`

**Interfaces:**
- Consumes: `file_names_match`, `groups_from_exact`, `is_photo` in `scan.rs`
- Produces: `MemberKind::Name`, and `pub fn with_name_matches(groups: Vec<Group>, photos: &[NameCandidate]) -> Vec<Group>`

```rust
pub struct NameCandidate {
    pub path: PathBuf,
    pub size: u64,
}
```

`photos` contains only files `is_photo` accepts. A path already present as an exact member keeps `MemberKind::Exact` and percent 100. A path added only by name is `MemberKind::Name` with percent 0. `largest_path` is the lexicographically first path among members that share the greatest size. `reclaimable_bytes` is the sum, over each distinct content, of `size * (copies - 1)`. Name-only files add 0. A cluster of one file is not a group.

- [ ] **Step 1: Write the failing test**

In `crates/core/tests/group.rs`, cover `with_name_matches`:

- `photo-1.jpg`, `photo-1(copy).jpg`, and `photo-1(copy)(copy).jpg` form one group of three name members. The direct length rule fails between the first and the third.
- An exact pair `img-354.jpg` and `backup/img-354.jpg` (same hash, 1000 bytes) plus `img-354(copy).jpg` (different bytes, 400 bytes) is one group. The exact pair stays `Exact` at 100. The copy is `Name` at 0. `reclaimable_bytes` stays 1000. `largest_path` stays `backup/img-354.jpg`, the first path among the 1000-byte members.
- `clip.mov` is not in `photos`, so a photo named `clip.jpg` does not gain `clip.mov` as a member. Assert that by passing only the photo.

In `crates/core/tests/scan.rs`, one scan of three JPEGs with those `photo-1` names, plus `photo-1.txt` and `photo-1.mov` with different bytes, returns one group whose members are the three JPEGs and not the text or the movie. `group_detail` for that group reports the JPEG members as `MemberKind::Name`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p core --test group with_name_matches -- --nocapture`

Expected: FAIL because `with_name_matches` is not defined.

- [ ] **Step 3: Implement the merge**

Add `MemberKind::Name`. Teach `kind_text` and both `member_kind` functions the string `name`, and the server JSON match the same string. `with_name_matches` unions photos by `file_names_match` and unions a photo into the exact group that already contains its path. `scan.rs` passes every readable photo, with its size, into `with_name_matches` after `groups_from_exact`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p core --test group --test scan -- --nocapture`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/core/src/group.rs crates/core/src/lib.rs crates/core/src/scan.rs crates/core/src/store.rs crates/core/src/query.rs crates/server/src/main.rs crates/core/tests/group.rs crates/core/tests/scan.rs
git commit -m "Group renamed and re-saved photos with their originals."
```

### Task 3: Show `name` without a percent

**Files:**
- Modify: `web/src/components/GroupDetail.tsx` (the size line)
- Modify: `web/src/components/MemberLightbox.tsx` (the same size line)
- Test: `web/src/components/GroupDetail.test.tsx`
- Test: `web/src/components/MemberLightbox.test.tsx`

**Interfaces:**
- Consumes: member JSON `kind` equal to `name` and `percent` equal to 0
- Produces: the visible line `1.2 MB · name` for that member, with no `0%`

- [ ] **Step 1: Write the failing test**

In both component tests, render a member `{ size: 1200000, percent: 0, kind: "name", ... }`. Expect the text `1.2 MB · name`. Expect no text `0%`.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test --prefix web -- --run src/components/GroupDetail.test.tsx src/components/MemberLightbox.test.tsx`

Expected: FAIL because the line still includes `0% · name`.

- [ ] **Step 3: Hide the percent when `kind` is `name`**

Use the same line in both components: size, then `name`, with no percent. Every other kind keeps `size · percent% · kind`.

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test --prefix web -- --run src/components/GroupDetail.test.tsx src/components/MemberLightbox.test.tsx`

Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add web/src/components/GroupDetail.tsx web/src/components/MemberLightbox.tsx web/src/components/GroupDetail.test.tsx web/src/components/MemberLightbox.test.tsx
git commit -m "Label name-only duplicates without a percent."
```
