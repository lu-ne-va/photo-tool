import { cleanup, fireEvent, render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { useState } from "react"
import { afterEach, expect, test, vi } from "vitest"

afterEach(() => {
  cleanup()
})
import type { Member } from "./GroupDetail"
import { MemberLightbox } from "./MemberLightbox"

const created = "2023-11-06T21:19:13+00:00"

const members: Member[] = [
  { id: 1, relativePath: "2019/january/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: false, resolved: false, bar: 0, contentCreated: created },
  { id: 2, relativePath: "backup/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: true, resolved: true, bar: null, contentCreated: null },
  { id: 3, relativePath: "clips/movie.mp4", size: 8000, percent: 100, kind: "exact", checked: false, resolved: false, bar: null, contentCreated: null },
  { id: 4, relativePath: "raw/photo.heic", size: 3100000, percent: 92, kind: "similar", checked: false, resolved: false, bar: null, contentCreated: null },
]

function Harness({
  initialId = 1,
  onToggle = () => {},
  onClose,
}: {
  initialId?: number
  onToggle?: (memberId: number, checked: boolean) => void
  onClose?: () => void
}) {
  const [openMemberId, setOpenMemberId] = useState(initialId)
  const [open, setOpen] = useState(true)
  if (!open) return <p>closed</p>
  return (
    <MemberLightbox
      members={members}
      openMemberId={openMemberId}
      onOpenMemberId={setOpenMemberId}
      onToggle={onToggle}
      onClose={() => {
        onClose?.()
        setOpen(false)
      }}
    />
  )
}

test("a jpeg opens the original with the row facts and no generated tag", () => {
  render(<Harness />)
  const dialog = screen.getByRole("dialog")
  const popup = document.querySelector('[data-slot="dialog-content"]')
  expect(popup).toHaveAttribute("data-layout", "fullscreen")
  expect(popup).toHaveClass("inset-0")
  expect(dialog.querySelector("[data-current] img")).toHaveAttribute("src", "/api/members/1/preview")
  expect(within(dialog).getByText("photo.jpg")).toBeInTheDocument()
  expect(within(dialog).getByText("2019/january")).toBeInTheDocument()
  expect(within(dialog).getByText("4.2 MB · 100% · exact")).toBeInTheDocument()
  expect(within(dialog).queryByText(/of \d/)).not.toBeInTheDocument()
  expect(
    within(dialog).getByText(
      new Intl.DateTimeFormat("en-US", {
        month: "short",
        day: "numeric",
        year: "numeric",
        hour: "numeric",
        minute: "2-digit",
      }).format(new Date(created)),
    ),
  ).toBeInTheDocument()
  expect(within(dialog).queryByText("Generated")).not.toBeInTheDocument()
  expect(within(dialog).getByRole("checkbox", { name: "2019/january/photo.jpg" })).toBeInTheDocument()
})

test("a heic opens the saved jpeg and shows Generated", () => {
  render(<Harness initialId={4} />)
  const dialog = screen.getByRole("dialog")
  expect(dialog.querySelector("[data-current] img")).toHaveAttribute("src", "/api/members/4/thumb")
  const tag = within(dialog).getByText("Generated")
  expect(tag.className).toMatch(/top-0/)
  expect(tag.className).toMatch(/left-0/)
})

test("a resolved path stays green and shows Resolved", () => {
  render(<Harness initialId={2} />)
  const dialog = screen.getByRole("dialog")
  expect(within(dialog).getByText("photo.jpg").className).toMatch(/resolved/)
  expect(within(dialog).getByText("backup")).toBeInTheDocument()
  expect(within(dialog).getByText("Resolved")).toBeInTheDocument()
})

test("a video opens a playable preview", () => {
  render(<Harness initialId={3} />)
  const dialog = screen.getByRole("dialog")
  const stage = dialog.querySelector("[data-current]")
  expect(stage?.querySelector("img")).toBeNull()
  expect(stage?.querySelector("video")).toHaveAttribute("src", "/api/members/3/preview")
  expect(stage?.querySelector("video")).toHaveAttribute("poster", "/api/members/3/thumb")
  expect(within(dialog).queryByText("Generated")).not.toBeInTheDocument()
  expect(within(dialog).queryByText("Preview unavailable")).not.toBeInTheDocument()
  expect(within(dialog).getByText("movie.mp4")).toBeInTheDocument()
  expect(within(dialog).getByText("clips")).toBeInTheDocument()
})

test("the dialog checkbox reports the same toggle as a row", async () => {
  const onToggle = vi.fn()
  const user = userEvent.setup()
  render(<Harness onToggle={onToggle} />)
  await user.click(screen.getByRole("checkbox", { name: "2019/january/photo.jpg" }))
  expect(onToggle).toHaveBeenCalledWith(1, true)
})

test("a picture that fails to load leaves the facts and the generated tag", () => {
  render(<Harness initialId={4} />)
  const dialog = screen.getByRole("dialog")
  fireEvent.error(dialog.querySelector("[data-current] img")!)
  expect(within(dialog).getByText("Preview unavailable")).toBeInTheDocument()
  expect(within(dialog).getByText("Generated")).toBeInTheDocument()
  expect(within(dialog).getByRole("checkbox", { name: "raw/photo.heic" })).toBeInTheDocument()
})

test("the close button closes the dialog", async () => {
  const user = userEvent.setup()
  render(<Harness />)
  await user.click(screen.getByRole("button", { name: "Close" }))
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
  expect(screen.getByText("closed")).toBeInTheDocument()
})

test("arrows and arrow keys move through the group and stop at the ends", async () => {
  const user = userEvent.setup()
  render(<Harness />)
  expect(screen.getByRole("button", { name: "Previous copy" })).toBeDisabled()
  screen.getByRole("button", { name: "Close" }).focus()
  await user.keyboard("{ArrowLeft}")
  expect(screen.getByText("2019/january")).toBeInTheDocument()
  await user.click(screen.getByRole("button", { name: "Next copy" }))
  expect(screen.getByText("backup")).toBeInTheDocument()
  expect(screen.getByText("photo.jpg")).toBeInTheDocument()
  screen.getByRole("button", { name: "Close" }).focus()
  await user.keyboard("{ArrowRight}")
  expect(screen.getByText("movie.mp4")).toBeInTheDocument()
  expect(screen.getByText("clips")).toBeInTheDocument()
})

test("the last copy disables next", async () => {
  const user = userEvent.setup()
  render(<Harness initialId={4} />)
  expect(screen.getByRole("button", { name: "Next copy" })).toBeDisabled()
  screen.getByRole("button", { name: "Close" }).focus()
  await user.keyboard("{ArrowRight}")
  expect(screen.getByText("photo.heic")).toBeInTheDocument()
  await user.click(screen.getByRole("button", { name: "Previous copy" }))
  expect(screen.getByText("movie.mp4")).toBeInTheDocument()
})

test("the picture, the facts, and the checkbox stay open, and the dark panel closes", async () => {
  const user = userEvent.setup()
  render(<Harness />)
  const dialog = screen.getByRole("dialog")
  fireEvent.click(dialog.querySelector("[data-current] img")!)
  expect(screen.getByRole("dialog")).toBeInTheDocument()
  fireEvent.click(screen.getByText("4.2 MB · 100% · exact"))
  expect(screen.getByRole("dialog")).toBeInTheDocument()
  await user.click(screen.getByRole("checkbox", { name: "2019/january/photo.jpg" }))
  expect(screen.getByRole("dialog")).toBeInTheDocument()
  fireEvent.click(dialog.querySelector("[data-current]")!)
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
})

test("clicking the backdrop under the thumbnails closes the dialog", () => {
  render(<Harness />)
  const thumb = screen.getByRole("button", { name: "Show 2019/january/photo.jpg" })
  fireEvent.click(thumb.parentElement!.parentElement!.parentElement!)
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
})

test("a failed picture stays open when its message is clicked", () => {
  render(<Harness initialId={4} />)
  fireEvent.error(screen.getByRole("dialog").querySelector("[data-current] img")!)
  fireEvent.click(screen.getByText("Preview unavailable"))
  expect(screen.getByRole("dialog")).toBeInTheDocument()
  expect(screen.getByText("Generated")).toBeInTheDocument()
})

test("a name match shows the size and name without a percent", () => {
  render(
    <MemberLightbox
      members={[
        { id: 9, relativePath: "photo-1(copy).jpg", size: 1200000, percent: 0, kind: "name", checked: false, resolved: false, bar: null, contentCreated: null },
      ]}
      openMemberId={9}
      onOpenMemberId={() => {}}
      onToggle={() => {}}
      onClose={() => {}}
    />,
  )
  expect(screen.getByText("1.2 MB · name")).toBeInTheDocument()
  expect(screen.queryByText(/0%/)).not.toBeInTheDocument()
})

test("clicking a disabled arrow does not close the dialog", () => {
  const { unmount } = render(<Harness />)
  const previous = screen.getByRole("button", { name: "Previous copy" })
  fireEvent.click(previous.parentElement!)
  expect(screen.getByRole("dialog")).toBeInTheDocument()
  unmount()

  render(<Harness initialId={4} />)
  const next = screen.getByRole("button", { name: "Next copy" })
  fireEvent.click(next.parentElement!)
  expect(screen.getByRole("dialog")).toBeInTheDocument()
})

test("an arrow click moves without closing", async () => {
  const user = userEvent.setup()
  render(<Harness />)
  await user.click(screen.getByRole("button", { name: "Next copy" }))
  expect(screen.getByRole("dialog")).toBeInTheDocument()
  expect(screen.getByText("backup")).toBeInTheDocument()
})

test("Escape closes the dialog", async () => {
  const user = userEvent.setup()
  render(<Harness />)
  screen.getByRole("button", { name: "Close" }).focus()
  await user.keyboard("{Escape}")
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
})