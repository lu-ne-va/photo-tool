import { cleanup, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, test, vi } from "vitest"
import { formatFinishedAtMs } from "../format"
import { ScanList } from "./ScanList"

afterEach(() => {
  cleanup()
})

test("shows folder name and formatted finished time", () => {
  render(
    <ScanList
      scans={[{ id: 1, folderName: "Vacation", finishedAtMs: 1_700_000_000_000 }]}
      onSelect={() => {}}
    />,
  )
  expect(screen.getByRole("button", { name: /Vacation/ })).toBeInTheDocument()
  expect(screen.getByText(formatFinishedAtMs(1_700_000_000_000))).toBeInTheDocument()
})

test("disabled rows do not call onSelect", async () => {
  const onSelect = vi.fn()
  const user = userEvent.setup()
  render(
    <ScanList
      scans={[{ id: 9, folderName: "Photos", finishedAtMs: 0 }]}
      disabled
      onSelect={onSelect}
    />,
  )
  await user.click(screen.getByRole("button", { name: /Photos/ }))
  expect(onSelect).not.toHaveBeenCalled()
})

test("clicking a row calls onSelect with the scan id", async () => {
  const onSelect = vi.fn()
  const user = userEvent.setup()
  render(
    <ScanList scans={[{ id: 9, folderName: "Photos", finishedAtMs: 0 }]} onSelect={onSelect} />,
  )
  await user.click(screen.getByRole("button", { name: /Photos/ }))
  expect(onSelect).toHaveBeenCalledWith(9)
})