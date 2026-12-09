# Photo duplicate review

## Intent

The library is about 300GB of photos and videos, already arranged in folders. The same photo often exists in more than one folder, sometimes as the same file and sometimes as a cropped, edited, resized, or rotated version. The tool finds those sets, shows every copy, and deletes only the copies that are marked.

The tool runs locally on a Mac and reviews one library at a time. Success is a scan that can be left running, then a single screen where each photo, its folder, its size, and how close it is to the largest file in its group are visible, the unwanted copies can be checked, and those files move to the Trash.

## Goals

- Scan one chosen folder, including everything inside it.
- Find exact copies of any file, photos and videos included, by file content.
- Find photos that look like the same shot even when one is cropped, edited, resized, or rotated, and put those in the same groups as exact copies.
- Show each group on one page: a checkbox, a photo preview, the path, the file size, and a match percent against the largest file in the group.
- Open a large preview of any photo in the group without leaving the page.
- Move every checked file to the Trash from a Delete button on that page.
- Remember scan results and checkmarks, and on a later scan re-read only files that are new or changed.

## Non-goals

- Similar videos. A video joins a group only when the file bytes match.
- Folder overlap and folder merging.
- A packaged application window. The screen opens in the browser.
- Uploading photos anywhere. The program and the files stay on this Mac.
- A settings screen for the match cutoff.
- Permanent deletion that skips the Trash.

## Anti-goals

- A group list so loose that unrelated photos dominate the review.
- Deleting a file the user did not check.
- Following shortcuts into other disks or folders.
- Parallel reads that thrash a spinning external drive.

## Constraints

- The library is large, on the order of 300GB, and may sit on an external drive.
- The machine is a Mac. Deletes go to the macOS Trash.
- Exact matching has to be safe to act on: two files share an exact group only when their contents match.
- Lookalike matching is a judgment. The percent and the picture are how the user decides.
- Shortcuts are skipped and never followed.

## Approaches

Three ways were considered.

1. **A Rust scanner and a page we build, opened in the browser.** The scanner walks the folder and stores results in a local database. Exact copies are found by size, then a hash of the contents. Lookalike photos are scored with a visual fingerprint that includes turns, mirrors, and pieces of the larger photo, so a crop can still score high against the original. The page reads that database. A later scan re-reads only new or changed files. Chosen because the scan has to stay fast on a drive this size, and the screen needs groups, percents, sizes, previews, and checkboxes that existing duplicate apps do not show.

2. **Czkawka does the scan, and we only build the page.** Less to write. Crops and heavy edits are where its matches thin out, and the percent against the largest file would sit on top of groups we do not control.

3. **Python with a neural net for "looks like."** Strong on edits and some crops, and slow when every photo on a 300GB external drive has to be decoded that way.

Approach 1 was chosen. "Local page" means the screen is built for this tool. The browser only displays it. The program serves that page on the same Mac and opens it. Nothing is fetched from the internet, and no existing duplicate app is wrapped.

## Product decisions

- Exact copies and lookalike photos appear in the same groups.
- Every photo in a group is visible, with its own picture and path.
- Lookalike matching covers photos only.
- Matching is loose: crops, edits, and rotations can join a group.
- Each file shows one match percent, measured against the largest file in its group.
- Each file shows its size.
- Each file has a checkbox. A Delete button on the page acts on the checked files.
- Any photo on the page can be opened large from that page.
- The screen is a React page built with shadcn/ui on Base UI (`@base-ui/react`). New components come from that kit. Radix is not used.
- After a scan, the page shows the full folder tree of the input. The user reviews one folder at a time.
- Each folder shows a counter: the number of files directly in that folder that belong to a duplicate group. Files in subfolders count on those subfolders, not on the parent.
- A folder the user has finished is marked Resolved, including when duplicate files remain because those similar shots are meant to be kept.
- A folder that contains only unique files, including every folder inside it, is marked Clear. Clear is automatic. Resolved is a user action.
- On a duplicate row, a path whose folder is Resolved is shown in green with a Resolved tag.

## Input

The only input to a search is one folder path, chosen on the first screen. The path may point at a whole drive.

```
Input: /Volumes/Library

/Volumes/Library/2019/photo.jpg
/Volumes/Library/backup/photo.jpg
/Volumes/Library/clips/movie.mp4
```

Every regular file under that path goes into the same search. `2019/photo.jpg` and `backup/photo.jpg` can form one group because both are inside the folder that was chosen. A file that lives somewhere else, such as `/Volumes/Other/photo.jpg`, is a different search: the user chooses that other folder as the input.

There is no second input. The tool does not take a file list, a pair of folders, or a set of rules at scan time.

## Search scope

The scope is every regular file under the input folder, at every depth. Files in different subfolders are one search. A file outside the input folder is not compared, even when it is an exact copy of a file inside.

A file is inside the scope when it is a regular file and its path is under the chosen folder. A file is outside the scope when any of these is true:

- It sits outside the chosen folder.
- It is a shortcut. Shortcuts are skipped and never followed, so the search cannot leave the folder through a link.
- It is Apple clutter (`.DS_Store` or a `._*` file).

Exact matching runs on every file inside the scope. Lookalike matching runs on photos inside the scope that the macOS image stack can decode. Videos inside the scope join a group only as exact copies.

Choosing a different folder starts a different scope. Stored results are kept per chosen folder. A later scan of the same folder reuses saved hashes for files whose path, size, and modification time are unchanged.

## Calls made here

These are settled so a builder does not have to guess. They can be overridden.

- The screen opens in the browser. The server listens only on `127.0.0.1`.
- The page is React, styled with Tailwind, and uses shadcn/ui components on Base UI. Checkboxes, the Delete button, the confirm step, the large preview, and the progress indicator come from that kit. Initialize with `shadcn init` so Base UI is the component library (`--base base`). Do not add Radix.
- The first view asks for one folder. That folder may be a whole drive. The last folder is remembered.
- While a scan runs, the page shows progress: files seen, files hashed, photos compared, and a control to stop. After a stop, groups found so far can be reviewed.
- Unreadable files are counted, the scan continues, and a short skipped summary is available from the results page.
- Hidden Apple clutter (`.DS_Store` and `._*` files) is ignored. Other regular files are eligible for exact matching.
- Photos are the formats the macOS image stack can decode, including HEIC. A RAW file is exact-matched always, and it joins lookalike matching only when that stack can produce a bitmap for it.
- Exact matching groups by file size, hashes a first block to drop obvious non-matches, then hashes the full contents. The full-content hash is BLAKE3. Two files are exact copies only when that hash matches. Hashes are cached by path, size, and modification time.
- On a spinning disk the scanner reads one file at a time. The builder may parallelize decoding only after bytes are in memory, or when the volume is an SSD.
- Lookalike score uses a perceptual hash of the whole photo, the same hash for quarter-turns and mirrors, and hashes of tiles of the larger photo so a crop can match the original. The displayed percent is the best of those scores against the largest file in the group, as a whole number.
- A photo joins a group when that score against the group's largest file is at least 70%. The cutoff is fixed in this version. There is no slider.
- The percent on an exact copy of the largest file is 100%, and the row is labeled exact. Every other photo is labeled similar and shows its percent against that largest file. Two smaller files that match each other but not the largest stay labeled similar; their pictures show that they match.
- The largest file's own row is 100%. When several files share that largest size and the same contents, each of those rows is 100% and exact.
- Groups contain at least two files. The list is ordered by how much space the checked-or-deletable copies occupy, largest reclaimable size first. Reclaimable size is the total size of every file in the group except the largest one.
- Checkmarks are stored in the local database and survive a closed tab.
- Delete asks once: how many files, and how many bytes, will move to the Trash. On confirm, only checked files are moved. A failure to trash one file leaves that file in place and reports the error. After a successful trash, the file leaves the group. A group with one file left disappears.
- The user may check the largest file. The confirm step is the guard.
- Thumbnails are generated during the scan and cached. The large preview reads the original photo.
- Videos and other non-photos in an exact group show the path, the size, 100%, and a checkbox. They have no picture.
- Results live in a SQLite database under the user's application support folder, keyed by the scanned folder. Thumbnails live beside that database.

## The screen

Before a scan finishes, the page is the folder choice and the progress line.

After the scan, the page has three parts. Choosing a folder fills the middle list. Choosing one entry in that list fills the right side with that one group.

The left part is the complete folder tree of the input. Every folder is listed, including folders with no duplicates. Each row shows the folder name, a counter, and a tag when one applies. The counter is the number of files that sit directly in that folder and belong to at least one duplicate group. The user selects a folder and reviews it, then moves to the next.

Tags:

- **Clear** means this folder and every folder inside it contain only files that are in no duplicate group. The tool sets Clear on its own. The counter is 0.
- **Resolved** means the user marked this folder done. The counter may still be above 0. That is the case for similar shots they intend to keep. Resolved replaces Clear on that folder. Subfolders keep their own tags.

The middle part lists every file that sits directly in the selected folder. Files from that folder that belong to the same duplicate group appear once, as one group row. The row shows one preview, the name of a file from the selected folder, how many files from that folder are in the group, and how many copies the group contains. A file that is in no group appears as its own row, with the same layout on a light green background. Selecting a group row opens that group. Selecting a unique file opens that one file on the right. Mark resolved stays with the selected folder and sits with this list.

The right part is one group, or the single unique file that was selected. It shows a large preview, then every copy: a checkbox, a preview, the path, the file size, and the match percent against the largest file. Rows stay ordered by that percent, highest first. They are not regrouped by folder. A unique file has one row.

A folder that contributes two or more files to the open group gets one color, drawn as a bar on those rows. The same bar means the same folder, wherever the percent sort places the rows. A folder that contributes one file gets no bar. Path text is not colored by folder. When the folder that contains a copy is Resolved, that path is green and carries a Resolved tag, and the bar is unchanged.

```
Folders              Files in january                  photo.jpg

january         3    [photo] photo.jpg                 [ large preview ]
february        0               2 in this folder · 4 copies
backup          6    [photo] img-b.jpg                 | photo  2019/january/photo.jpg
clips           0               1 in this folder · 2 copies        4.2 MB · 100%
                                                       [x] photo  backup/photo.jpg   Resolved
                                                                  4.2 MB · 100%
                                                       | photo  2019/january/photo-2.jpg
                                                                  3.1 MB · 92%
                                                       [ ] photo  2019/edits/photo-crop.jpg
                                                                  380 KB · 81%

                       [ Delete ] [ Mark resolved ]      [ Delete selected ]
```

`backup/photo.jpg` is green because `backup` is Resolved. A unique file in the selected folder is a light green row in the middle list, and checking it lets Delete move that file to the Trash.

Clicking a preview on the right replaces the large preview with that copy and leaves the list in place. The Delete button on the right shows the count of checked files and stays inactive when nothing is checked. It deletes checked copies from the open group, including copies that live in other folders.

The middle list has its own Delete button, next to Mark resolved. It stays inactive until a row there is checked. It deletes only files that sit in the folder selected in the tree. A checked unique file is moved to the Trash. A checked group row moves only that folder's files from the group, and leaves copies in other folders alone. Mark resolved applies to the folder selected in the tree.

## What the builder decides

- Rust crate choices for HTTP, SQLite, BLAKE3, image decode through the macOS image stack, and moving files to the Trash.
- Thumbnail pixel size, spacing, and the exact progress wording, using shadcn/ui Base UI components for the controls.
- The perceptual-hash size and the tile grid, as long as crops, quarter-turns, and mirrors can clear the 70% bar against the larger original in the fixture set below.
- How the similar-photo index avoids comparing every photo with every other photo.

## How we know it works

A fixture library, small enough to run in tests, contains:

- Two byte-identical JPEGs in different folders.
- A video file and an exact copy of it in another folder.
- A smaller recompressed copy of a photo.
- A quarter-turn of a photo.
- A crop of a photo.
- A photo that only shares a subject with another and must stay out of its group.
- A shortcut pointing at a photo, which must be ignored.
- A pair of identical non-image files.

The scan reports the identical pair, the identical videos, the recompressed copy, the turn, and the crop inside the right groups, with percents at or above 70% against the largest file. The unrelated photo is absent. The shortcut is absent. Trashing a checked file in a disposable copy of the fixture moves that file to the Trash and leaves every unchecked file where it is.
