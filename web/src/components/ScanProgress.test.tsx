import { render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"
import { ScanProgress } from "./ScanProgress"

describe("ScanProgress", () => {
  it("shows the current stage counter and earlier stages as done", () => {
    render(
      <ScanProgress
        active
        finished={false}
        stage="embedding"
        stageDone={12}
        stageTotal={40}
        skipped={0}
        stopping={false}
        onStop={() => {}}
      />,
    )
    expect(screen.getByText(/Embedding photos · 12 of 40/)).toBeInTheDocument()
    expect(screen.getByText(/Listing files · Done/)).toBeInTheDocument()
    expect(screen.getByText(/Matching lookalikes$/)).toBeInTheDocument()
  })

  it("shows naming embedding matching as red skipped when flags set", () => {
    render(
      <ScanProgress
        active
        finished={false}
        stage="hashing"
        stageDone={3}
        stageTotal={10}
        skipped={0}
        skipNaming
        skipLookalikes
        stopping={false}
        onStop={() => {}}
      />,
    )
    const naming = screen.getByText(/Comparing names \(skipped\)/)
    const embedding = screen.getByText(/Embedding photos \(skipped\)/)
    const matching = screen.getByText(/Matching lookalikes \(skipped\)/)
    expect(naming).toHaveClass("text-red-600")
    expect(embedding).toHaveClass("text-red-600")
    expect(matching).toHaveClass("text-red-600")
    expect(screen.queryByText(/Comparing names · Done/)).not.toBeInTheDocument()
  })

  it("disables stop while stopping", () => {
    const onStop = vi.fn()
    render(
      <ScanProgress
        active
        finished={false}
        stage="hashing"
        stageDone={3}
        stageTotal={10}
        skipped={1}
        stopping
        onStop={onStop}
      />,
    )
    expect(screen.getByRole("button", { name: /Stopping/ })).toBeDisabled()
    expect(screen.getByText("1 skipped")).toBeInTheDocument()
  })
})
