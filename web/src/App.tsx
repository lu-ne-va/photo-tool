import { startTransition, useCallback, useEffect, useMemo, useRef, useState } from "react"
import { ChevronLeft, Images } from "lucide-react"
import { useDefaultLayout } from "react-resizable-panels"
import { Outlet, useNavigate, useParams, useSearchParams } from "react-router"
import { scanIdFromParam, searchId, searchPath } from "./reviewLocation"
import { Button } from "@/components/ui/button"
import { ScrollArea } from "@/components/ui/scroll-area"
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable"
import { Column } from "./components/Column"
import { DeleteDialog } from "./components/DeleteDialog"
import { FolderTree, type Folder } from "./components/FolderTree"
import { GroupDetail, type GroupDetailData } from "./components/GroupDetail"
import { GroupList } from "./components/GroupList"
import { folderRows, type FileSort, type FolderFile, type FolderRow } from "./folderFiles"
import { ScanList, type ScanListItem } from "./components/ScanList"
import { ScanMatchOptions } from "./components/ScanMatchOptions"
import { defaultScanMatchOptions, type ScanMatchOptionsValue } from "./scanMatchOptions"
import { ScanProgress } from "./components/ScanProgress"

const homePanelIds = ["setup", "history"]
const reviewPanelIds = ["folders", "groups", "detail"]
const layoutStorage =
  typeof localStorage === "undefined"
    ? { getItem: () => null, setItem: () => {} }
    : localStorage

type ScanSnapshot = {
  filesSeen: number
  filesHashed: number
  photosCompared: number
  photosMatched?: number
  skipped: number
  stage?: string
  stageDone?: number
  stageTotal?: number
  skipNaming?: boolean
  skipLookalikes?: boolean
  stopped: boolean
  finished: boolean
  scanId?: number
  error?: string
}

type TrashError = { memberId: number; message: string }

type TrashResult = { trashed: number[]; errors: TrashError[] }

type FolderTrashError = { path: string; message: string }

type FolderTrashResult = { trashed: string[]; errors: FolderTrashError[] }

export default function App() {
  const [root, setRoot] = useState("")
  const narrow = useNarrow()
  const orientation = narrow ? "vertical" : "horizontal"
  const homeLayout = useDefaultLayout({
    id: narrow ? "photo-home-vertical" : "photo-home",
    panelIds: homePanelIds,
    storage: layoutStorage,
    onlySaveAfterUserInteractions: true,
  })
  const reviewLayout = useDefaultLayout({
    id: narrow ? "photo-review-vertical" : "photo-review",
    panelIds: reviewPanelIds,
    storage: layoutStorage,
    onlySaveAfterUserInteractions: true,
  })
  const [matchOptions, setMatchOptions] = useState<ScanMatchOptionsValue>(defaultScanMatchOptions)
  const navigate = useNavigate()
  const { scanId: scanParam } = useParams()
  const [searchParams, setSearchParams] = useSearchParams()
  const scanId = scanIdFromParam(scanParam)
  const folderId = searchId(searchParams, "folder")
  const groupId = searchId(searchParams, "group")
  const fileId = searchId(searchParams, "file")
  const path = searchPath(searchParams)
  const showPanes = scanId !== null
  const [picking, setPicking] = useState(false)
  const [stopping, setStopping] = useState(false)
  const [scanning, setScanning] = useState(false)
  const [runId, setRunId] = useState<number | null>(null)
  const [scans, setScans] = useState<ScanListItem[]>([])
  const [progress, setProgress] = useState<ScanSnapshot | null>(null)
  const [folders, setFolders] = useState<Folder[]>([])
  const [files, setFiles] = useState<FolderFile[]>([])
  const [filesLoading, setFilesLoading] = useState(false)
  const [sort, setSort] = useState<FileSort>("name-asc")
  const [checkedIds, setCheckedIds] = useState<Set<string>>(() => new Set())
  const [detail, setDetail] = useState<GroupDetailData | null>(null)
  const [copiesLoading, setCopiesLoading] = useState(false)
  const [copiesError, setCopiesError] = useState<string | null>(null)
  const [dialogOpen, setDialogOpen] = useState(false)
  const [deleteTarget, setDeleteTarget] = useState<"copies" | "rows">("copies")
  const [error, setError] = useState<string | null>(null)
  const [trashErrors, setTrashErrors] = useState<string[]>([])
  const alive = useRef(true)
  const runRef = useRef<number | null>(null)
  const reviewRef = useRef({ scanId, folderId, groupId, path })
  const detailRef = useRef(detail)
  const stopRequested = useRef(false)
  reviewRef.current = { scanId, folderId, groupId, path }
  detailRef.current = detail
  const rows = useMemo(() => folderRows(files, sort), [files, sort])
  const selectedRowId = groupId !== null ? `group:${groupId}` : path !== null ? `file:${path}` : null
  const libraryLabel =
    scans.find((scan) => scan.id === scanId)?.folderName || (root ? libraryName(root) : "")

  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])

  const refreshScans = useCallback(async () => {
    const response = await fetch("/api/scans")
    if (!alive.current || !response.ok) return
    const body = (await response.json()) as { scans: ScanListItem[] }
    if (!alive.current) return
    setScans(body.scans)
  }, [])

  useEffect(() => {
    void refreshScans()
  }, [refreshScans])

  useEffect(() => {
    if (scanParam !== undefined && scanId === null) {
      navigate("/", { replace: true })
    }
  }, [navigate, scanId, scanParam])

  useEffect(() => {
    if (scanId === null) {
      setFolders([])
      return
    }
    let cancelled = false
    const requestedId = scanId
    void (async () => {
      const response = await fetch(`/api/scans/${requestedId}/folders`)
      if (cancelled || !alive.current) return
      if (!response.ok) {
        setError("Could not load folders")
        setFolders([])
        navigate("/", { replace: true })
        return
      }
      setFolders((await response.json()) as Folder[])
    })()
    return () => {
      cancelled = true
    }
  }, [navigate, scanId])

  useEffect(() => {
    if (folderId === null) {
      setFiles([])
      setFilesLoading(false)
      return
    }
    let cancelled = false
    const requestedId = folderId
    setFiles([])
    setFilesLoading(true)
    void (async () => {
      try {
        const response = await fetch(`/api/folders/${requestedId}/files`)
        if (cancelled || !alive.current) return
        if (!response.ok) {
          setFiles([])
          return
        }
        const next = (await response.json()) as FolderFile[]
        if (cancelled || !alive.current || reviewRef.current.folderId !== requestedId) return
        setFiles(next)
      } catch {
        if (!cancelled && alive.current) setFiles([])
      } finally {
        if (!cancelled && alive.current && reviewRef.current.folderId === requestedId) {
          setFilesLoading(false)
        }
      }
    })()
    return () => {
      cancelled = true
    }
  }, [folderId, scanId])

  useEffect(() => {
    if (groupId === null) return
    let cancelled = false
    const requestedId = groupId
    setCopiesLoading(true)
    setCopiesError(null)
    setDetail(null)
    void (async () => {
      try {
        const response = await fetch(`/api/groups/${requestedId}`)
        if (cancelled || !alive.current || reviewRef.current.groupId !== requestedId) return
        if (response.status === 404) {
          setCopiesLoading(false)
          setDetail(null)
          setSearchParams((prev) => {
            if (prev.get("group") !== String(requestedId)) return prev
            const next = new URLSearchParams(prev)
            next.delete("group")
            next.delete("file")
            return next
          }, { replace: true })
          return
        }
        if (!response.ok) {
          setCopiesLoading(false)
          setDetail(null)
          setCopiesError("Could not load copies")
          return
        }
        const next = (await response.json()) as GroupDetailData
        if (cancelled || !alive.current || reviewRef.current.groupId !== requestedId) return
        if (next.groupId !== requestedId) {
          setCopiesLoading(false)
          setDetail(null)
          setCopiesError("Could not load copies")
          return
        }
        setDetail(next)
        startTransition(() => {
          setCopiesLoading((loading) => (reviewRef.current.groupId === requestedId ? false : loading))
        })
      } catch {
        if (cancelled || !alive.current || reviewRef.current.groupId !== requestedId) return
        setCopiesLoading(false)
        setDetail(null)
        setCopiesError("Could not load copies")
      }
    })()
    return () => {
      cancelled = true
    }
  }, [groupId, scanId])

  useEffect(() => {
    if (groupId !== null || path !== null) return
    setDetail(null)
    setCopiesLoading(false)
    setCopiesError(null)
  }, [groupId, path])

  useEffect(() => {
    if (groupId !== null || path === null || folderId === null) return
    const file = files.find((item) => item.relativePath === path && item.groupId === null)
    if (!file) return
    setDetail((current) => {
      if (current?.groupId === 0 && current.members[0]?.relativePath === path) return current
      return looseDetail(folderId, path, file.contentCreated)
    })
    setCopiesLoading(false)
  }, [files, folderId, groupId, path])

  useEffect(() => {
    if (!scanning || runId === null) return
    let active = true
    let opened = false
    const tick = async () => {
      const response = await fetch(`/api/runs/${runId}`)
      if (!active) return
      if (!response.ok) {
        if (response.status === 404) {
          setError("Scan run not found")
          setScanning(false)
          setStopping(false)
        }
        return
      }
      const snapshot = (await response.json()) as ScanSnapshot
      if (!active) return
      if (snapshot.error) {
        setError(snapshot.error)
        setFolders([])
        setScanning(false)
        navigate("/", { replace: true })
        return
      }
      setProgress(snapshot)
      if (!snapshot.finished) return
      if (!opened && snapshot.scanId !== undefined) {
        opened = true
        navigate(`/scans/${snapshot.scanId}`)
        if (!snapshot.stopped) void refreshScans()
      }
      setScanning(false)
      setStopping(false)
    }
    void tick()
    const timer = setInterval(() => {
      void tick()
    }, 400)
    return () => {
      active = false
      clearInterval(timer)
    }
  }, [scanning, runId, refreshScans, navigate])

  async function chooseFolder() {
    setPicking(true)
    setError(null)
    try {
      const response = await fetch("/api/pick-folder", { method: "POST" })
      if (!alive.current) return
      if (!response.ok) {
        const body = (await response.json().catch(() => null)) as { message?: string } | null
        setError(body?.message ?? "Could not open the folder dialog")
        return
      }
      const body = (await response.json()) as { path: string | null }
      if (!alive.current || !body.path) return
      setRoot(body.path)
      await beginScan(body.path)
    } catch {
      if (alive.current) setError("Could not open the folder dialog")
    } finally {
      if (alive.current) setPicking(false)
    }
  }

  async function beginScan(rootPath: string) {
    navigate("/", { replace: true })
    setScanning(true)
    setError(null)
    setTrashErrors([])
    setDetail(null)
    setFiles([])
    setCheckedIds(new Set())
    setCopiesLoading(false)
    setCopiesError(null)
    stopRequested.current = false
    setStopping(false)
    setProgress({
      filesSeen: 0,
      filesHashed: 0,
      photosCompared: 0,
      skipped: 0,
      stage: "listing",
      stageDone: 0,
      stageTotal: 0,
      skipNaming: !matchOptions.matchNames,
      skipLookalikes: !matchOptions.matchLookalikes,
      stopped: false,
      finished: false,
    })
    try {
      const response = await fetch("/api/scans", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ root: rootPath, ...matchOptions }),
      })
      if (!alive.current) return
      if (!response.ok) {
        const body = (await response.json().catch(() => null)) as { message?: string } | null
        setError(body?.message ?? "Could not start the scan")
        setScanning(false)
        return
      }
      const created = (await response.json()) as { runId: number }
      if (!alive.current) return
      runRef.current = created.runId
      setRunId(created.runId)
      if (stopRequested.current) {
        await fetch(`/api/runs/${created.runId}/stop`, { method: "POST" })
      }
    } catch {
      if (alive.current) {
        setError("Could not start the scan")
        setScanning(false)
      }
    }
  }

  async function stopScan() {
    stopRequested.current = true
    setStopping(true)
    const id = runRef.current
    await fetch(id === null ? "/api/runs/stop" : `/api/runs/${id}/stop`, { method: "POST" })
  }

  function returnToScans() {
    setTrashErrors([])
    setProgress(null)
    navigate("/")
    void refreshScans()
  }

  function openSavedScan(nextScanId: number) {
    if (scanning) return
    setError(null)
    setTrashErrors([])
    setProgress(null)
    setRunId(null)
    setStopping(false)
    navigate(`/scans/${nextScanId}`)
  }

  function selectFolder(id: number) {
    setTrashErrors([])
    setCheckedIds(new Set())
    setCopiesLoading(false)
    setCopiesError(null)
    setDetail(null)
    setSearchParams({ folder: String(id) })
  }

  function selectGroup(id: number, openFileId: number | null = null) {
    setTrashErrors([])
    if (reviewRef.current.groupId !== id) {
      setCopiesError(null)
      setCopiesLoading(true)
      setDetail(null)
    }
    setSearchParams((prev) => {
      const next = new URLSearchParams(prev)
      next.set("group", String(id))
      next.delete("path")
      if (openFileId === null) next.delete("file")
      else next.set("file", String(openFileId))
      return next
    })
  }

  function selectLoose(relativePath: string, _contentCreated: string | null, openFileId: number | null = null) {
    if (folderId === null) return
    setTrashErrors([])
    if (reviewRef.current.path !== relativePath) {
      setCopiesError(null)
      setCopiesLoading(true)
      setDetail(null)
    }
    setSearchParams((prev) => {
      const next = new URLSearchParams(prev)
      next.set("path", relativePath)
      next.delete("group")
      if (openFileId === null) next.delete("file")
      else next.set("file", String(openFileId))
      return next
    })
  }

  function selectRow(row: FolderRow) {
    if (row.kind === "group") selectGroup(row.groupId)
    else selectLoose(row.relativePath, row.contentCreated)
  }

  function openRow(row: FolderRow) {
    if (row.kind === "group") selectGroup(row.groupId, row.memberIds[0] ?? null)
    else selectLoose(row.relativePath, row.contentCreated, 0)
  }

  function setRowChecked(id: string, checked: boolean) {
    setCheckedIds((current) => {
      const next = new Set(current)
      if (checked) next.add(id)
      else next.delete(id)
      return next
    })
  }

  function forgetChecked(ids: string[]) {
    if (ids.length === 0) return
    setCheckedIds((current) => {
      const next = new Set(current)
      for (const id of ids) next.delete(id)
      return next.size === current.size ? current : next
    })
  }

  function selectFile(id: number | null) {
    setSearchParams((prev) => {
      const next = new URLSearchParams(prev)
      if (id === null) next.delete("file")
      else next.set("file", String(id))
      return next
    }, { replace: id === null })
  }

  async function refreshActiveFolders() {
    const id = reviewRef.current.scanId
    if (id === null) return
    const foldersResponse = await fetch(`/api/scans/${id}/folders`)
    if (!foldersResponse.ok) return
    setFolders((await foldersResponse.json()) as Folder[])
  }

  async function loadFiles(openFolderId: number) {
    const response = await fetch(`/api/folders/${openFolderId}/files`)
    if (!alive.current || reviewRef.current.folderId !== openFolderId) return null
    if (!response.ok) {
      setFiles([])
      return []
    }
    const next = (await response.json()) as FolderFile[]
    if (!alive.current || reviewRef.current.folderId !== openFolderId) return null
    setFiles(next)
    return next
  }

  async function refreshGroupDetail(openGroupId: number) {
    const again = await fetch(`/api/groups/${openGroupId}`)
    if (!alive.current || reviewRef.current.groupId !== openGroupId) return
    if (again.status === 404) {
      setDetail(null)
      setCopiesLoading(false)
      setSearchParams((prev) => {
        const next = new URLSearchParams(prev)
        next.delete("group")
        next.delete("file")
        return next
      }, { replace: true })
      return
    }
    if (!again.ok) return
    const next = (await again.json()) as GroupDetailData
    if (!alive.current || reviewRef.current.groupId !== openGroupId || next.groupId !== openGroupId) return
    setDetail(next)
    setCopiesLoading(false)
  }

  async function markResolved() {
    if (folderId === null || scanId === null) return
    const response = await fetch(`/api/folders/${folderId}/resolved`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ resolved: true }),
    })
    if (!response.ok) return
    await refreshActiveFolders()
  }

  async function renameMember(memberId: number, name: string) {
    if (detailRef.current?.groupId === 0) return
    const response = await fetch(`/api/members/${memberId}/name`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name }),
    })
    if (!response.ok) {
      const body = (await response.json().catch(() => null)) as { message?: string } | null
      throw new Error(body?.message ?? "Could not rename")
    }
    const body = (await response.json()) as { relativePath: string }
    setDetail((current) =>
      current && {
        ...current,
        members: current.members.map((member) =>
          member.id === memberId ? { ...member, relativePath: body.relativePath } : member,
        ),
      },
    )
    const openFolderId = reviewRef.current.folderId
    if (openFolderId !== null) await loadFiles(openFolderId)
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
    if (detailRef.current?.groupId === 0) return
    await fetch(`/api/members/${memberId}/checked`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ checked }),
    })
  }

  async function postFolderTrash(
    openFolderId: number,
    paths: string[],
  ): Promise<{ messages: string[]; trashed: string[] } | null> {
    try {
      const response = await fetch(`/api/folders/${openFolderId}/trash`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ paths }),
      })
      if (!alive.current || reviewRef.current.folderId !== openFolderId) return null
      if (!response.ok) return { messages: ["Could not move files to the Trash"], trashed: [] }
      const result = (await response.json()) as FolderTrashResult
      return { messages: result.errors.map((item) => item.message), trashed: result.trashed }
    } catch {
      if (!alive.current || reviewRef.current.folderId !== openFolderId) return null
      return { messages: ["Could not move files to the Trash"], trashed: [] }
    }
  }

  async function finishFolderTrash(
    openFolderId: number,
    paths: string[],
    openGroupId: number | null,
    openPath: string | null,
    earlierMessages: string[] = [],
    forgottenRowIds: string[] = [],
  ) {
    const outcome =
      paths.length === 0
        ? { messages: [] as string[], trashed: [] as string[] }
        : await postFolderTrash(openFolderId, paths)
    if (outcome === null || !alive.current || reviewRef.current.folderId !== openFolderId) return
    const messages = [...earlierMessages, ...outcome.messages]
    setTrashErrors(messages)
    setDialogOpen(false)
    forgetChecked([
      ...forgottenRowIds,
      ...outcome.trashed.map((relativePath) => `file:${relativePath}`),
    ])
    const nextFiles = await loadFiles(openFolderId)
    if (nextFiles === null || !alive.current || reviewRef.current.folderId !== openFolderId) return
    if (openGroupId !== null && reviewRef.current.groupId === openGroupId) {
      await refreshGroupDetail(openGroupId)
    } else if (openPath !== null && reviewRef.current.path === openPath) {
      const file = nextFiles.find((item) => item.relativePath === openPath && item.groupId === null)
      if (file) setDetail(looseDetail(openFolderId, openPath, file.contentCreated))
      else {
        setDetail(null)
        setCopiesLoading(false)
        setSearchParams((prev) => {
          const next = new URLSearchParams(prev)
          next.delete("path")
          next.delete("file")
          return next
        }, { replace: true })
      }
    }
    if (!alive.current || reviewRef.current.folderId !== openFolderId) return
    await refreshActiveFolders()
  }

  async function confirmCopyDelete() {
    if (!detail || folderId === null) return
    if (detail.groupId === 0) {
      const paths = detail.members.filter((member) => member.checked).map((member) => member.relativePath)
      await finishFolderTrash(folderId, paths, reviewRef.current.groupId, reviewRef.current.path)
      return
    }
    const openFolderId = folderId
    const openGroupId = detail.groupId
    const memberIds = detail.members.filter((member) => member.checked).map((member) => member.id)
    const response = await fetch(`/api/groups/${openGroupId}/trash`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ memberIds }),
    })
    if (!alive.current || !response.ok || reviewRef.current.folderId !== openFolderId) return
    const result = (await response.json()) as TrashResult
    setTrashErrors(result.errors.map((item) => item.message))
    setDialogOpen(false)
    await refreshGroupDetail(openGroupId)
    if (!alive.current || reviewRef.current.folderId !== openFolderId) return
    await loadFiles(openFolderId)
    if (!alive.current || reviewRef.current.folderId !== openFolderId) return
    await refreshActiveFolders()
  }

  async function confirmRowDelete() {
    if (folderId === null) return
    const openFolderId = folderId
    const openGroupId = reviewRef.current.groupId
    const openPath = reviewRef.current.path
    const memberIdsByGroup = new Map<number, number[]>()
    const paths: string[] = []
    for (const row of rows) {
      if (!checkedIds.has(row.id)) continue
      if (row.kind === "group") memberIdsByGroup.set(row.groupId, row.memberIds)
      else paths.push(row.relativePath)
    }
    const messages: string[] = []
    const forgottenRowIds: string[] = []
    for (const [rowGroupId, memberIds] of memberIdsByGroup) {
      if (memberIds.length === 0) continue
      try {
        let marked = true
        for (const memberId of memberIds) {
          const checkedResponse = await fetch(`/api/members/${memberId}/checked`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ checked: true }),
          })
          if (!alive.current || reviewRef.current.folderId !== openFolderId) return
          if (!checkedResponse.ok) {
            marked = false
            break
          }
        }
        if (!marked) {
          messages.push("Could not move files to the Trash")
          continue
        }
        const response = await fetch(`/api/groups/${rowGroupId}/trash`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ memberIds }),
        })
        if (!alive.current || reviewRef.current.folderId !== openFolderId) return
        if (!response.ok) {
          messages.push("Could not move files to the Trash")
          continue
        }
        const result = (await response.json()) as TrashResult
        messages.push(...result.errors.map((item) => item.message))
        const trashed = new Set(result.trashed)
        if (result.errors.length === 0 && memberIds.every((id) => trashed.has(id))) {
          forgottenRowIds.push(`group:${rowGroupId}`)
        }
      } catch {
        if (!alive.current || reviewRef.current.folderId !== openFolderId) return
        messages.push("Could not move files to the Trash")
      }
    }
    await finishFolderTrash(openFolderId, paths, openGroupId, openPath, messages, forgottenRowIds)
  }

  function confirmDelete() {
    if (deleteTarget === "rows") return confirmRowDelete()
    return confirmCopyDelete()
  }

  const copyChecked = detail?.members.filter((member) => member.checked) ?? []
  const rowFileCount = rows.reduce((sum, row) => {
    if (!checkedIds.has(row.id)) return sum
    return sum + (row.kind === "group" ? row.memberIds.length : 1)
  }, 0)
  const dialogFileCount = deleteTarget === "rows" ? rowFileCount : copyChecked.length
  const dialogByteCount = deleteTarget === "rows" ? 0 : copyChecked.reduce((sum, member) => sum + member.size, 0)

  return (
    <main className="flex h-dvh max-w-full min-w-0 flex-col overflow-hidden bg-background">
      <header className="flex min-w-0 shrink-0 flex-wrap items-center gap-2 border-b px-3 py-2 sm:px-4">
        {showPanes ? (
          <Button type="button" variant="ghost" size="sm" onClick={() => returnToScans()}>
            <ChevronLeft />
            Scans
          </Button>
        ) : (
          <div className="flex shrink-0 items-center gap-2">
            <span className="flex size-7 items-center justify-center rounded-md bg-foreground text-background">
              <Images className="size-3.5" />
            </span>
            <span className="text-sm font-semibold tracking-tight">Photos</span>
          </div>
        )}
        <p className="min-w-0 flex-1 truncate text-sm text-muted-foreground">
          {showPanes ? libraryLabel || "Review" : root || "No folder selected"}
        </p>
        {!showPanes && (
          <div className="flex shrink-0 items-center gap-2">
            <Button
              type="button"
              variant="outline"
              disabled={scanning || picking}
              onClick={() => {
                void chooseFolder()
              }}
            >
              {picking ? "Choosing…" : "Choose folder"}
            </Button>
            <Button
              type="button"
              disabled={scanning || picking || root.trim() === ""}
              onClick={() => {
                void beginScan(root)
              }}
            >
              Scan
            </Button>
          </div>
        )}
      </header>
      {error && (
        <p role="alert" className="shrink-0 border-b bg-destructive/10 px-4 py-2 text-sm text-destructive">
          {error}
        </p>
      )}
      {showPanes ? (
        <ResizablePanelGroup
          id={narrow ? "photo-review-vertical" : "photo-review"}
          key={orientation}
          orientation={orientation}
          className="min-h-0 min-w-0 flex-1"
          defaultLayout={reviewLayout.defaultLayout}
          onLayoutChanged={reviewLayout.onLayoutChanged}
        >
          <ResizablePanel id="folders" defaultSize="24%" minSize="16%" className="min-h-0 min-w-0" style={{ overflow: "hidden" }}>
            <Column label="Folders" title="Folders" meta="Duplicates / files">
              <FolderTree
                folders={folders}
                selectedId={folderId}
                onSelect={selectFolder}
              />
            </Column>
          </ResizablePanel>
          <ResizableHandle />
          <ResizablePanel id="groups" defaultSize="30%" minSize="18%" className="min-h-0 min-w-0" style={{ overflow: "hidden" }}>
            <Column
              label="Groups"
              title="Groups"
              meta={folderId === null ? "Pick a folder" : filesLoading ? "Loading files" : `${files.length} files`}
            >
              <GroupList
                rows={rows}
                folderId={folderId}
                selectedId={selectedRowId}
                sort={sort}
                onSort={setSort}
                checkedIds={checkedIds}
                onChecked={setRowChecked}
                onSelect={selectRow}
                onOpenFile={openRow}
                onDelete={() => {
                  setDeleteTarget("rows")
                  setDialogOpen(true)
                }}
                deleteDisabled={checkedIds.size === 0}
                resolveDisabled={folderId === null}
                loading={filesLoading}
                onResolve={() => {
                  void markResolved()
                }}
              />
            </Column>
          </ResizablePanel>
          <ResizableHandle />
          <ResizablePanel id="detail" defaultSize="46%" minSize="24%" className="min-h-0 min-w-0" style={{ overflow: "hidden" }}>
            <section aria-label="Group" className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden bg-background">
              <header className="flex shrink-0 items-baseline justify-between gap-3 border-b px-3 py-2.5 sm:px-4">
                <h2 className="shrink-0 text-sm font-medium tracking-tight">Copies</h2>
                <p className="min-w-0 truncate text-xs text-muted-foreground">
                  {copiesLoading ? "Loading copies" : detail ? `${detail.members.length} files` : "Pick a group"}
                </p>
              </header>
              <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
                {copiesLoading ? (
                  <div className="flex flex-1 items-center justify-center p-6 text-center">
                    <p className="max-w-xs text-sm text-muted-foreground">Loading copies</p>
                  </div>
                ) : copiesError ? (
                  <div className="flex flex-1 items-center justify-center p-6 text-center">
                    <p role="alert" className="max-w-xs text-sm text-destructive">{copiesError}</p>
                  </div>
                ) : detail ? (
                  <GroupDetail
                    detail={detail}
                    openMemberId={fileId}
                    onOpenMemberId={selectFile}
                    onToggle={(memberId, checkedMember) => {
                      void toggleMember(memberId, checkedMember)
                    }}
                    onDelete={() => {
                      setDeleteTarget("copies")
                      setDialogOpen(true)
                    }}
                    onRename={(memberId, name) => renameMember(memberId, name)}
                  />
                ) : (
                  <div className="flex flex-1 items-center justify-center p-6 text-center">
                    <p className="max-w-xs text-sm text-muted-foreground">Select a folder, then a group.</p>
                  </div>
                )}
                {trashErrors.map((message) => (
                  <p key={message} role="alert" className="shrink-0 px-4 py-2 text-sm text-destructive">
                    {message}
                  </p>
                ))}
              </div>
            </section>
          </ResizablePanel>
        </ResizablePanelGroup>
      ) : (
        <ResizablePanelGroup
          id={narrow ? "photo-home-vertical" : "photo-home"}
          key={orientation}
          orientation={orientation}
          className="min-h-0 min-w-0 flex-1"
          defaultLayout={homeLayout.defaultLayout}
          onLayoutChanged={homeLayout.onLayoutChanged}
        >
          <ResizablePanel id="setup" defaultSize="36%" minSize="24%" className="min-h-0 min-w-0" style={{ overflow: "hidden" }}>
            <section className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden bg-background">
              <header className="shrink-0 border-b px-3 py-2.5 sm:px-4">
                <h2 className="text-sm font-medium tracking-tight">New scan</h2>
                <p className="text-xs text-muted-foreground">Choose a folder and what to compare.</p>
              </header>
              <ScrollArea className="min-h-0 min-w-0 flex-1">
                <div className="flex min-w-0 max-w-full flex-col gap-4 p-3 sm:p-4">
                  <ScanMatchOptions
                    value={matchOptions}
                    onChange={setMatchOptions}
                    disabled={scanning || picking}
                  />
                  {(scanning || progress) && (
                    <ScanProgress
                      active={scanning}
                      finished={progress?.finished ?? false}
                      stage={progress?.stage ?? "listing"}
                      stageDone={progress?.stageDone ?? 0}
                      stageTotal={progress?.stageTotal ?? 0}
                      skipped={progress?.skipped ?? 0}
                      skipNaming={progress?.skipNaming}
                      skipLookalikes={progress?.skipLookalikes}
                      stopping={stopping}
                      onStop={() => {
                        void stopScan()
                      }}
                    />
                  )}
                </div>
              </ScrollArea>
            </section>
          </ResizablePanel>
          <ResizableHandle />
          <ResizablePanel id="history" defaultSize="64%" minSize="30%" className="min-h-0 min-w-0" style={{ overflow: "hidden" }}>
            <Column label="Saved scans" title="Saved scans" meta={scans.length === 0 ? "None yet" : `${scans.length} saved`} scroll>
              <div className="min-w-0 p-3">
                <ScanList
                  scans={scans}
                  disabled={scanning}
                  onSelect={(id) => {
                    void openSavedScan(id)
                  }}
                />
              </div>
            </Column>
          </ResizablePanel>
        </ResizablePanelGroup>
      )}
      <DeleteDialog
        open={dialogOpen}
        fileCount={dialogFileCount}
        byteCount={dialogByteCount}
        onConfirm={() => { void confirmDelete() }}
        onCancel={() => setDialogOpen(false)}
      />
      <Outlet />
    </main>
  )
}

function useNarrow() {
  const query = "(max-width: 900px)"
  const [narrow, setNarrow] = useState(() =>
    typeof window.matchMedia === "function" ? window.matchMedia(query).matches : false,
  )
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return
    const media = window.matchMedia(query)
    const apply = () => setNarrow(media.matches)
    apply()
    media.addEventListener("change", apply)
    return () => media.removeEventListener("change", apply)
  }, [])
  return narrow
}

function libraryName(path: string) {
  const trimmed = path.replace(/[\\/]+$/, "")
  const index = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"))
  return index === -1 ? trimmed : trimmed.slice(index + 1)
}

function looseDetail(folderId: number, relativePath: string, contentCreated: string | null): GroupDetailData {
  return {
    groupId: 0,
    previewMemberId: 0,
    members: [{
      id: 0,
      relativePath,
      size: 0,
      percent: 0,
      kind: "name",
      checked: false,
      resolved: false,
      bar: null,
      contentCreated,
      thumbUrl: `/api/folders/${folderId}/file/thumb?path=${encodeURIComponent(relativePath)}`,
      previewUrl: `/api/folders/${folderId}/file/preview?path=${encodeURIComponent(relativePath)}`,
    }],
  }
}