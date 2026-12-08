export type Folder = {
  id: number
  parentId: number | null
  name: string
  directDuplicateFiles: number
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
        className="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left aria-pressed:bg-muted"
        style={{ paddingLeft: `${depth * 16 + 8}px` }}
        onClick={() => onSelect(folder.id)}
      >
        <span>{folder.name}</span>
        <span className="text-muted-foreground">{folder.directDuplicateFiles}</span>
        {label && <span>{label}</span>}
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
