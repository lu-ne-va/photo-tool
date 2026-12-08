import { createContext, memo, useContext, useEffect, useMemo, useState } from "react"
import type { Key } from "react-aria-components"
import {
  Button,
  Collection,
  ListLayout,
  Tree,
  TreeItem,
  TreeItemContent,
  Virtualizer,
} from "react-aria-components"
import { BadgeCheck, Check, ChevronRight } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { IconButton } from "@/components/ui/icon-button"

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

type FolderNode = Folder & { children: FolderNode[] }

const pad = 8
const indent = 16
const chevron = 16
const rowSize = 32

const FolderActions = createContext<(id: number) => void>(() => {})

function guideX(level: number) {
  return pad + level * indent + chevron / 2
}

function openKeys(folders: Folder[], selectedId: number | null) {
  const open = new Set<Key>()
  for (const folder of folders) {
    if (folder.parentId === null) open.add(folder.id)
  }
  if (selectedId === null) return open
  const byId = new Map(folders.map((folder) => [folder.id, folder]))
  let current = byId.get(selectedId)
  while (current?.parentId != null) {
    open.add(current.parentId)
    current = byId.get(current.parentId)
  }
  return open
}

function folderNodes(folders: Folder[]) {
  const byParent = new Map<number | null, FolderNode[]>()
  const nodes = new Map<number, FolderNode>()
  for (const folder of folders) nodes.set(folder.id, { ...folder, children: [] })
  for (const folder of folders) {
    const node = nodes.get(folder.id)
    if (!node) continue
    const list = byParent.get(folder.parentId) ?? []
    list.push(node)
    byParent.set(folder.parentId, list)
  }
  for (const [parentId, list] of byParent) {
    if (parentId === null) continue
    const parent = nodes.get(parentId)
    if (parent) parent.children = list
  }
  return byParent.get(null) ?? []
}

export function FolderTree({ folders, selectedId, onSelect }: FolderTreeProps) {
  const items = useMemo(() => folderNodes(folders), [folders])
  const [expandedKeys, setExpandedKeys] = useState<Set<Key>>(() => openKeys(folders, selectedId))
  const selectedKeys = useMemo(
    () => (selectedId === null ? new Set<Key>() : new Set<Key>([selectedId])),
    [selectedId],
  )

  useEffect(() => {
    setExpandedKeys((current) => {
      const required = openKeys(folders, selectedId)
      let changed = false
      const next = new Set(current)
      for (const id of required) {
        if (!next.has(id)) {
          next.add(id)
          changed = true
        }
      }
      return changed ? next : current
    })
  }, [folders, selectedId])

  return (
    <FolderActions.Provider value={onSelect}>
      <Virtualizer layout={ListLayout} layoutOptions={{ rowSize, padding: 8 }}>
        <Tree
          aria-label="Folders"
          className="group/tree h-full min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto outline-none [scrollbar-color:var(--border)_transparent] [scrollbar-width:thin]"
          items={items}
          selectionMode="single"
          selectionBehavior="replace"
          disallowEmptySelection
          escapeKeyBehavior="none"
          selectedKeys={selectedKeys}
          onSelectionChange={(keys) => {
            if (keys === "all") return
            const key = [...keys][0]
            if (typeof key === "number") onSelect(key)
          }}
          expandedKeys={expandedKeys}
          onExpandedChange={setExpandedKeys}
          dependencies={[folders]}
        >
          {(item) => <FolderRow item={item} />}
        </Tree>
      </Virtualizer>
    </FolderActions.Provider>
  )
}

const FolderRow = memo(function FolderRow({ item }: { item: FolderNode }) {
  const onSelect = useContext(FolderActions)
  return (
    <TreeItem id={item.id} textValue={item.name} className="relative h-8 w-full cursor-pointer scroll-m-2 outline-none">
      <TreeItemContent>
        {({ isExpanded, hasChildItems, level, isSelected, isFocused, isFocusVisible }) => {
          const depth = level - 1
          const highlighted = isSelected || isFocused
          return (
            <div className="flex h-full w-full items-center py-px">
              {Array.from({ length: depth }, (_, ancestor) => (
                <span
                  key={ancestor}
                  aria-hidden="true"
                  className="pointer-events-none absolute top-0 bottom-0 w-px -translate-x-1/2 bg-border opacity-0 group-hover/tree:opacity-100"
                  style={{ left: guideX(ancestor) }}
                />
              ))}
              {hasChildItems ? (
                <Button
                  slot="chevron"
                  aria-label={isExpanded ? "Collapse branch" : "Expand branch"}
                  className="z-10 flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-sm text-muted-foreground hover:bg-muted"
                  style={{ marginLeft: pad + depth * indent }}
                >
                  <ChevronRight className={isExpanded ? "size-3.5 rotate-90" : "size-3.5"} />
                </Button>
              ) : (
                <span className="size-4 shrink-0" style={{ marginLeft: pad + depth * indent }} />
              )}
              <div className={`flex h-full min-w-0 flex-1 items-center rounded-lg ${highlighted ? "bg-accent" : "hover:bg-muted/80"} ${isFocusVisible ? "outline-2 -outline-offset-2 outline-ring" : ""}`}>
                <span className="min-w-0 flex-1 truncate px-1.5 text-left text-[13px] leading-5">{item.name}</span>
                {item.tag === "clear" && (
                  <IconButton type="button" variant="ghost" size="icon-xs" label="Clear" side="left" className="cursor-pointer hover:bg-background" onClick={() => onSelect(item.id)}>
                    <Check />
                  </IconButton>
                )}
                {item.tag === "resolved" && (
                  <IconButton type="button" variant="ghost" size="icon-xs" label="Resolved" side="left" className="cursor-pointer text-emerald-700 hover:bg-background" onClick={() => onSelect(item.id)}>
                    <BadgeCheck />
                  </IconButton>
                )}
                <Badge variant="secondary" className="mr-1.5 shrink-0 tabular-nums" title="Duplicates / files in this folder">
                  {item.directDuplicateFiles}/{item.directFileCount}
                </Badge>
              </div>
            </div>
          )
        }}
      </TreeItemContent>
      {item.children.length > 0 && (
        <Collection items={item.children}>
          {(child) => <FolderRow item={child} />}
        </Collection>
      )}
    </TreeItem>
  )
})
