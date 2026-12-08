import { Button } from "@/components/ui/button"
import { Progress } from "@/components/ui/progress"

type ScanProgressProps = {
  filesSeen: number
  filesHashed: number
  photosCompared: number
  skipped: number
  onStop: () => void
}

export function ScanProgress({
  filesSeen,
  filesHashed,
  photosCompared,
  skipped,
  onStop,
}: ScanProgressProps) {
  const value = filesSeen === 0 ? 0 : Math.min(100, Math.round((filesHashed / filesSeen) * 100))
  return (
    <section aria-label="Scan progress" className="flex flex-col gap-2">
      <Progress value={value} aria-label="Files hashed" />
      <p>{filesSeen} files seen</p>
      <p>{filesHashed} files hashed</p>
      <p>{photosCompared} photos compared</p>
      <p>{skipped} skipped</p>
      <Button type="button" variant="outline" className="self-start" onClick={onStop}>
        Stop
      </Button>
    </section>
  )
}
