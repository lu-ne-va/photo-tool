export type FolderFile = {
  name: string
  relativePath: string
  contentCreated: string | null
  memberId: number | null
  groupId: number | null
  groupCopyCount: number | null
}

export type FileSort =
  | "name-asc"
  | "name-desc"
  | "date-newest"
  | "date-oldest"
  | "copies-asc"
  | "copies-desc"

export type FolderRow =
  | {
      kind: "group"
      id: string
      groupId: number
      name: string
      relativePath: string
      filesFromFolder: number
      copyCount: number
      contentCreated: string | null
      memberIds: number[]
    }
  | {
      kind: "file"
      id: string
      name: string
      relativePath: string
      contentCreated: string | null
    }

function compareName(a: { name: string }, b: { name: string }): number {
  return a.name.localeCompare(b.name)
}

function compareMember(a: FolderFile, b: FolderFile): number {
  const byName = a.name.localeCompare(b.name)
  if (byName !== 0) return byName
  return a.relativePath.localeCompare(b.relativePath)
}

function earliestContentCreated(dates: string[]): string {
  return dates.reduce((earliest, d) =>
    Date.parse(d) < Date.parse(earliest) ? d : earliest,
  )
}

function collapseGroup(groupId: number, members: FolderFile[]): FolderRow {
  const ordered = [...members].sort(compareMember)
  const lead = ordered[0]!
  const dated = ordered
    .map((f) => f.contentCreated)
    .filter((d): d is string => d !== null)
  const contentCreated =
    dated.length === 0 ? null : earliestContentCreated(dated)

  const memberIds = ordered
    .map((f) => f.memberId)
    .filter((id): id is number => id !== null)

  return {
    kind: "group",
    id: `group:${groupId}`,
    groupId,
    name: lead.name,
    relativePath: lead.relativePath,
    filesFromFolder: members.length,
    copyCount: lead.groupCopyCount ?? 0,
    contentCreated,
    memberIds,
  }
}

function rowCopyCount(row: FolderRow): number {
  return row.kind === "group" ? row.copyCount : 1
}

function rowDateMs(row: FolderRow): number | null {
  if (row.contentCreated === null) return null
  return Date.parse(row.contentCreated)
}

function sortRows(rows: FolderRow[], sort: FileSort): FolderRow[] {
  const byName = (a: FolderRow, b: FolderRow) => compareName(a, b)

  const cmp = (a: FolderRow, b: FolderRow): number => {
    let primary = 0
    switch (sort) {
      case "name-asc":
        primary = compareName(a, b)
        break
      case "name-desc":
        primary = compareName(b, a)
        break
      case "date-newest":
      case "date-oldest": {
        const aMs = rowDateMs(a)
        const bMs = rowDateMs(b)
        const aMissing = aMs === null
        const bMissing = bMs === null
        if (aMissing && bMissing) primary = 0
        else if (aMissing) primary = 1
        else if (bMissing) primary = -1
        else if (sort === "date-newest") primary = bMs - aMs
        else primary = aMs - bMs
        break
      }
      case "copies-asc":
        primary = rowCopyCount(a) - rowCopyCount(b)
        break
      case "copies-desc":
        primary = rowCopyCount(b) - rowCopyCount(a)
        break
    }
  if (primary !== 0) return primary
  return byName(a, b)
  }

  return [...rows].sort(cmp)
}

export function folderRows(files: FolderFile[], sort: FileSort): FolderRow[] {
  const loose: FolderFile[] = []
  const byGroup = new Map<number, FolderFile[]>()

  for (const file of files) {
    if (file.groupId === null) {
      loose.push(file)
      continue
    }
    const bucket = byGroup.get(file.groupId)
    if (bucket) bucket.push(file)
    else byGroup.set(file.groupId, [file])
  }

  const rows: FolderRow[] = []
  for (const [groupId, members] of byGroup) {
    rows.push(collapseGroup(groupId, members))
  }
  for (const file of loose) {
    rows.push({
      kind: "file",
      id: `file:${file.relativePath}`,
      name: file.name,
      relativePath: file.relativePath,
      contentCreated: file.contentCreated,
    })
  }

  return sortRows(rows, sort)
}