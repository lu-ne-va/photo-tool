import { cleanup, render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, expect, test, vi } from "vitest"
import { formatFinishedAtMs } from "../format"
import { ScanList } from "./ScanList"

afterEach(() => {
  cleanup()
})

test("shows read-only match options on the tile", () => {
  render(
    <ScanList
      scans={[
        {
          id: 1,
          folderName: "Vacation",
          finishedAtMs: 1_700_000_000_000,
          matchNames: true,
          matchLookalikes: true,
          structureJoin: 75,
          colorSoft: 45,
          structureColorWaive: 88,
        },
      ]}
      onSelect={() => {}}
    />,
  )
  expect(screen.getByText("Exact · Names · Lookalikes (75 / 45 / 88)")).toBeInTheDocument()
})

test("omits names and lookalikes on the tile when unchecked", () => {
  render(
    <ScanList
      scans={[
        {
          id: 2,
          folderName: "Subset",
          finishedAtMs: 0,
          matchNames: false,
          matchLookalikes: false,
          structureJoin: 75,
          colorSoft: 45,
          structureColorWaive: 88,
        },
      ]}
      onSelect={() => {}}
    />,
  )
  expect(screen.getByText("Exact")).toBeInTheDocument()
  expect(screen.queryByText(/Names/)).not.toBeInTheDocument()
  expect(screen.queryByText(/Lookalikes/)).not.toBeInTheDocument()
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