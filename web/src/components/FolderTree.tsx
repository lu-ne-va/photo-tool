export type Folder = {
  id: number
  parentId: number | null
  name: string
  directDuplicateFiles: number
  directFileCount: number
  tag: string | null
}

type FolderTreeProps = {
  folders: Folder[]
  selectedId: number | null
  onSelect: (id: number) => void
}

function tagLabel(tag: string) {
  if (tag === "clear") return "Clear"
  if (tag === "resolved") return "Resolved"
  return null
}

export function FolderTree({ folders, selectedId, onSelect }: FolderTreeProps) {
  const roots = folders.filter((folder) => folder.parentId === null)
  return (
    <ul className="m-0 list-none p-0">
      {roots.map((folder) => (
        <FolderBranch
          key={folder.id}
          folder={folder}
          folders={folders}
          depth={0}
          selectedId={selectedId}
          onSelect={onSelect}
        />
      ))}
    </ul>
  )
}

function FolderBranch({
  folder,
  folders,
  depth,
  selectedId,
  onSelect,
}: {
  folder: Folder
  folders: Folder[]
  depth: number
  selectedId: number | null
  onSelect: (id: number) => void
}) {
  const children = folders.filter((item) => item.parentId === folder.id)
  const label = folder.tag ? tagLabel(folder.tag) : null
  return (
    <li>
      <button
        type="button"
        aria-pressed={selectedId === folder.id}
        className="flex w-full min-w-0 items-center gap-2 rounded-md py-1 pr-2 text-left text-[13px] leading-5 hover:bg-muted/80 aria-pressed:bg-accent"
        style={{ paddingLeft: `${depth * 12 + 8}px` }}
        onClick={() => onSelect(folder.id)}
      >
        <span className="min-w-0 flex-1 truncate">{folder.name}</span>
        <span
          className="shrink-0 text-xs tabular-nums text-muted-foreground"
          title="Duplicates / files in this folder"
        >
          {folder.directDuplicateFiles}/{folder.directFileCount}
        </span>
        {label && (
          <span
            className={
              folder.tag === "resolved"
                ? "shrink-0 text-xs font-medium text-emerald-700"
                : "shrink-0 text-xs text-muted-foreground"
            }
          >
            {label}
          </span>
        )}
      </button>
      {children.length > 0 && (
        <ul className="m-0 list-none p-0">
          {children.map((child) => (
            <FolderBranch
              key={child.id}
              folder={child}
              folders={folders}
              depth={depth + 1}
              selectedId={selectedId}
              onSelect={onSelect}
            />
          ))}
        </ul>
      )}
    </li>
  )
}
