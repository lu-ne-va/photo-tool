import { Button } from "@/components/ui/button"
import { ScrollArea } from "@/components/ui/scroll-area"
import { isPhotoPath } from "../photos"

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
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
      {groups.length === 0 ? (
        <p className="px-4 py-8 text-sm text-muted-foreground">No duplicate groups.</p>
      ) : (
        <ScrollArea className="min-h-0 min-w-0 flex-1">
        <ul className="m-0 flex min-w-0 list-none flex-col gap-0.5 p-2">
          {groups.map((group) => (
            <li key={group.id}>
              <button
                type="button"
                aria-pressed={selectedId === group.id}
                className="flex w-full min-w-0 items-center gap-3 rounded-lg px-2 py-1.5 text-left hover:bg-muted/80 aria-pressed:bg-accent"
                onClick={() => onSelect(group.id)}
              >
                {isPhotoPath(group.fileName) && (
                  <img
                    src={group.thumbUrl}
                    alt=""
                    className="size-11 shrink-0 rounded-md bg-muted object-cover ring-1 ring-border"
                  />
                )}
                <span className="flex min-w-0 flex-col">
                  <span className="truncate text-sm font-medium">{group.fileName}</span>
                  <span className="text-xs text-muted-foreground">
                    {group.filesFromFolder} in this folder · {group.copyCount} copies
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>
        </ScrollArea>
      )}
      <div className="shrink-0 border-t p-3">
        <Button type="button" variant="outline" className="w-full" disabled={resolveDisabled} onClick={onResolve}>
          Mark resolved
        </Button>
      </div>
    </div>
  )
}
