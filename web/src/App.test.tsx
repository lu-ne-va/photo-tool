import { act, cleanup, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, test, vi } from "vitest"
import App from "./App"

const folders = [
  { id: 1, parentId: null, name: "january", directDuplicateFiles: 1, tag: null },
  { id: 2, parentId: null, name: "backup", directDuplicateFiles: 1, tag: null },
]

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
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
      if (url.endsWith("/api/settings")) return json({ lastRoot: "/photos" })
      if (url.endsWith("/api/scans") && init?.method === "POST") return json({ scopeId: 7 })
      if (url.endsWith("/api/scans/7")) return json(progress)
      if (url.endsWith("/api/scopes/7/folders")) return json(folders)
      if (url.endsWith("/api/folders/1/groups")) return januaryGroups
      if (url.endsWith("/api/folders/2/groups")) {
        return json([group(20, "backup.jpg")])
      }
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByRole("button", { name: /january/ }))
  await user.click(screen.getByRole("button", { name: /backup/ }))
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
      if (url.endsWith("/api/settings")) return json({ lastRoot: "/photos" })
      if (url.endsWith("/api/scans") && init?.method === "POST") return json({ scopeId: 7 })
      if (url.endsWith("/api/scans/7")) return json(progress)
      if (url.endsWith("/api/scopes/7/folders")) return json(folders)
      if (url.endsWith("/api/folders/1/groups")) return json([group(10, "old.jpg")])
      if (url.endsWith("/api/folders/2/groups")) return new Response("no", { status: 500 })
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByRole("button", { name: /january/ }))
  expect(await screen.findByText("old.jpg")).toBeInTheDocument()
  await user.click(screen.getByRole("button", { name: /backup/ }))
  await waitFor(() => {
    expect(screen.queryByText("old.jpg")).not.toBeInTheDocument()
  })
  expect(screen.getByRole("button", { name: /backup/ })).toHaveAttribute("aria-pressed", "true")
})

test("Scan is enabled again when the scan request throws", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input)
      if (url.endsWith("/api/settings")) return json({ lastRoot: null })
      if (url.endsWith("/api/scans") && init?.method === "POST") throw new Error("offline")
      return new Response("missing", { status: 404 })
    }),
  )

  const user = userEvent.setup()
  render(<App />)
  await user.type(await screen.findByRole("textbox", { name: "Folder" }), "/photos")
  await user.click(screen.getByRole("button", { name: "Scan" }))
  await waitFor(() => {
    expect(screen.getByRole("button", { name: "Scan" })).toBeEnabled()
  })
})

test("a rejected settings request leaves the folder form up", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => {
      throw new Error("offline")
    }),
  )

  render(<App />)
  expect(await screen.findByRole("textbox", { name: "Folder" })).toBeInTheDocument()
  expect(screen.getByRole("button", { name: "Scan" })).toBeDisabled()
})

const progress = {
  filesSeen: 2,
  filesHashed: 2,
  photosCompared: 0,
  skipped: 0,
  stopped: false,
}

function group(groupId: number, fileName: string) {
  return { groupId, fileName, filesFromFolder: 1, copyCount: 2, thumbMemberId: groupId }
}

function json(body: unknown) {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { "Content-Type": "application/json" },
  })
}
