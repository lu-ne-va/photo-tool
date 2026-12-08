import { Button } from "@/components/ui/button"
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
}

export function GroupList({ groups, selectedId, onSelect, onResolve }: GroupListProps) {
  return (
    <div className="flex h-full flex-col gap-3">
      <ul className="m-0 flex list-none flex-col gap-2 p-0">
        {groups.map((group) => (
          <li key={group.id}>
            <button
              type="button"
              aria-pressed={selectedId === group.id}
              className="flex w-full items-center gap-3 rounded-md px-2 py-2 text-left aria-pressed:bg-muted"
              onClick={() => onSelect(group.id)}
            >
              {isPhotoPath(group.fileName) && (
                <img src={group.thumbUrl} alt="" className="size-12 rounded object-cover" />
              )}
              <span className="flex flex-col">
                <span>{group.fileName}</span>
                <span className="text-sm text-muted-foreground">
                  {group.filesFromFolder} in this folder · {group.copyCount} copies
                </span>
              </span>
            </button>
          </li>
        ))}
      </ul>
      <Button type="button" variant="outline" onClick={onResolve}>
        Mark resolved
      </Button>
    </div>
  )
}
