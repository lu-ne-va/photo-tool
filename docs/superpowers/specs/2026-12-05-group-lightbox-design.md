# Group lightbox

## Intent

The group pane lists every copy with a small thumbnail. The thumbnail is too small to decide which file to delete. Clicking it opens that copy large, over the whole window, with the same checkbox the row already has. Arrows move through the copies in the open group so several can be checked before closing. Delete selected stays on the list and deletes those checked files.

This replaces the large-preview area in the 2026-12-04 photo duplicate review design. The group pane remains a list. The large picture is a dialog.

## The window

The dialog covers the whole window, including the folder tree, the groups list, and the copy list. The picture sits in the middle, fitted so the entire picture stays visible. Previous and next arrows sit on the left and right edges. The close button is in the top right. Along the bottom are the checkbox, the path, the size, the match percent, the kind, the date when the file has one, and the position, such as "2 of 4". Size, percent, and date use the same formatting as the row. The dialog checkbox uses the path as its accessible name, the same as the row.

A path whose folder is Resolved is green and carries the Resolved tag, as it does on the row.

## Opening, stepping, closing

Clicking a thumbnail opens that copy. The checkbox on the row only toggles the mark.

The arrows and the left and right keys move through every member of the open group, in the list order. The position is `{n} of {count}` for that list, including copies with no picture. On the first copy, the previous control stays visible and is disabled, and the left arrow key does nothing. On the last copy, the next control stays visible and is disabled, and the right arrow key does nothing.

A click on the picture, the facts, the checkbox, or an arrow leaves the dialog open. Escape, the close button, or a click on the empty dark area closes it. Delete selected stays on the list, so the dialog is closed before deleting.

A copy with no picture, such as a video, is still a stop on that sequence. The facts and the checkbox show, and the picture area is empty.

Checking a box in the dialog updates the same mark on the row immediately. Both read the member's `checked` field and save through the existing toggle.

## Pictures

JPEG, PNG, GIF, WebP, and BMP show the original file from `GET /api/members/:id/preview`.

HEIC, TIFF, RAW, and every other photo the browser cannot draw show the JPEG the scan already saved, from `GET /api/members/:id/thumb`. That JPEG is at most 500 pixels wide. It is larger than the row thumbnail and no sharper than 500 pixels.

The browser-shown extensions are `jpg`, `jpeg`, `png`, `gif`, `webp`, and `bmp`. That is the scanner's rule. The page applies the same rule to the file extension. No new server field is required.

## Generated tag

A photo that uses the saved JPEG carries a tag whose text is `Generated`. The tag sits on the top-left corner of that copy's thumbnail in the open group, and on the top-left corner of the picture in the dialog. A browser-shown original has no tag. A file with no picture has no tag. The groups list in the middle pane is unchanged.

If the JPEG or the original picture cannot be loaded, the tag stays on a generated photo and the picture area says `Preview unavailable`. The facts, the checkbox, the position, and the arrows stay. A copy with no picture never requests one, so it does not show that message.

## How it connects

`MemberLightbox` shows one member. `GroupDetail` owns the open member id and renders the dialog. The member list, the checked marks, and saving a check stay in `App`, through the `onToggle` callback that already exists.

The dialog uses the existing dialog component for focus, Escape, and the overlay. Its panel is a full-window layout. The delete confirmation keeps the small panel.

Previous and next select another member id in the current list. When the open member is no longer in that list, the dialog closes.

Saving a check behaves as it does on the row: the mark updates on screen immediately, and a failed save adds no message in this dialog.

No server route changes.

## Tests

- Clicking a thumbnail opens the full-window view on that copy, with the original preview for a JPEG, the path, the size, the percent, the kind, the date, and `1 of 3`.
- A HEIC copy opens the saved JPEG from the thumb URL, and both the row thumbnail and the dialog show `Generated`. A JPEG copy shows neither tag.
- The row checkbox only toggles. The dialog checkbox toggles the same mark.
- Next, previous, and the arrow keys move through the copies and stop at the ends.
- A copy with no picture shows the facts and no image.
- A resolved path is green and shows Resolved.
- Escape, the close button, and a click on the empty dark area close the dialog. A click on the picture does not.
- A picture that fails to load shows `Preview unavailable` and leaves the checkbox in place. A generated photo still shows `Generated`.
- The copy list and the delete confirmation stay as they are.

## Non-goals

- Deleting from inside the dialog.
- A generated JPEG larger than 500 pixels.
- A filmstrip of the other copies.
- Stepping into the next group.
- A tag on the middle groups list.
