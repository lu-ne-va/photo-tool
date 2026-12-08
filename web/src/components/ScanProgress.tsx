import { Loader2Icon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Progress } from "@/components/ui/progress"

const stages = [
  ["listing", "Listing files"],
  ["reading", "Reading files"],
  ["hashing", "Hashing files"],
  ["naming", "Comparing names"],
  ["embedding", "Embedding photos"],
  ["matching", "Matching lookalikes"],
  ["saving", "Saving results"],
  ["thumbnails", "Thumbnails"],
] as const

type StageId = (typeof stages)[number][0]

type ScanProgressProps = {
  active: boolean
  finished: boolean
  stage: string
  stageDone: number
  stageTotal: number
  skipped: number
  skipNaming?: boolean
  skipLookalikes?: boolean
  stopping: boolean
  onStop: () => void
}

function stageSkipped(id: StageId, skipNaming: boolean, skipLookalikes: boolean): boolean {
  if (skipNaming && id === "naming") return true
  if (skipLookalikes && (id === "embedding" || id === "matching")) return true
  return false
}

export function ScanProgress({
  active,
  finished,
  stage,
  stageDone,
  stageTotal,
  skipped,
  skipNaming = false,
  skipLookalikes = false,
  stopping,
  onStop,
}: ScanProgressProps) {
  const current = stages.findIndex(([id]) => id === stage)
  const currentIndex = current === -1 ? 0 : current
  const fraction = stageTotal > 0 ? Math.min(100, Math.round((stageDone / stageTotal) * 100)) : 0
  const value = finished ? 100 : stageTotal === 0 ? null : fraction
  const counter = stageTotal > 0 ? `${stageDone} of ${stageTotal}` : `${stageDone} files`
  const status = stopping ? "Stopping scan…" : finished ? "Scan finished" : "Scan in progress"
  return (
    <section aria-label="Scan progress" className="flex flex-col gap-3 rounded-xl border bg-card p-4">
      {(active || finished) && (
        <p className="flex items-center gap-2 text-sm font-medium" role="status">
          {active && <Loader2Icon className="size-4 animate-spin" aria-hidden="true" />}
          {status}
        </p>
      )}
      <Progress value={value} aria-label="Scan stage" />
      <ol className="m-0 flex list-none flex-col gap-1 p-0 text-sm">
        {stages.map(([id, label], index) => {
          if (stageSkipped(id, skipNaming, skipLookalikes)) {
            return (
              <li key={id} className="text-red-600">
                {label} (skipped)
              </li>
            )
          }
          const state =
            finished || index < currentIndex ? "done" : index === currentIndex ? "current" : "waiting"
          return (
            <li
              key={id}
              className={state === "waiting" ? "text-muted-foreground" : undefined}
              aria-current={state === "current" && !finished ? "step" : undefined}
            >
              {label}
              {state === "current" && !finished ? ` · ${counter}` : ""}
              {state === "done" ? " · Done" : ""}
            </li>
          )
        })}
      </ol>
      {skipped > 0 && <p>{skipped} skipped</p>}
      {active && (
        <Button type="button" variant="outline" className="self-start" onClick={onStop} disabled={stopping}>
          {stopping ? "Stopping…" : "Stop"}
        </Button>
      )}
    </section>
  )
}

export type { StageId }