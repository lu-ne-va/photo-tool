import { useMemo } from "react"
import type { Key } from "react-aria-components"
import { ListBox, ListBoxItem, ListLayout, Virtualizer } from "react-aria-components"
import { BadgeCheck, Play } from "lucide-react"
import { Button } from "@/components/ui/button"
import { isPhotoPath, isVideoPath } from "../photos"

export type GroupRow = {
  id: number
  fileName: string
  filesFromFolder: number
  copyCount: number
  thumbUrl: string
}

type GroupListProps = {
  groups: GroupRow[]
  selectedId: number | null
  onSelect: (id: number) => void
  onResolve: () => void
  resolveDisabled?: boolean
}

export function GroupList({
  groups,
  selectedId,
  onSelect,
  onResolve,
  resolveDisabled = false,
}: GroupListProps) {
  const selectedKeys = useMemo(
    () => (selectedId === null ? new Set<Key>() : new Set<Key>([selectedId])),
    [selectedId],
  )

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {groups.length === 0 ? (
        <p className="flex-1 px-4 py-8 text-sm text-muted-foreground">No duplicate groups.</p>
      ) : (
        <Virtualizer layout={ListLayout} layoutOptions={{ rowSize: 56, padding: 8 }}>
          <ListBox
            aria-label="Groups"
            className="h-full min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto outline-none [scrollbar-color:var(--border)_transparent] [scrollbar-width:thin]"
            items={groups}
            selectionMode="single"
            disallowEmptySelection
            selectedKeys={selectedKeys}
            onSelectionChange={(keys) => {
              if (keys === "all") return
              const key = [...keys][0]
              if (typeof key === "number") onSelect(key)
            }}
            dependencies={[groups]}
          >
            {(group) => (
              <ListBoxItem
                textValue={group.fileName}
                className="cursor-pointer scroll-m-2 px-2 outline-none"
              >
                {({ isSelected, isFocusVisible }) => (
                  <span
                    className={`group/thumb flex h-14 w-full min-w-0 items-center gap-3 rounded-lg px-2 ${isSelected ? "bg-accent" : "hover:bg-muted/80"} ${isFocusVisible ? "outline-2 -outline-offset-2 outline-ring" : ""}`}
                  >
                    {(isPhotoPath(group.fileName) || isVideoPath(group.fileName)) && (
                      <span className="relative size-11 shrink-0 overflow-hidden rounded-md">
                        <img
                          src={group.thumbUrl}
                          alt=""
                          width={44}
                          height={44}
                          decoding="async"
                          className="size-full bg-muted object-cover ring-1 ring-border transition duration-150 group-hover/thumb:scale-105"
                        />
                        <span className="absolute inset-0 bg-black/0 transition duration-150 group-hover/thumb:bg-black/20" />
                        {isVideoPath(group.fileName) && <PlayMark />}
                      </span>
                    )}
                    <span className="flex min-w-0 flex-col">
                      <span className="truncate text-sm font-medium">{group.fileName}</span>
                      <span className="text-xs text-muted-foreground">
                        {group.filesFromFolder} in this folder · {group.copyCount} copies
                      </span>
                    </span>
                  </span>
                )}
              </ListBoxItem>
            )}
          </ListBox>
        </Virtualizer>
      )}
      <div className="flex h-14 shrink-0 items-center justify-end border-t px-3">
        <Button type="button" variant="outline" size="sm" disabled={resolveDisabled} onClick={onResolve}>
          <BadgeCheck />
          Mark resolved
        </Button>
      </div>
    </div>
  )
}

function PlayMark() {
  return (
    <span className="absolute inset-0 flex items-center justify-center">
      <Play className="size-4 fill-white text-white drop-shadow" aria-hidden="true" />
    </span>
  )
}
