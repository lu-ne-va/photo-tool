import { act, cleanup, render as mountApp, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { MemoryRouter, useLocation } from "react-router"
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest"
import { AppRoutes } from "./routes"

function LocationProbe() {
  const location = useLocation()
  return <div data-testid="location">{`${location.pathname}${location.search}`}</div>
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
      if (url.endsWith("/api/folders/1/groups")) return januaryGroups
      if (url.endsWith("/api/folders/2/groups")) {
        return json([group(20, "backup.jpg")])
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
    releaseJanuary(json([group(10, "old.jpg")]))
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
      if (url.endsWith("/api/folders/1/groups")) return json([group(10, "old.jpg")])
      if (url.endsWith("/api/folders/2/groups")) return new Response("no", { status: 500 })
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
      if (url.endsWith("/api/folders/1/groups")) {
        return json([{ groupId: 3, fileName: "photo.jpg", filesFromFolder: 1, copyCount: 2, thumbMemberId: 1 }])
      }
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
  await user.click(screen.getByRole("button", { name: "Open january/one.jpg" }))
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
      if (url.endsWith("/api/folders/1/groups")) {
        return json([{ groupId: 3, fileName: "photo.jpg", filesFromFolder: 1, copyCount: 2, thumbMemberId: 1 }])
      }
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

function group(groupId: number, fileName: string) {
  return { groupId, fileName, filesFromFolder: 1, copyCount: 2, thumbMemberId: groupId }
}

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
    if (url.endsWith("/api/folders/1/groups")) {
      return json([{ groupId: 3, fileName: "photo.jpg", filesFromFolder: 1, copyCount: 2, thumbMemberId: 1 }])
    }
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