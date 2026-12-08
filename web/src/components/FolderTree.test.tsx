import { render, screen } from "@testing-library/react"
import { expect, test } from "vitest"
import { FolderTree } from "./FolderTree"

test("shows the direct counter and Clear versus Resolved", () => {
  const folders = [
    { id: 1, parentId: null, name: "2019", directDuplicateFiles: 0, tag: null },
    { id: 2, parentId: 1, name: "january", directDuplicateFiles: 2, tag: null },
    { id: 3, parentId: 1, name: "february", directDuplicateFiles: 0, tag: "clear" },
    { id: 4, parentId: null, name: "backup", directDuplicateFiles: 1, tag: "resolved" },
  ]
  render(<FolderTree folders={folders} selectedId={2} onSelect={() => {}} />)
  expect(screen.getByText("january").parentElement).toHaveTextContent("2")
  expect(screen.getByText("february").parentElement).toHaveTextContent("Clear")
  expect(screen.getByText("backup").parentElement).toHaveTextContent("Resolved")
})
