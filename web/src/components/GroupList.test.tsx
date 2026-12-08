import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, test, vi } from "vitest"
import { GroupList } from "./GroupList"

test("one row names the group and how many files from the folder are in it", () => {
  render(
    <GroupList
      rows={[{
        kind: "group",
        id: "group:3",
        groupId: 3,
        name: "photo.jpg",
        relativePath: "photo.jpg",
        filesFromFolder: 2,
        copyCount: 4,
        contentCreated: null,
        memberIds: [1],
      }]}
      selectedId="group:3"
      sort="name-asc"
      onSort={() => {}}
      checkedIds={new Set()}
      onChecked={() => {}}
      onSelect={() => {}}
      onOpenFile={() => {}}
      onDelete={() => {}}
      deleteDisabled
      onResolve={() => {}}
    />,
  )
  expect(screen.getByText("photo.jpg")).toBeInTheDocument()
  expect(screen.getByText("2 in this folder · 4 copies")).toBeInTheDocument()
})

test("a loose file is green and its checkbox does not open it", async () => {
  const onSelect = vi.fn()
  const onChecked = vi.fn()
  const user = userEvent.setup()
  render(
    <GroupList
      rows={[{ kind: "file", id: "file:trip/c.jpg", name: "c.jpg", relativePath: "trip/c.jpg", contentCreated: null }]}
      selectedId={null}
      sort="name-asc"
      onSort={() => {}}
      checkedIds={new Set()}
      onChecked={onChecked}
      onSelect={onSelect}
      onOpenFile={() => {}}
      onDelete={() => {}}
      deleteDisabled
      onResolve={() => {}}
    />,
  )
  expect(screen.getByRole("option", { name: /c\.jpg/ }).className).toMatch(/bg-emerald-50/)
  await user.click(screen.getByRole("checkbox", { name: "Select c.jpg" }))
  expect(onChecked).toHaveBeenCalledWith("file:trip/c.jpg", true)
  expect(onSelect).not.toHaveBeenCalled()
  expect(screen.getByRole("button", { name: "Delete" })).toBeDisabled()
})
