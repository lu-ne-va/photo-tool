# Folder file list

## Intent

The middle column lists every direct file in the open folder, not only duplicate groups. Files from that folder that share a group appear once, as today's group tile. A file that is not in a group appears as its own tile, with the same layout on a very light green background. The user can sort the mixed list, check tiles, and delete only files from the open folder. The copies column shows a loader from the moment a tile is clicked until its list is on screen.

## The list

`GET /api/folders/:id/files` returns each direct file in that folder. Child folders are not included. The server reads the directory on disk and attaches duplicate-group membership from the scan.

Each record has the file name, the relative path, the content date, and, when the file is in a group, the member id, the group id, and that group's total copy count. A file that is not in a group has no member id and no group id.

The browser collapses the payload into rows, then sorts those rows. Changing the sort does not refetch.

A group row uses today's markup: thumb, file name, and "N in this folder · M copies." The name and the thumb are the alphabetically first file from this folder in that group. The copy count is the group's total number of copies, including other folders. The date used for sorting is the earliest content date among this folder's files in the group.

A file with no group is a green row: thumb, file name, and a very light green tile background. It counts as one copy when sorting.

The column header has one sort control with six choices. The default is A to Z by the name on the tile. The others are Z to A, newest content date, oldest content date, fewest copies, and most copies. Rows with no content date sort after every dated row, then by name A to Z. Ties break by name A to Z.

Clicking the thumb opens the viewer. Clicking the rest of a group tile opens that group in the copies column. Clicking the rest of a green tile opens that one file there, in the same copy layout.

## Opening a tile

The open row stays in the URL. A group tile uses the existing `group` parameter and clears `path`. A green tile uses `path` for that file's relative path and clears `group`. `file` remains the item open in the viewer.

A green tile fills the copies column with one synthetic copy: the same layout as a group member, using that file's name, thumb, and content date. Its preview and thumb are served by path, because it has no member id.

Clicking a group tile or a green tile clears the copies column immediately. The header says "Loading copies." A centered status stays up through the request and through painting the rows. A second click keeps the loader up and ignores the older response. A failed request replaces the loader with the error. When nothing is selected, the column still says to pick a folder, then a group. A green file uses the same loader and usually finishes on the next frame.

## Checkboxes and delete

Every middle-column tile has a checkbox. Checking it does not open the tile.

Delete sits at the bottom of the middle column, next to Mark resolved. It is always visible and disabled until at least one checkbox is on. Mark resolved keeps its current behavior. The copies column's Delete selected is unchanged and can still remove checked copies that live in other folders.

The middle-column Delete removes only files from the open folder. A checked green tile deletes that file by its path. A checked group tile deletes only this folder's files inside that group, through the existing member delete, and leaves copies in other folders alone. The app asks for the same Move to Trash confirmation first. After a successful delete, the folder list, the folder counts, and the open copy list refresh. One failure is shown and that file stays in the list.

Switching to another folder clears every checkbox in this column.

## Tests

- The folder payload lists only direct files and includes group id, member id, copy count, and content date when the file is in a group.
- Two files from the open folder in the same group become one group tile. A file with no group becomes a green tile with the file name.
- The default order is A to Z. Z to A reverses it. Date sorts use the earliest content date for a group, and undated rows sort last. Copy sorts use the group total, and a green file counts as one.
- Clicking a group tile loads that group. Clicking a green tile shows one copy. The thumb opens the viewer. The checkbox does not open the tile.
- The copies column shows "Loading copies" from the click until the list is painted, and an older response does not replace a newer selection.
- Delete stays disabled until a checkbox is on. A checked group deletes only this folder's members. A checked green file is trashed by path. A file in another folder is not included.
- Switching folders clears the checkboxes.

## Non-goals

- Listing files inside child folders.
- Changing Mark resolved.
- Changing the copies column's Delete selected.
- Deleting copies that live in other folders from the middle column.
