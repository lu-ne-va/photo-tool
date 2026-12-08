import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { expect, test, vi } from "vitest"
import { nameDate } from "../fileName"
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
  render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} onRename={() => Promise.resolve()} />)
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
  render(<GroupDetail detail={detail} onToggle={onToggle} onDelete={() => {}} onRename={() => Promise.resolve()} />)
  await user.click(screen.getByRole("checkbox", { name: "2019/january/photo.jpg" }))
  expect(onToggle).toHaveBeenCalledWith(1, true)
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
  await user.click(screen.getByText("2019/january/photo.jpg"))
  const dialog = screen.getByRole("dialog")
  expect(dialog.querySelector("[data-current] img")).toHaveAttribute("src", "/api/members/1/preview")
  expect(within(dialog).getByText("photo.jpg")).toBeInTheDocument()
  expect(within(dialog).queryByText(/of \d/)).not.toBeInTheDocument()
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
  render(<GroupDetail detail={withHeic} onToggle={() => {}} onDelete={() => {}} onRename={() => Promise.resolve()} />)
  expect(screen.getAllByText("Generated")).toHaveLength(1)
  const tag = screen.getByText("Generated")
  expect(tag.className).toMatch(/top-0/)
  expect(tag.className).toMatch(/left-0/)
  await user.click(screen.getByRole("button", { name: "Open raw/photo.heic" }))
  const dialog = screen.getByRole("dialog")
  expect(dialog.querySelector("[data-current] img")).toHaveAttribute("src", "/api/members/4/thumb")
  expect(within(dialog).getByText("Generated")).toBeInTheDocument()
  expect(within(dialog).getByText("photo.heic")).toBeInTheDocument()
})

test("the dialog checkbox shows the same mark as the row", async () => {
  const user = userEvent.setup()
  const { rerender } = render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} onRename={() => Promise.resolve()} />)
  await user.click(screen.getByRole("button", { name: "Open 2019/january/photo.jpg" }))
  const checked: GroupDetailData = {
    ...detail,
    members: detail.members.map((member) => member.id === 1 ? { ...member, checked: true } : member),
  }
  rerender(<GroupDetail detail={checked} onToggle={() => {}} onDelete={() => {}} onRename={() => Promise.resolve()} />)
  const boxes = screen.getAllByRole("checkbox", { name: "2019/january/photo.jpg", hidden: true })
  expect(boxes).toHaveLength(2)
  for (const box of boxes) expect(box).toBeChecked()
})

test("the open dialog closes when that copy leaves the list", async () => {
  const user = userEvent.setup()
  const { rerender } = render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} onRename={() => Promise.resolve()} />)
  await user.click(screen.getByRole("button", { name: "Open backup/photo.jpg" }))
  const dialog = screen.getByRole("dialog")
  expect(within(dialog).getByText("photo.jpg").className).toMatch(/resolved/)
  expect(within(dialog).getByText("Resolved")).toBeInTheDocument()
  rerender(
    <GroupDetail
      detail={{ ...detail, members: detail.members.filter((member) => member.id !== 2) }}
      onToggle={() => {}}
      onDelete={() => {}} onRename={() => Promise.resolve()}
    />,
  )
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
})

test("change name edits only the file name and can prefix the content date", async () => {
  const onRename = vi.fn(async () => {})
  const user = userEvent.setup()
  render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} onRename={onRename} />)
  const row = screen.getByText("2019/january/photo.jpg").closest("li")
  if (!row) throw new Error("missing row")
  await user.click(within(row).getByRole("button", { name: "Change name" }))
  const input = screen.getByRole("textbox", { name: "Name for 2019/january/photo.jpg" })
  expect(input).toHaveValue("photo")
  await user.click(screen.getByRole("button", { name: "Add date" }))
  const dated = `${nameDate(detail.members[0])}-photo`
  expect(input).toHaveValue(dated)
  await user.click(screen.getByRole("button", { name: "Rename" }))
  expect(onRename).toHaveBeenCalledWith(1, dated)
})

test("rename refuses an empty name before saving", async () => {
  const onRename = vi.fn(async () => {})
  const user = userEvent.setup()
  render(<GroupDetail detail={detail} onToggle={() => {}} onDelete={() => {}} onRename={onRename} />)
  const row = screen.getByText("backup/photo.jpg").closest("li")
  if (!row) throw new Error("missing row")
  await user.click(within(row).getByRole("button", { name: "Change name" }))
  await user.clear(screen.getByRole("textbox", { name: "Name for backup/photo.jpg" }))
  await user.click(screen.getByRole("button", { name: "Rename" }))
  expect(screen.getByRole("alert")).toHaveTextContent("Enter a file name")
  expect(onRename).not.toHaveBeenCalled()
})

test("a name match shows the size and name without a percent", () => {
  render(
    <GroupDetail
      detail={{
        ...detail,
        members: [
          { id: 9, relativePath: "photo-1(copy).jpg", size: 1200000, percent: 0, kind: "name", checked: false, resolved: false, bar: null, contentCreated: null },
        ],
      }}
      onToggle={() => {}}
      onDelete={() => {}}
      onRename={() => Promise.resolve()}
    />,
  )
  expect(screen.getByText("1.2 MB · name")).toBeInTheDocument()
  expect(screen.queryByText(/0%/)).not.toBeInTheDocument()
})