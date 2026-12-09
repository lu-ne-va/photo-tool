import { act, cleanup, render as mountApp, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { MemoryRouter, useLocation, useNavigate } from "react-router"
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest"
import { AppRoutes } from "./routes"

function LocationProbe() {
  const location = useLocation()
  return <div data-testid="location">{`${location.pathname}${location.search}`}</div>
}

function HistoryBack() {
  const navigate = useNavigate()
  return (
    <button type="button" onClick={() => navigate(-1)}>
      History back
    </button>
  )
}

function renderAt(initialEntry = "/") {
  return mountApp(
    <MemoryRouter initialEntries={[initialEntry]}>
      <LocationProbe />
      <AppRoutes />
    </MemoryRouter>,
  )
}

const folders = [
  { id: 1, parentId: null, name: "january", directDuplicateFiles: 1, directFileCount: 2, tag: null },
  { id: 2, parentId: null, name: "backup", directDuplicateFiles: 1, directFileCount: 1, tag: null },
]

const folderOneFiles = [
  { name: "a.jpg", relativePath: "january/a.jpg", contentCreated: "2020-01-01T00:00:00Z", memberId: 1, groupId: 3, groupCopyCount: 2 },
  { name: "b.jpg", relativePath: "january/b.jpg", contentCreated: "2020-03-03T00:00:00Z", memberId: 2, groupId: 3, groupCopyCount: 2 },
  { name: "c.jpg", relativePath: "january/c.jpg", contentCreated: null, memberId: null, groupId: null, groupCopyCount: null },
]

const otherFolderMemberId = 8

const photoListFile = {
  name: "photo.jpg",
  relativePath: "january/one.jpg",
  contentCreated: null,
  memberId: 1,
  groupId: 3,
  groupCopyCount: 2,
}

function listedFile(name: string, groupId: number, relativePath = name) {
  return {
    name,
    relativePath,
    contentCreated: null,
    memberId: groupId,
    groupId,
    groupCopyCount: 2,
  }
}

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

function emptyScansList() {
  return json({ scans: [] })
}

test("POST body includes matchNames matchLookalikes and thresholds", async () => {
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    if (url.endsWith("/api/scans") && init?.method !== "POST") return emptyScansList()
    if (url.endsWith("/api/pick-folder") && init?.method === "POST") return json({ path: "/photos" })
    if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
    if (url.endsWith("/api/runs/7")) return json({ ...finishedProgress, finished: false })
    return new Response("missing", { status: 404 })
  })
  vi.stubGlobal("fetch", fetchMock)

  const user = userEvent.setup()
  renderAt()
  await user.click(screen.getByRole("checkbox", { name: /Find lookalikes/ }))
  await user.click(screen.getByRole("button", { name: "Choose folder" }))
  await waitFor(() => {
    const post = fetchMock.mock.calls.find(
      (call) => String(call[0]).endsWith("/api/scans") && call[1]?.method === "POST",
    )
    expect(post).toBeDefined()
    const body = JSON.parse(post![1]!.body as string)
    expect(body).toMatchObject({
      root: "/photos",
      matchNames: true,
      matchLookalikes: false,
      structureJoin: 75,
      colorSoft: 45,
      structureColorWaive: 88,
    })
  })
})

test("progress stub with skipLookalikes paints skipped stages", async () => {
  const inProgress = {
    filesSeen: 5,
    filesHashed: 5,
    photosCompared: 0,
    skipped: 0,
    stage: "naming",
    stageDone: 0,
    stageTotal: 0,
    skipNaming: false,
    skipLookalikes: true,
    stopped: false,
    finished: false,
  }
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") return emptyScansList()
      if (url.endsWith("/api/pick-folder") && init?.method === "POST") return json({ path: "/photos" })
      if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
      if (url.endsWith("/api/runs/7")) return json(inProgress)
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(screen.getByRole("button", { name: "Choose folder" }))
  expect(await screen.findByText(/Embedding photos \(skipped\)/)).toHaveClass("text-red-600")
  expect(screen.getByText(/Matching lookalikes \(skipped\)/)).toHaveClass("text-red-600")
})

test("reload shows saved scans and does not open panes", async () => {
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    if (url.endsWith("/api/scans") && init?.method !== "POST") {
      return json({
        scans: [{ id: 3, folderName: "Archive", finishedAtMs: 1_700_000_000_000, root: "/archive" }],
      })
    }
    if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
    return new Response("missing", { status: 404 })
  })
  vi.stubGlobal("fetch", fetchMock)

  renderAt()
  expect(await screen.findByRole("button", { name: /Archive/ })).toBeInTheDocument()
  expect(screen.queryByRole("region", { name: "Folders" })).not.toBeInTheDocument()
  expect(fetchMock.mock.calls.some((call) => String(call[0]).endsWith("/api/scans") && call[1]?.method === "POST")).toBe(
    false,
  )
})

test("saved scans are not selectable while a scan is in progress", async () => {
  const inProgress = {
    filesSeen: 1,
    filesHashed: 0,
    photosCompared: 0,
    skipped: 0,
    stopped: false,
    finished: false,
  }
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") {
        return json({
          scans: [{ id: 9, folderName: "Saved", finishedAtMs: 0, root: "/saved" }],
        })
      }
      if (url.endsWith("/api/pick-folder") && init?.method === "POST") return json({ path: "/photos" })
      if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
      if (url.endsWith("/api/runs/7")) return json(inProgress)
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(screen.getByRole("button", { name: "Choose folder" }))
  await user.click(screen.getByRole("button", { name: "Scan" }))
  const saved = await screen.findByRole("button", { name: /Saved/ })
  expect(saved).toBeDisabled()
  await user.click(saved)
  expect(screen.queryByRole("region", { name: "Folders" })).not.toBeInTheDocument()
})

test("clicking a saved scan loads folders like a finished run", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") {
        return json({
          scans: [{ id: 9, folderName: "Saved", finishedAtMs: 0, root: "/saved" }],
        })
      }
      if (url.endsWith("/api/scans/9/folders")) return json(folders)
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(await screen.findByRole("button", { name: /Saved/ }))
  expect(await screen.findByRole("row", { name: /january/ })).toBeInTheDocument()
})

test("Scans control returns to landing without auto-reopening", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") {
        return json({
          scans: [{ id: 9, folderName: "Saved", finishedAtMs: 0, root: "/saved" }],
        })
      }
      if (url.endsWith("/api/scans/9/folders")) return json(folders)
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(await screen.findByRole("button", { name: /Saved/ }))
  expect(await screen.findByRole("row", { name: /january/ })).toBeInTheDocument()
  await user.click(screen.getByRole("button", { name: "Scans" }))
  expect(screen.queryByRole("region", { name: "Folders" })).not.toBeInTheDocument()
  expect(screen.getByRole("button", { name: /Saved/ })).toBeInTheDocument()
})

test("a stale groups response does not replace the groups for the later folder", async () => {
  let releaseJanuary: (response: Response) => void = () => {}
  const januaryGroups = new Promise<Response>((resolve) => {
    releaseJanuary = resolve
  })
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") return emptyScansList()
      if (url.endsWith("/api/pick-folder") && init?.method === "POST") return json({ path: "/photos" })
      if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
      if (url.endsWith("/api/runs/7")) return json(finishedProgress)
      if (url.endsWith("/api/scans/7/folders")) return json(folders)
      if (url.endsWith("/api/folders/1/files")) return januaryGroups
      if (url.endsWith("/api/folders/2/files")) {
        return json([listedFile("backup.jpg", 20, "backup/backup.jpg")])
      }
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(screen.getByRole("button", { name: "Choose folder" }))
  await user.click(await screen.findByRole("row", { name: /january/ }))
  await user.click(screen.getByRole("row", { name: /backup/ }))
  expect(await screen.findByText("backup.jpg")).toBeInTheDocument()

  await act(async () => {
    releaseJanuary(json([listedFile("old.jpg", 10, "january/old.jpg")]))
    await januaryGroups
  })
  expect(screen.queryByText("old.jpg")).not.toBeInTheDocument()
  expect(screen.getByText("backup.jpg")).toBeInTheDocument()
})

test("a failed groups response clears the previous folder's groups", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") return emptyScansList()
      if (url.endsWith("/api/pick-folder") && init?.method === "POST") return json({ path: "/photos" })
      if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
      if (url.endsWith("/api/runs/7")) return json(finishedProgress)
      if (url.endsWith("/api/scans/7/folders")) return json(folders)
      if (url.endsWith("/api/folders/1/files")) return json([listedFile("old.jpg", 10, "january/old.jpg")])
      if (url.endsWith("/api/folders/2/files")) return new Response("no", { status: 500 })
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(screen.getByRole("button", { name: "Choose folder" }))
  await user.click(await screen.findByRole("row", { name: /january/ }))
  expect(await screen.findByText("old.jpg")).toBeInTheDocument()
  await user.click(screen.getByRole("row", { name: /backup/ }))
  await waitFor(() => {
    expect(screen.queryByText("old.jpg")).not.toBeInTheDocument()
  })
  expect(screen.getByRole("row", { name: /backup/ })).toHaveAttribute("aria-selected", "true")
})

test("Scan is enabled again when the scan request throws", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") return emptyScansList()
      if (url.endsWith("/api/pick-folder") && init?.method === "POST") return json({ path: "/photos" })
      if (url.endsWith("/api/scans") && init?.method === "POST") throw new Error("offline")
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(screen.getByRole("button", { name: "Choose folder" }))
  await waitFor(() => {
    expect(screen.getByRole("button", { name: "Scan" })).toBeEnabled()
  })
})

test("a reload does not choose a stored folder or start a scan", async () => {
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    if (url.endsWith("/api/scans") && init?.method !== "POST") return emptyScansList()
    if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
    return new Response("missing", { status: 404 })
  })
  vi.stubGlobal("fetch", fetchMock)

  renderAt()
  expect(await screen.findByText("No folder selected")).toBeInTheDocument()
  expect(screen.getByRole("button", { name: "Scan" })).toBeDisabled()
  expect(fetchMock.mock.calls.some((call) => String(call[0]).includes("/api/scans") && call[1]?.method === "POST")).toBe(
    false,
  )
})

test("the url keeps the open scan, folder, group, and file", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") {
        return json({ scans: [{ id: 9, folderName: "Saved", finishedAtMs: 0 }] })
      }
      if (url.endsWith("/api/scans/9/folders")) return json(folders)
      if (url.endsWith("/api/folders/1/files")) return json([photoListFile])
      if (url.endsWith("/api/groups/3")) return json(openGroup)
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await user.click(await screen.findByRole("button", { name: /Saved/ }))
  expect(await screen.findByRole("row", { name: /january/ })).toBeInTheDocument()
  expect(screen.getByTestId("location").textContent).toBe("/scans/9")
  await user.click(screen.getByRole("row", { name: /january/ }))
  expect(screen.getByTestId("location").textContent).toBe("/scans/9?folder=1")
  await user.click(await screen.findByRole("option", { name: /photo\.jpg/ }))
  expect(screen.getByTestId("location").textContent).toBe("/scans/9?folder=1&group=3")
  await user.click(await screen.findByRole("button", { name: "Open january/one.jpg" }))
  expect(screen.getByTestId("location").textContent).toBe("/scans/9?folder=1&group=3&file=1")
  expect(screen.getByRole("dialog")).toBeInTheDocument()
})

test("a review url restores the folder, group, and open file", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/scans") && init?.method !== "POST") {
        return json({ scans: [{ id: 9, folderName: "Saved", finishedAtMs: 0 }] })
      }
      if (url.endsWith("/api/scans/9/folders")) return json(folders)
      if (url.endsWith("/api/folders/1/files")) return json([photoListFile])
      if (url.endsWith("/api/groups/3")) return json(openGroup)
      return new Response("missing", { status: 404 })
    }),
  )

  renderAt("/scans/9?folder=1&group=3&file=1")
  expect(screen.getByTestId("location").textContent).toBe("/scans/9?folder=1&group=3&file=1")
  expect(await screen.findByRole("dialog")).toBeInTheDocument()
  const folderRegion = screen.getByRole("region", { name: "Folders", hidden: true })
  expect(within(folderRegion).getByRole("row", { name: /january/, hidden: true })).toHaveAttribute("aria-selected", "true")
  expect(screen.getByRole("option", { name: /photo\.jpg/, hidden: true })).toBeInTheDocument()
})

function reviewFetch(
  handler: (url: string, init?: RequestInit) => Response | Promise<Response> | undefined,
) {
  return vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    if (url.endsWith("/api/scans") && init?.method !== "POST") {
      return json({ scans: [{ id: 9, folderName: "Saved", finishedAtMs: 0, root: "/saved" }] })
    }
    if (url.endsWith("/api/scans/9/folders")) return json(folders)
    const extra = await handler(url, init)
    if (extra) return extra
    return new Response("missing", { status: 404 })
  })
}

async function openJanuary(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: /Saved/ }))
  await user.click(await screen.findByRole("row", { name: /january/ }))
}

test("a folder lists one group tile and one green file, then deletes only that folder's members", async () => {
  const fetchMock = reviewFetch((url, init) => {
    if (url.endsWith("/api/folders/1/files") || url.endsWith("/api/folders/2/files")) return json(folderOneFiles)
    if (url.endsWith("/api/groups/3")) {
      return json({
        ...openGroup,
        members: [
          ...openGroup.members,
          {
            id: otherFolderMemberId,
            relativePath: "backup/other.jpg",
            size: 10,
            percent: 100,
            kind: "exact",
            checked: true,
            resolved: false,
            bar: null,
            contentCreated: null,
          },
        ],
      })
    }
    if (init?.method === "POST" && /\/api\/members\/\d+\/checked$/.test(url)) {
      return new Response(null, { status: 204 })
    }
    if (init?.method === "POST" && url.endsWith("/api/groups/3/trash")) {
      return json({ trashed: [1, 2], errors: [] })
    }
    return undefined
  })
  vi.stubGlobal("fetch", fetchMock)

  const user = userEvent.setup()
  const ui = (
    <MemoryRouter initialEntries={["/"]}>
      <LocationProbe />
      <AppRoutes />
    </MemoryRouter>
  )
  const view = mountApp(ui)
  await openJanuary(user)

  const groupTile = await screen.findByRole("option", { name: /a\.jpg/ })
  expect(screen.getAllByRole("option", { name: /a\.jpg/ })).toHaveLength(1)
  expect(groupTile).toBeInTheDocument()
  const looseTile = screen.getByRole("option", { name: /c\.jpg/ })
  expect(looseTile.querySelector(".bg-emerald-50")).toBeTruthy()

  await user.click(looseTile)
  expect(screen.getByTestId("location").textContent).toContain("path=january%2Fc.jpg")
  expect(await screen.findByText("1 files")).toBeInTheDocument()
  expect(screen.queryAllByText("Loading copies")).toHaveLength(0)
  expect(screen.getByRole("button", { name: "Open january/c.jpg" }).querySelector("img")).toHaveAttribute(
    "src",
    "/api/folders/1/file/thumb?path=january%2Fc.jpg",
  )
  await user.click(screen.getByRole("button", { name: "Open january/c.jpg" }))
  expect(screen.getByRole("dialog").querySelector("[data-current] img")).toHaveAttribute(
    "src",
    "/api/folders/1/file/preview?path=january%2Fc.jpg",
  )
  await user.click(screen.getByRole("button", { name: "Close" }))

  expect(fetchMock.mock.calls.some((call) => String(call[0]).includes("/trash"))).toBe(false)
  await user.click(screen.getByRole("checkbox", { name: "Select a.jpg" }))
  await user.click(screen.getByRole("button", { name: "Delete" }))
  expect(fetchMock.mock.calls.some((call) => String(call[0]).includes("/trash"))).toBe(false)
  await user.click(screen.getByRole("button", { name: "Move to Trash" }))

  const checkedCalls = fetchMock.mock.calls.filter(
    (call) => call[1]?.method === "POST" && /\/api\/members\/\d+\/checked$/.test(String(call[0])),
  )
  expect(
    checkedCalls.map((call) => [String(call[0]), JSON.parse(String(call[1]?.body))]),
  ).toEqual([
    ["/api/members/1/checked", { checked: true }],
    ["/api/members/2/checked", { checked: true }],
  ])
  expect(checkedCalls.some((call) => String(call[0]).includes(`/members/${otherFolderMemberId}/`))).toBe(false)

  const trashCall = fetchMock.mock.calls.find(
    (call) => String(call[0]).endsWith("/api/groups/3/trash") && call[1]?.method === "POST",
  )
  expect(trashCall).toBeDefined()
  const trashIndex = fetchMock.mock.calls.indexOf(trashCall!)
  expect(fetchMock.mock.calls.indexOf(checkedCalls[0]!)).toBeLessThan(trashIndex)
  expect(fetchMock.mock.calls.indexOf(checkedCalls[1]!)).toBeLessThan(trashIndex)
  const body = JSON.parse(trashCall![1]!.body as string) as { memberIds: number[] }
  expect(body.memberIds).toContain(1)
  expect(body.memberIds).not.toContain(otherFolderMemberId)
  expect(body.memberIds).toEqual([1, 2])

  expect(screen.getByRole("checkbox", { name: "Select a.jpg" })).not.toBeChecked()
  expect(screen.getByRole("button", { name: "Delete" })).toBeDisabled()
  view.rerender(ui)
  expect(screen.getByRole("checkbox", { name: "Select a.jpg" })).not.toBeChecked()
  await user.click(screen.getByRole("row", { name: /backup/ }))
  expect(await screen.findByRole("checkbox", { name: "Select a.jpg" })).not.toBeChecked()
})

test("a checked loose file is trashed by its path", async () => {
  const fetchMock = reviewFetch((url, init) => {
    if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
    if (init?.method === "POST" && url.endsWith("/api/folders/1/trash")) {
      return json({ trashed: ["january/c.jpg"], errors: [] })
    }
    return undefined
  })
  vi.stubGlobal("fetch", fetchMock)

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await screen.findByRole("option", { name: /c\.jpg/ })
  await user.click(screen.getByRole("checkbox", { name: "Select c.jpg" }))
  await user.click(screen.getByRole("button", { name: "Delete" }))
  await user.click(screen.getByRole("button", { name: "Move to Trash" }))

  const trashCall = fetchMock.mock.calls.find(
    (call) => String(call[0]).endsWith("/api/folders/1/trash") && call[1]?.method === "POST",
  )
  expect(trashCall).toBeDefined()
  expect(JSON.parse(trashCall![1]!.body as string)).toEqual({ paths: ["january/c.jpg"] })
  expect(screen.getByRole("checkbox", { name: "Select c.jpg" })).not.toBeChecked()
  expect(screen.getByRole("button", { name: "Delete" })).toBeDisabled()
})

test("a failed file trash shows the error and leaves the file listed", async () => {
  const fetchMock = reviewFetch((url, init) => {
    if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
    if (init?.method === "POST" && url.endsWith("/api/folders/1/trash")) {
      return json({ trashed: [], errors: [{ path: "january/c.jpg", message: "busy" }] })
    }
    return undefined
  })
  vi.stubGlobal("fetch", fetchMock)

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("checkbox", { name: "Select c.jpg" }))
  await user.click(screen.getByRole("button", { name: "Delete" }))
  await user.click(screen.getByRole("button", { name: "Move to Trash" }))
  expect(await screen.findByRole("alert")).toHaveTextContent("busy")
  expect(screen.getByRole("option", { name: /c\.jpg/ })).toBeInTheDocument()
  expect(screen.getByRole("checkbox", { name: "Select c.jpg" })).toBeChecked()
  expect(screen.getByRole("button", { name: "Delete" })).toBeEnabled()
})

test("Delete selected on an open loose file trashes that path", async () => {
  const fetchMock = reviewFetch((url, init) => {
    if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
    if (init?.method === "POST" && url.endsWith("/api/folders/1/trash")) {
      return json({ trashed: ["january/c.jpg"], errors: [] })
    }
    return undefined
  })
  vi.stubGlobal("fetch", fetchMock)

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /c\.jpg/ }))
  await screen.findByText("1 files")
  await user.click(screen.getByRole("checkbox", { name: "january/c.jpg" }))
  await user.click(screen.getByRole("button", { name: "Delete selected" }))
  await user.click(screen.getByRole("button", { name: "Move to Trash" }))

  const trashCall = fetchMock.mock.calls.find(
    (call) => String(call[0]).endsWith("/api/folders/1/trash") && call[1]?.method === "POST",
  )
  expect(trashCall).toBeDefined()
  expect(JSON.parse(trashCall![1]!.body as string)).toEqual({ paths: ["january/c.jpg"] })
})

test("the copies column shows Loading copies until the group request fails", async () => {
  let rejectGroup: (reason?: unknown) => void = () => {}
  const groupResponse = new Promise<Response>((_, reject) => {
    rejectGroup = reject
  })
  vi.stubGlobal(
    "fetch",
    reviewFetch((url) => {
      if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
      if (url.endsWith("/api/groups/3")) return groupResponse
      return undefined
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /a\.jpg/ }))
  expect(screen.getAllByText("Loading copies").length).toBeGreaterThan(0)

  await act(async () => {
    rejectGroup(new Error("offline"))
    await groupResponse.catch(() => {})
  })
  await waitFor(() => {
    expect(screen.queryAllByText("Loading copies")).toHaveLength(0)
  })
  expect(screen.getByRole("alert")).toHaveTextContent("Could not load copies")
})

test("an older group response does not replace the open loose file", async () => {
  let releaseGroup: (response: Response) => void = () => {}
  const groupResponse = new Promise<Response>((resolve) => {
    releaseGroup = resolve
  })
  vi.stubGlobal(
    "fetch",
    reviewFetch((url) => {
      if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
      if (url.endsWith("/api/groups/3")) return groupResponse
      return undefined
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /a\.jpg/ }))
  expect(screen.getAllByText("Loading copies").length).toBeGreaterThan(0)
  await user.click(screen.getByRole("option", { name: /c\.jpg/ }))
  expect(screen.getByTestId("location").textContent).toContain("path=january%2Fc.jpg")
  expect(await screen.findByText("1 files")).toBeInTheDocument()

  await act(async () => {
    releaseGroup(json(openGroup))
    await groupResponse
  })
  expect(screen.queryByText("backup/two.jpg")).not.toBeInTheDocument()
  expect(screen.getByText("1 files")).toBeInTheDocument()
  expect(screen.getByText("january/c.jpg")).toBeInTheDocument()
})

test("opening the current group's thumbnail shows the viewer and keeps the copies", async () => {
  vi.stubGlobal(
    "fetch",
    reviewFetch((url) => {
      if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
      if (url.endsWith("/api/groups/3")) return json(openGroup)
      return undefined
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /a\.jpg/ }))
  expect(await screen.findByText("2 files")).toBeInTheDocument()

  await user.click(screen.getByRole("button", { name: "Open a.jpg" }))

  expect(screen.getByRole("dialog")).toBeInTheDocument()
  expect(screen.getByTestId("location").textContent).toBe("/scans/9?folder=1&group=3&file=1")
  const region = screen.getByRole("region", { name: "Group", hidden: true })
  const status = within(region).getByRole("heading", { name: "Copies", hidden: true }).parentElement
  expect(status).toHaveTextContent("2 files")
  expect(status).not.toHaveTextContent("Loading copies")
  expect(within(region).getByRole("list", { name: "Copies", hidden: true })).toHaveTextContent("january/one.jpg")
})

test("opening a group after a failed load does not stick the loader", async () => {
  vi.stubGlobal(
    "fetch",
    reviewFetch((url) => {
      if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
      if (url.endsWith("/api/groups/3")) return new Response("no", { status: 500 })
      return undefined
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /a\.jpg/ }))
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not load copies")

  await user.click(screen.getByRole("button", { name: "Open a.jpg" }))

  expect(screen.queryAllByText("Loading copies")).toHaveLength(0)
  expect(screen.getByRole("alert")).toHaveTextContent("Could not load copies")
})

test("checking or renaming a loose copy does not post a member update", async () => {
  const fetchMock = reviewFetch((url) => {
    if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
    return undefined
  })
  vi.stubGlobal("fetch", fetchMock)

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /c\.jpg/ }))
  await screen.findByText("1 files")
  await user.click(screen.getByRole("checkbox", { name: "january/c.jpg" }))
  await user.click(screen.getByRole("button", { name: "Change name" }))
  await user.click(screen.getByRole("button", { name: "Rename" }))

  const memberPost = fetchMock.mock.calls.find((call) => String(call[0]).includes("/api/members/0"))
  expect(memberPost).toBeUndefined()
})

test("opening the current loose file's thumbnail keeps the copy and opens the viewer", async () => {
  vi.stubGlobal(
    "fetch",
    reviewFetch((url) => {
      if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
      return undefined
    }),
  )

  const user = userEvent.setup()
  renderAt()
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /c\.jpg/ }))
  expect(await screen.findByText("1 files")).toBeInTheDocument()

  await user.click(screen.getByRole("button", { name: "Open c.jpg" }))

  expect(screen.getByRole("dialog")).toBeInTheDocument()
  expect(screen.queryAllByText("Loading copies")).toHaveLength(0)
  expect(screen.getByText("1 files")).toBeInTheDocument()
})

test("navigating back to the folder clears the copies and the loader", async () => {
  vi.stubGlobal(
    "fetch",
    reviewFetch((url) => {
      if (url.endsWith("/api/folders/1/files")) return json(folderOneFiles)
      if (url.endsWith("/api/groups/3")) return json(openGroup)
      return undefined
    }),
  )

  const user = userEvent.setup()
  mountApp(
    <MemoryRouter initialEntries={["/"]}>
      <HistoryBack />
      <LocationProbe />
      <AppRoutes />
    </MemoryRouter>,
  )
  await openJanuary(user)
  await user.click(await screen.findByRole("option", { name: /a\.jpg/ }))
  expect(await screen.findByText("january/one.jpg")).toBeInTheDocument()

  await user.click(screen.getByRole("button", { name: "History back" }))

  expect(screen.getByTestId("location").textContent).toBe("/scans/9?folder=1")
  expect(screen.queryByText("january/one.jpg")).not.toBeInTheDocument()
  expect(screen.queryByText("backup/two.jpg")).not.toBeInTheDocument()
  expect(screen.queryAllByText("Loading copies")).toHaveLength(0)
  expect(screen.getByText("Pick a group")).toBeInTheDocument()
})

const progress = {
  filesSeen: 2,
  filesHashed: 2,
  photosCompared: 0,
  skipped: 0,
  stage: "thumbnails",
  stageDone: 2,
  stageTotal: 2,
  stopped: false,
  finished: true,
}

const finishedProgress = { ...progress, scanId: 7 }

function json(body: unknown) {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { "Content-Type": "application/json" },
  })
}

const openGroup = {
  groupId: 3,
  previewMemberId: 1,
  members: [
    {
      id: 1,
      relativePath: "january/one.jpg",
      size: 1000,
      percent: 100,
      kind: "exact",
      checked: false,
      resolved: false,
      bar: null,
    },
    {
      id: 2,
      relativePath: "backup/two.jpg",
      size: 2500,
      percent: 100,
      kind: "exact",
      checked: true,
      resolved: false,
      bar: null,
    },
  ],
}

const queuedResponses: string[] = []
let releaseQueued: (() => void) | null = null

const fetchMock = Object.assign(
  vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input)
    if (init?.method === "POST" && url.endsWith("/trash")) {
      const body = queuedResponses.shift()
      if (body !== undefined) {
        return new Promise<Response>((resolve) => {
          releaseQueued = () =>
            resolve(
              new Response(body, {
                status: 200,
                headers: { "Content-Type": "application/json" },
              }),
            )
        })
      }
      return json({ trashed: [], errors: [] })
    }
    if (url.endsWith("/api/scans") && init?.method !== "POST") return emptyScansList()
    if (url.endsWith("/api/pick-folder") && init?.method === "POST") return json({ path: "/photos" })
    if (url.endsWith("/api/scans") && init?.method === "POST") return json({ runId: 7 })
    if (url.endsWith("/api/runs/7")) return json(finishedProgress)
    if (url.endsWith("/api/scans/7/folders")) {
      return json([{ id: 1, parentId: null, name: "january", directDuplicateFiles: 1, directFileCount: 2, tag: null }])
    }
    if (url.endsWith("/api/folders/1/files")) return json([photoListFile])
    if (url.endsWith("/api/groups/3")) return json(openGroup)
    if (url.endsWith("/checked")) return new Response(null, { status: 204 })
    return new Response("missing", { status: 404 })
  }),
  {
    mockResponseOnce(body: string) {
      queuedResponses.push(body)
    },
  },
)

describe("open group", () => {
  let user = userEvent.setup()
  let view: ReturnType<typeof mountApp>

  afterEach(async () => {
    await act(async () => {
      releaseQueued?.()
      releaseQueued = null
      await new Promise((resolve) => setTimeout(resolve, 0))
    })
  })

  beforeEach(async () => {
    queuedResponses.length = 0
    releaseQueued = null
    fetchMock.mockClear()
    vi.stubGlobal("fetch", fetchMock)
    user = userEvent.setup()
    view = renderAt()
    await user.click(screen.getByRole("button", { name: "Choose folder" }))
    await user.click(await screen.findByRole("row", { name: /january/ }))
    await user.click(await screen.findByRole("option", { name: /photo\.jpg/ }))
    expect(await screen.findByRole("button", { name: "Delete selected" })).toBeEnabled()
  })

  function render() {
    view.rerender(
      <MemoryRouter initialEntries={["/"]}>
        <LocationProbe />
        <AppRoutes />
      </MemoryRouter>,
    )
  }

  test("confirming delete posts only the checked member ids", async () => {
    fetchMock.mockResponseOnce(JSON.stringify({ trashed: [2], errors: [] }))
    render()
    // fixture group is already loaded, member 2 is checked, member 1 is not
    await user.click(screen.getByRole("button", { name: "Delete selected" }))
    await user.click(screen.getByRole("button", { name: "Move to Trash" }))
    const raw = fetchMock.mock.calls.at(-1)?.[1]?.body
    if (typeof raw !== "string") throw new Error("expected a string body")
    const body = JSON.parse(raw)
    expect(body.memberIds).toEqual([2])
  })
})