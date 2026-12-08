import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, test, vi } from "vitest"
import { GroupDetail, type GroupDetailData } from "./GroupDetail"

const created = "2023-11-06T21:19:13+00:00"

const detail: GroupDetailData = {
  groupId: 3,
  previewMemberId: 1,
  members: [
    { id: 1, relativePath: "2019/january/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: false, resolved: false, bar: 0, contentCreated: created },
    { id: 2, relativePath: "backup/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: false, resolved: true, bar: null, contentCreated: null },
    { id: 3, relativePath: "2019/january/photo-2.jpg", size: 3100000, percent: 92, kind: "similar", checked: false, resolved: false, bar: 0, contentCreated: null },
  ],
}

test("same bar and green resolved path follow the member fields", () => {
  render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} />)
  expect(screen.getByText("2019/january/photo.jpg").closest("[data-bar]")?.getAttribute("data-bar")).toBe("0")
  expect(screen.getByText("2019/january/photo-2.jpg").closest("[data-bar]")?.getAttribute("data-bar")).toBe("0")
  expect(screen.getByText("backup/photo.jpg").closest("[data-bar]")).toBeNull()
  expect(screen.getByText("backup/photo.jpg").className).toMatch(/resolved/)
  expect(screen.getAllByRole("checkbox")).toHaveLength(3)
  expect(screen.getByRole("button", { name: "Delete selected" })).toBeDisabled()
  expect(screen.queryByText("Generated")).not.toBeInTheDocument()
  expect(
    screen.getByText(
      new Intl.DateTimeFormat("en-US", {
        month: "short",
        day: "numeric",
        year: "numeric",
        hour: "numeric",
        minute: "2-digit",
      }).format(new Date(created)),
    ),
  ).toBeInTheDocument()
})

test("clicking a thumbnail opens that copy, and the row checkbox does not", async () => {
  const onToggle = vi.fn()
  const user = userEvent.setup()
  render(<GroupDetail detail={detail} onToggle={onToggle} onDelete={() => {}} />)
  await user.click(screen.getByRole("checkbox", { name: "2019/january/photo.jpg" }))
  expect(onToggle).toHaveBeenCalledWith(1, true)
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
  await user.click(screen.getByRole("button", { name: "Open 2019/january/photo.jpg" }))
  const dialog = screen.getByRole("dialog")
  expect(dialog.querySelector("img")).toHaveAttribute("src", "/api/members/1/preview")
  expect(within(dialog).getByText("1 of 3")).toBeInTheDocument()
  expect(within(dialog).queryByText("Generated")).not.toBeInTheDocument()
  expect(screen.getByRole("button", { name: "Delete selected", hidden: true })).toBeInTheDocument()
})

test("a generated thumbnail is tagged in the list and in the dialog", async () => {
  const user = userEvent.setup()
  const withHeic: GroupDetailData = {
    ...detail,
    members: [
      ...detail.members,
      { id: 4, relativePath: "raw/photo.heic", size: 3100000, percent: 80, kind: "similar", checked: false, resolved: false, bar: null, contentCreated: null },
    ],
  }
  render(<GroupDetail detail={withHeic} onToggle={() => {}} onDelete={() => {}} />)
  expect(screen.getAllByText("Generated")).toHaveLength(1)
  const tag = screen.getByText("Generated")
  expect(tag.className).toMatch(/top-0/)
  expect(tag.className).toMatch(/left-0/)
  await user.click(screen.getByRole("button", { name: "Open raw/photo.heic" }))
  const dialog = screen.getByRole("dialog")
  expect(dialog.querySelector("img")).toHaveAttribute("src", "/api/members/4/thumb")
  expect(within(dialog).getByText("Generated")).toBeInTheDocument()
  expect(within(dialog).getByText("4 of 4")).toBeInTheDocument()
})

test("the dialog checkbox shows the same mark as the row", async () => {
  const user = userEvent.setup()
  const { rerender } = render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} />)
  await user.click(screen.getByRole("button", { name: "Open 2019/january/photo.jpg" }))
  const checked: GroupDetailData = {
    ...detail,
    members: detail.members.map((member) => member.id === 1 ? { ...member, checked: true } : member),
  }
  rerender(<GroupDetail detail={checked} onToggle={() => {}} onDelete={() => {}} />)
  const boxes = screen.getAllByRole("checkbox", { name: "2019/january/photo.jpg", hidden: true })
  expect(boxes).toHaveLength(2)
  for (const box of boxes) expect(box).toBeChecked()
})

test("the open dialog closes when that copy leaves the list", async () => {
  const user = userEvent.setup()
  const { rerender } = render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} />)
  await user.click(screen.getByRole("button", { name: "Open backup/photo.jpg" }))
  const dialog = screen.getByRole("dialog")
  expect(within(dialog).getByText("backup/photo.jpg").className).toMatch(/resolved/)
  expect(within(dialog).getByText("Resolved")).toBeInTheDocument()
  rerender(
    <GroupDetail
      detail={{ ...detail, members: detail.members.filter((member) => member.id !== 2) }}
      onToggle={() => {}}
      onDelete={() => {}}
    />,
  )
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
})