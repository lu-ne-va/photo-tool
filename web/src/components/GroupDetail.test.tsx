import { render, screen } from "@testing-library/react"
import { expect, test } from "vitest"
import { GroupDetail } from "./GroupDetail"

test("same bar and green resolved path follow the member fields", () => {
  const detail = {
    groupId: 3,
    previewMemberId: 1,
    members: [
      { id: 1, relativePath: "2019/january/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: false, resolved: false, bar: 0 },
      { id: 2, relativePath: "backup/photo.jpg", size: 4200000, percent: 100, kind: "exact", checked: false, resolved: true, bar: null },
      { id: 3, relativePath: "2019/january/photo-2.jpg", size: 3100000, percent: 92, kind: "similar", checked: false, resolved: false, bar: 0 },
    ],
  }
  render(<GroupDetail detail={detail} previewMemberId={1} onPreview={() => {}} onToggle={() => {}} onDelete={() => {}} />)
  expect(screen.getByText("2019/january/photo.jpg").closest("[data-bar]")?.getAttribute("data-bar")).toBe("0")
  expect(screen.getByText("2019/january/photo-2.jpg").closest("[data-bar]")?.getAttribute("data-bar")).toBe("0")
  expect(screen.getByText("backup/photo.jpg").closest("[data-bar]")).toBeNull()
  expect(screen.getByText("backup/photo.jpg").className).toMatch(/resolved/)
  expect(screen.getAllByRole("checkbox")).toHaveLength(3)
  expect(screen.getByRole("button", { name: "Delete selected" })).toBeDisabled()
})
