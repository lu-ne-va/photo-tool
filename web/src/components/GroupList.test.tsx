import { render, screen } from "@testing-library/react"
import { expect, test } from "vitest"
import { GroupList } from "./GroupList"

test("one row names the group and how many files from the folder are in it", () => {
  render(<GroupList groups={[{ id: 3, fileName: "photo.jpg", filesFromFolder: 2, copyCount: 4, thumbUrl: "/t" }]} selectedId={3} onSelect={() => {}} onResolve={() => {}} />)
  expect(screen.getByText("photo.jpg")).toBeInTheDocument()
  expect(screen.getByText("2 in this folder · 4 copies")).toBeInTheDocument()
})
