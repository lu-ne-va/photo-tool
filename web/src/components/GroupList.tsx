import { useMemo } from "react"
import type { Key } from "react-aria-components"
import { ListBox, ListBoxItem, ListLayout, Virtualizer } from "react-aria-components"
import { BadgeCheck, Play } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { PreviewImage } from "@/components/PreviewImage"
import { isPhotoPath, isVideoPath } from "../photos"
import type { FileSort, FolderRow } from "../folderFiles"
import { ColumnActions } from "./Column"

type GroupListProps = {
  rows: FolderRow[]
  selectedId: string | null
  sort: FileSort
  onSort: (sort: FileSort) => void
  checkedIds: ReadonlySet<string>
  onChecked: (id: string, checked: boolean) => void
  onSelect: (row: FolderRow) => void
  onOpenFile: (row: FolderRow) => void
  onDelete: () => void
  deleteDisabled: boolean
  onResolve: () => void
  resolveDisabled?: boolean
  folderId?: number | null
  loading?: boolean
}

const sortOptions: { value: FileSort; label: string }[] = [
  { value: "name-asc", label: "A to Z" },
  { value: "name-desc", label: "Z to A" },
  { value: "date-newest", label: "Newest" },
  { value: "date-oldest", label: "Oldest" },
  { value: "copies-asc", label: "Fewest copies" },
  { value: "copies-desc", label: "Most copies" },
]

export function GroupList({
  rows,
  selectedId,
  sort,
  onSort,
  checkedIds,
  onChecked,
  onSelect,
  onOpenFile,
  onDelete,
  deleteDisabled,
  onResolve,
  resolveDisabled = false,
  folderId = null,
  loading = false,
}: GroupListProps) {
  const selectedKeys = useMemo(
    () => (selectedId === null ? new Set<Key>() : new Set<Key>([selectedId])),
    [selectedId],
  )

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <ColumnActions>
        <select
          aria-label="Sort files"
          className="h-8 max-w-full shrink-0 rounded-3xl border border-transparent bg-input/50 px-2 text-xs text-foreground outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/30"
          value={sort}
          onChange={(event) => onSort(event.target.value as FileSort)}
        >
          {sortOptions.map((option) => (
            <option key={option.value} value={option.value}>
              {option.label}
            </option>
          ))}
        </select>
      </ColumnActions>
      {loading ? (
        <div className="flex flex-1 items-center justify-center p-6 text-center" role="status">
          <p className="text-sm text-muted-foreground">Loading files</p>
        </div>
      ) : rows.length === 0 ? (
        <p className="flex-1 px-4 py-8 text-sm text-muted-foreground">No duplicate groups.</p>
      ) : (
        <Virtualizer layout={ListLayout} layoutOptions={{ rowSize: 56, padding: 8 }}>
          <ListBox
            aria-label="Groups"
            className="h-full min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto outline-none [scrollbar-color:var(--border)_transparent] [scrollbar-width:thin]"
            items={rows}
            selectionMode="single"
            disallowEmptySelection
            selectedKeys={selectedKeys}
            onSelectionChange={(keys) => {
              if (keys === "all") return
              const key = [...keys][0]
              if (typeof key !== "string") return
              const row = rows.find((item) => item.id === key)
              if (row) onSelect(row)
            }}
            dependencies={[rows, checkedIds]}
          >
            {(row) => (
              <ListBoxItem
                id={row.id}
                textValue={row.name}
                className="cursor-pointer scroll-m-2 px-2 outline-none"
              >
                {({ isSelected, isFocusVisible }) => (
                  <span
                    className={`group/thumb flex h-14 w-full min-w-0 items-center gap-3 rounded-lg px-2 ${
                      isSelected ? "bg-accent" : row.kind === "file" ? "bg-emerald-50 hover:bg-emerald-100" : "hover:bg-muted/80"
                    } ${isFocusVisible ? "outline-2 -outline-offset-2 outline-ring" : ""}`}
                  >
                    <Checkbox
                      checked={checkedIds.has(row.id)}
                      aria-label={`Select ${row.name}`}
                      className="shrink-0"
                      onClick={blockRowPress}
                      onPointerDown={blockRowPress}
                      onPointerDownCapture={blockRowPress}
                      onMouseDown={blockRowPress}
                      onMouseDownCapture={blockRowPress}
                      onCheckedChange={(checked) => onChecked(row.id, checked === true)}
                    />
                    <RowThumb row={row} folderId={folderId} onOpenFile={onOpenFile} />
                    <span className="flex min-w-0 flex-col">
                      <span className="truncate text-sm font-medium">{row.name}</span>
                      {row.kind === "group" && (
                        <span className="text-xs text-muted-foreground">
                          {row.filesFromFolder} in this folder · {row.copyCount} copies
                        </span>
                      )}
                    </span>
                  </span>
                )}
              </ListBoxItem>
            )}
          </ListBox>
        </Virtualizer>
      )}
      <div className="flex h-14 shrink-0 items-center justify-end gap-2 border-t px-3">
        <Button type="button" variant="outline" size="sm" disabled={deleteDisabled} onClick={onDelete}>
          Delete
        </Button>
        <Button type="button" variant="outline" size="sm" disabled={resolveDisabled} onClick={onResolve}>
          <BadgeCheck />
          Mark resolved
        </Button>
      </div>
    </div>
  )
}

function blockRowPress(event: { stopPropagation(): void }) {
  event.stopPropagation()
}

function thumbUrl(row: FolderRow, folderId: number | null): string | null {
  if (row.kind === "group") {
    const memberId = row.memberIds[0]
    if (memberId === undefined) return null
    return `/api/members/${memberId}/thumb`
  }
  if (folderId === null) return null
  return `/api/folders/${folderId}/file/thumb?path=${encodeURIComponent(row.relativePath)}`
}

function RowThumb({
  row,
  folderId,
  onOpenFile,
}: {
  row: FolderRow
  folderId: number | null
  onOpenFile: (row: FolderRow) => void
}) {
  const src = thumbUrl(row, folderId)
  const mediaPath = row.relativePath
  if (!src || (!isPhotoPath(mediaPath) && !isVideoPath(mediaPath))) return null
  return (
    <button
      type="button"
      className="relative size-11 shrink-0 cursor-pointer overflow-hidden rounded-md"
      aria-label={`Open ${row.name}`}
      onPointerDown={blockRowPress}
      onMouseDown={blockRowPress}
      onClick={(event) => {
        blockRowPress(event)
        onOpenFile(row)
      }}
    >
      <PreviewImage
        src={src}
        className="size-full bg-muted object-cover ring-1 ring-border transition duration-150 group-hover/thumb:scale-105"
      />
      <span className="absolute inset-0 bg-black/0 transition duration-150 group-hover/thumb:bg-black/20" />
      {isVideoPath(mediaPath) && <PlayMark />}
    </button>
  )
}

function PlayMark() {
  return (
    <span className="absolute inset-0 flex items-center justify-center">
      <Play className="size-4 fill-white text-white drop-shadow" aria-hidden="true" />
    </span>
  )
}
