import { useEffect, useRef, useState } from "react"
import { DeleteDialog } from "./components/DeleteDialog"
import { FolderTree, type Folder } from "./components/FolderTree"
import { GroupDetail, type GroupDetailData } from "./components/GroupDetail"
import { GroupList, type GroupRow } from "./components/GroupList"
import { ScanProgress } from "./components/ScanProgress"

type WireGroup = {
  groupId: number
  fileName: string
  filesFromFolder: number
  copyCount: number
  thumbMemberId: number
}

type ListedGroup = GroupRow & { thumbMemberId: number }

type ScanSnapshot = {
  filesSeen: number
  filesHashed: number
  photosCompared: number
  skipped: number
  stopped: boolean
  error?: string
}

type TrashError = { memberId: number; message: string }

type TrashResult = { trashed: number[]; errors: TrashError[] }

export default function App() {
  const [root, setRoot] = useState("")
  const [scanning, setScanning] = useState(false)
  const [showPanes, setShowPanes] = useState(false)
  const [scopeId, setScopeId] = useState<number | null>(null)
  const [progress, setProgress] = useState<ScanSnapshot | null>(null)
  const [folders, setFolders] = useState<Folder[]>([])
  const [selectedFolderId, setSelectedFolderId] = useState<number | null>(null)
  const [groups, setGroups] = useState<ListedGroup[]>([])
  const [selectedGroupId, setSelectedGroupId] = useState<number | null>(null)
  const [detail, setDetail] = useState<GroupDetailData | null>(null)
  const [previewMemberId, setPreviewMemberId] = useState<number | null>(null)
  const [dialogOpen, setDialogOpen] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [trashErrors, setTrashErrors] = useState<string[]>([])
  const alive = useRef(true)
  const scopeRef = useRef<number | null>(null)
  const folderSelection = useRef(0)
  const groupSelection = useRef(0)

  useEffect(() => {
    alive.current = true
    void (async () => {
      try {
        const response = await fetch("/api/settings")
        if (!alive.current || !response.ok) return
        const settings = (await response.json()) as { lastRoot: string | null }
        if (!alive.current || !settings.lastRoot) return
        setRoot(settings.lastRoot)
        await beginScan(settings.lastRoot)
      } catch {
        if (alive.current) setError("Could not load the last folder")
      }
    })()
    return () => {
      alive.current = false
    }
  }, [])

  useEffect(() => {
    if (!scanning || scopeId === null) return
    let active = true
    const tick = async () => {
      const response = await fetch(`/api/scans/${scopeId}`)
      if (!active || !response.ok) return
      const snapshot = (await response.json()) as ScanSnapshot
      if (!active) return
      if (snapshot.error) {
        setError(snapshot.error)
        setShowPanes(false)
        setFolders([])
        setGroups([])
        setDetail(null)
        return
      }
      setProgress(snapshot)
    }
    void tick()
    const timer = setInterval(() => {
      void tick()
    }, 400)
    return () => {
      active = false
      clearInterval(timer)
    }
  }, [scanning, scopeId])

  async function beginScan(rootPath: string) {
    folderSelection.current += 1
    groupSelection.current += 1
    setScanning(true)
    setShowPanes(false)
    setError(null)
    setTrashErrors([])
    setDetail(null)
    setGroups([])
    setSelectedFolderId(null)
    setSelectedGroupId(null)
    setPreviewMemberId(null)
    try {
      const response = await fetch("/api/scans", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ root: rootPath }),
      })
      if (!alive.current) return
      if (!response.ok) {
        const body = (await response.json().catch(() => null)) as { message?: string } | null
        setError(body?.message ?? "Could not start the scan")
        return
      }
      const created = (await response.json()) as { scopeId: number }
      if (!alive.current) return
      scopeRef.current = created.scopeId
      setScopeId(created.scopeId)
      const foldersResponse = await fetch(`/api/scopes/${created.scopeId}/folders`)
      if (!alive.current) return
      if (!foldersResponse.ok) {
        setError("Could not load folders")
        return
      }
      const nextFolders = (await foldersResponse.json()) as Folder[]
      const progressResponse = await fetch(`/api/scans/${created.scopeId}`)
      if (!alive.current) return
      if (progressResponse.ok) {
        const snapshot = (await progressResponse.json()) as ScanSnapshot
        if (!alive.current) return
        if (snapshot.error) {
          setError(snapshot.error)
          setShowPanes(false)
          setFolders([])
          setGroups([])
          setDetail(null)
          return
        }
        setProgress(snapshot)
      }
      setFolders(nextFolders)
      setShowPanes(true)
    } catch {
      if (alive.current) setError("Could not start the scan")
    } finally {
      if (alive.current) setScanning(false)
    }
  }

  async function stopScan() {
    const id = scopeRef.current
    if (id === null) return
    await fetch(`/api/scans/${id}/stop`, { method: "POST" })
  }

  async function selectFolder(id: number) {
    const token = ++folderSelection.current
    groupSelection.current += 1
    setSelectedFolderId(id)
    setSelectedGroupId(null)
    setDetail(null)
    setPreviewMemberId(null)
    setTrashErrors([])
    setGroups([])
    try {
      const response = await fetch(`/api/folders/${id}/groups`)
      if (!alive.current || token !== folderSelection.current) return
      if (!response.ok) {
        setGroups([])
        return
      }
      const wire = (await response.json()) as WireGroup[]
      if (!alive.current || token !== folderSelection.current) return
      setGroups(wire.map(toGroupRow))
    } catch {
      if (!alive.current || token !== folderSelection.current) return
      setGroups([])
    }
  }

  async function selectGroup(id: number) {
    const token = ++groupSelection.current
    const row = groups.find((group) => group.id === id)
    setSelectedGroupId(id)
    setTrashErrors([])
    setDetail(null)
    if (row) setPreviewMemberId(row.thumbMemberId)
    else setPreviewMemberId(null)
    try {
      const response = await fetch(`/api/groups/${id}`)
      if (!alive.current || token !== groupSelection.current) return
      if (!response.ok) return
      const next = (await response.json()) as GroupDetailData
      if (!alive.current || token !== groupSelection.current) return
      setDetail(next)
    } catch {
      if (!alive.current || token !== groupSelection.current) return
    }
  }

  async function markResolved() {
    if (selectedFolderId === null || scopeRef.current === null) return
    const response = await fetch(`/api/folders/${selectedFolderId}/resolved`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ resolved: true }),
    })
    if (!response.ok) return
    const foldersResponse = await fetch(`/api/scopes/${scopeRef.current}/folders`)
    if (!foldersResponse.ok) return
    setFolders((await foldersResponse.json()) as Folder[])
  }

  async function toggleMember(memberId: number, checked: boolean) {
    setDetail((current) =>
      current && {
        ...current,
        members: current.members.map((member) =>
          member.id === memberId ? { ...member, checked } : member,
        ),
      },
    )
    await fetch(`/api/members/${memberId}/checked`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ checked }),
    })
  }

  async function confirmDelete() {
    if (!detail || selectedFolderId === null) return
    const folderToken = folderSelection.current
    const groupToken = groupSelection.current
    const folderId = selectedFolderId
    const groupId = detail.groupId
    const memberIds = detail.members.filter((member) => member.checked).map((member) => member.id)
    const response = await fetch(`/api/groups/${groupId}/trash`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ memberIds }),
    })
    if (!alive.current || !response.ok || folderToken !== folderSelection.current) return
    const result = (await response.json()) as TrashResult
    setTrashErrors(result.errors.map((item) => item.message))
    setDialogOpen(false)
    const again = await fetch(`/api/groups/${groupId}`)
    if (alive.current && groupToken === groupSelection.current) {
      if (again.status === 404) {
        setDetail(null)
        setSelectedGroupId(null)
        setPreviewMemberId(null)
      } else if (again.ok) {
        setDetail((await again.json()) as GroupDetailData)
      }
    }
    if (!alive.current || folderToken !== folderSelection.current) return
    const groupsResponse = await fetch(`/api/folders/${folderId}/groups`)
    if (!alive.current || folderToken !== folderSelection.current) return
    if (!groupsResponse.ok) {
      setGroups([])
      return
    }
    setGroups(((await groupsResponse.json()) as WireGroup[]).map(toGroupRow))
    if (scopeRef.current !== null) {
      const foldersResponse = await fetch(`/api/scopes/${scopeRef.current}/folders`)
      if (foldersResponse.ok) setFolders((await foldersResponse.json()) as Folder[])
    }
  }

  const checked = detail?.members.filter((member) => member.checked) ?? []
  const byteCount = checked.reduce((sum, member) => sum + member.size, 0)

  return (
    <main className="flex min-h-screen flex-col gap-4 p-4">
      <form
        className="flex flex-wrap items-end gap-3"
        onSubmit={(event) => {
          event.preventDefault()
          void beginScan(root)
        }}
      >
        <label className="flex min-w-72 flex-1 flex-col gap-1 text-sm">
          Folder
          <input
            className="rounded-md border bg-background px-2 py-1"
            value={root}
            onChange={(event) => setRoot(event.target.value)}
            required
          />
        </label>
        <button
          type="submit"
          className="rounded-md border px-3 py-1 text-sm"
          disabled={scanning || root.trim() === ""}
        >
          Scan
        </button>
      </form>
      {error && <p role="alert">{error}</p>}
      {(scanning || progress) && (
        <ScanProgress
          filesSeen={progress?.filesSeen ?? 0}
          filesHashed={progress?.filesHashed ?? 0}
          photosCompared={progress?.photosCompared ?? 0}
          skipped={progress?.skipped ?? 0}
          onStop={() => {
            void stopScan()
          }}
        />
      )}
      {showPanes && (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-4 md:grid-cols-[16rem_20rem_minmax(0,1fr)]">
          <section aria-label="Folders">
            <h2 className="mb-2 text-sm font-medium">Folders</h2>
            <FolderTree folders={folders} selectedId={selectedFolderId} onSelect={(id) => { void selectFolder(id) }} />
          </section>
          <section aria-label="Groups">
            <h2 className="mb-2 text-sm font-medium">Groups</h2>
            <GroupList
              groups={groups}
              selectedId={selectedGroupId}
              onSelect={(id) => { void selectGroup(id) }}
              onResolve={() => { void markResolved() }}
            />
          </section>
          <section aria-label="Group">
            {detail && previewMemberId !== null ? (
              <GroupDetail
                detail={detail}
                previewMemberId={previewMemberId}
                onPreview={setPreviewMemberId}
                onToggle={(memberId, checkedMember) => { void toggleMember(memberId, checkedMember) }}
                onDelete={() => setDialogOpen(true)}
              />
            ) : (
              <p className="text-sm text-muted-foreground">Select a folder, then a group.</p>
            )}
            {trashErrors.map((message) => (
              <p key={message} role="alert">{message}</p>
            ))}
          </section>
        </div>
      )}
      <DeleteDialog
        open={dialogOpen}
        fileCount={checked.length}
        byteCount={byteCount}
        onConfirm={() => { void confirmDelete() }}
        onCancel={() => setDialogOpen(false)}
      />
    </main>
  )
}

function toGroupRow(group: WireGroup): ListedGroup {
  return {
    id: group.groupId,
    fileName: group.fileName,
    filesFromFolder: group.filesFromFolder,
    copyCount: group.copyCount,
    thumbUrl: `/api/members/${group.thumbMemberId}/thumb`,
    thumbMemberId: group.thumbMemberId,
  }
}
