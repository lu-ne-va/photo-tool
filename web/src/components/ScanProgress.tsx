import { Loader2Icon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Progress } from "@/components/ui/progress"

type ScanProgressProps = {
  active: boolean
  filesSeen: number
  filesHashed: number
  photosCompared: number
  skipped: number
  stopping: boolean
  onStop: () => void
}

export function ScanProgress({
  active,
  filesSeen,
  filesHashed,
  photosCompared,
  skipped,
  stopping,
  onStop,
}: ScanProgressProps) {
  const value = filesSeen === 0 ? 0 : Math.min(100, Math.round((filesHashed / filesSeen) * 100))
  const status = stopping ? "Stopping scan…" : "Scan in progress"
  return (
    <section aria-label="Scan progress" className="flex flex-col gap-2">
      {active && (
        <p className="flex items-center gap-2 text-sm font-medium" role="status">
          <Loader2Icon className="size-4 animate-spin" aria-hidden="true" />
          {status}
        </p>
      )}
      <Progress value={active && filesSeen === 0 ? null : value} aria-label="Files hashed" />
      <p>{filesSeen} files seen</p>
      <p>{filesHashed} files hashed</p>
      <p>{photosCompared} photos compared</p>
      <p>{skipped} skipped</p>
      {active && (
        <Button type="button" variant="outline" className="self-start" onClick={onStop} disabled={stopping}>
          {stopping ? "Stopping…" : "Stop"}
        </Button>
      )}
    </section>
  )
}
