# Name-match duplicates

## Intent

Some copies are not the same bytes. A photo may have been rotated, cropped, or saved as a JPEG while the original is still in the folder. The names still show they are the same picture: `photo-1`, `photo-1(copy)`, `photo-1(copy)(copy)`. Those files should appear in one duplicate group.

## Goals

- Group photos across the scanned tree when their names match, including a copy whose bytes differ.
- Keep byte-identical files in that same group, still labeled as exact.
- Show a name match as `name`, with no percent.

## Non-goals

- Comparing pixels, turns, or crops.
- Grouping videos or other non-photos by name. A non-photo joins a group only when its bytes match.
- A leading-only rule such as `Copy of`. The whole name has to sit inside the other name.

## Anti-goals

- A short name pulling in every file that contains those letters. `photo` must not match `photograph`. `img` must not match `img-354`.

## Constraints

- Name matching is case-insensitive. The extension is ignored.
- Spaces do not count toward either length.
- One full name must sit inside the other. The matching name must be strictly longer than the extra characters.
- Matches chain. `photo-1` matches `photo-1(copy)`, and that matches `photo-1(copy)(copy)`, so all three are one group.
- `img-354` matches `img-3540`, because the extra `0` is shorter than the name.
- Exact rows stay `100% · exact`.

## Approaches

- Name only. Related names join even when the pictures differ. Chosen, because a copy may also be cropped or re-saved, and both files should still show up.
- Turn detection. Catches a rotation with any name, and misses a crop or a format change.
- Name, then confirm the turn. Drops a cropped or re-saved file whose pixels are not a quarter-turn of the original.

## Decisions

- The row label for a file that is only a name match is `name`.
- Byte-identical members of the group stay `exact` at 100 percent.
- A name-only file adds nothing to the group's reclaimable bytes. Each set of identical bytes still contributes `size * (copies - 1)`.
