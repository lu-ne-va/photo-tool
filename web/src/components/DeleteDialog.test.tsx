import { render, screen } from "@testing-library/react"
import { expect, test } from "vitest"
import { DeleteDialog } from "./DeleteDialog"

test("confirm step states the file count and the byte count", () => {
  render(<DeleteDialog open fileCount={2} byteCount={4600} onConfirm={() => {}} onCancel={() => {}} />)
  expect(screen.getByText("Move 2 files (4600 bytes) to the Trash?")).toBeInTheDocument()
  expect(document.querySelector('[data-slot="dialog-content"]')).toHaveAttribute("data-layout", "default")
})
