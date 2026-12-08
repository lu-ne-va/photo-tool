import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, test, vi } from "vitest"
import { FolderTree } from "./FolderTree"

test("shows the direct counter and Clear versus Resolved", () => {
  const folders = [
    { id: 1, parentId: null, name: "2019", directDuplicateFiles: 0, directFileCount: 0, tag: null },
    { id: 2, parentId: 1, name: "january", directDuplicateFiles: 1, directFileCount: 12, tag: null },
    { id: 3, parentId: 1, name: "february", directDuplicateFiles: 0, directFileCount: 3, tag: "clear" },
    { id: 4, parentId: null, name: "backup", directDuplicateFiles: 1, directFileCount: 4, tag: "resolved" },
  ]
  render(<FolderTree folders={folders} selectedId={2} onSelect={() => {}} />)
  const row = (name: string) => screen.getByRole("row", { name })
  expect(row("january")).toHaveTextContent("1/12")
  expect(row("2019")).toHaveTextContent("0/0")
  expect(row("february")).toHaveTextContent("0/3")
  expect(within(row("february")).getByRole("button", { name: "Clear" })).toBeInTheDocument()
  expect(within(row("backup")).getByRole("button", { name: "Resolved" })).toBeInTheDocument()
  expect(within(row("january")).queryByRole("button", { name: "Clear" })).not.toBeInTheDocument()
})

test("arrow down selects the next folder and highlights it", async () => {
  const onSelect = vi.fn()
  const user = userEvent.setup()
  const folders = [
    { id: 1, parentId: null, name: "2019", directDuplicateFiles: 0, directFileCount: 0, tag: null },
    { id: 2, parentId: 1, name: "january", directDuplicateFiles: 1, directFileCount: 12, tag: null },
    { id: 4, parentId: null, name: "backup", directDuplicateFiles: 1, directFileCount: 4, tag: null },
  ]
  render(<FolderTree folders={folders} selectedId={1} onSelect={onSelect} />)
  await user.tab()
  await user.keyboard("{ArrowDown}")
  expect(onSelect).toHaveBeenCalledWith(2)
  expect(screen.getByRole("row", { name: "january" }).querySelector(".bg-accent")).toBeTruthy()
})
