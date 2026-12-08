import { render, screen } from "@testing-library/react"
import { expect, test } from "vitest"
import { FolderTree } from "./FolderTree"

test("shows the direct counter and Clear versus Resolved", () => {
  const folders = [
    { id: 1, parentId: null, name: "2019", directDuplicateFiles: 0, directFileCount: 0, tag: null },
    { id: 2, parentId: 1, name: "january", directDuplicateFiles: 1, directFileCount: 12, tag: null },
    { id: 3, parentId: 1, name: "february", directDuplicateFiles: 0, directFileCount: 3, tag: "clear" },
    { id: 4, parentId: null, name: "backup", directDuplicateFiles: 1, directFileCount: 4, tag: "resolved" },
  ]
  render(<FolderTree folders={folders} selectedId={2} onSelect={() => {}} />)
  expect(screen.getByText("january").parentElement).toHaveTextContent("1/12")
  expect(screen.getByText("2019").parentElement).toHaveTextContent("0/0")
  expect(screen.getByText("february").parentElement).toHaveTextContent("0/3")
  expect(screen.getByText("february").parentElement).toHaveTextContent("Clear")
  expect(screen.getByText("backup").parentElement).toHaveTextContent("Resolved")
})
