import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"
import { defaultScanMatchOptions, type ScanMatchOptionsValue } from "../scanMatchOptions"
import { ScanMatchOptions } from "./ScanMatchOptions"

describe("ScanMatchOptions", () => {
  it("disables threshold inputs when lookalikes is unchecked", () => {
    const value: ScanMatchOptionsValue = {
      ...defaultScanMatchOptions,
      matchLookalikes: false,
    }
    render(<ScanMatchOptions value={value} onChange={() => {}} />)
    expect(screen.getByLabelText(/Structure join/)).toBeDisabled()
    expect(screen.getByLabelText(/Color soft bar/)).toBeDisabled()
    expect(screen.getByLabelText(/Structure color-waive/)).toBeDisabled()
  })

  it("calls onChange when toggling find same names", async () => {
    const onChange = vi.fn()
    const user = userEvent.setup()
    render(<ScanMatchOptions value={defaultScanMatchOptions} onChange={onChange} />)
    await user.click(screen.getByRole("checkbox", { name: /Find same names/ }))
    expect(onChange).toHaveBeenCalledWith({
      ...defaultScanMatchOptions,
      matchNames: false,
    })
  })
})