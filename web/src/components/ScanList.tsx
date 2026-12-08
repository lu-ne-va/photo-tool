import { ChevronRight } from "lucide-react"
import { formatFinishedAtMs } from "../format"
import { formatScanMatchSummary } from "../scanMatchOptions"

export type ScanListItem = {
  id: number
  folderName: string
  finishedAtMs: number
  matchNames?: boolean
  matchLookalikes?: boolean
  structureJoin?: number
  colorSoft?: number
  structureColorWaive?: number
}

type ScanListProps = {
  scans: ScanListItem[]
  onSelect: (id: number) => void
  disabled?: boolean
}

export function ScanList({ scans, onSelect, disabled = false }: ScanListProps) {
  if (scans.length === 0) {
    return (
      <div className="rounded-xl border border-dashed px-4 py-8">
        <p className="text-sm font-medium">No saved scans yet.</p>
        <p className="mt-1 text-sm text-muted-foreground">A finished scan shows up here, ready to reopen.</p>
      </div>
    )
  }
  return (
    <ul className="m-0 flex list-none flex-col gap-2 p-0">
      {scans.map((scan) => (
        <li key={scan.id}>
          <button
            type="button"
            className="flex w-full min-w-0 items-center gap-3 rounded-xl border bg-card px-4 py-3 text-left transition-colors hover:bg-muted/70 disabled:cursor-not-allowed disabled:opacity-50"
            disabled={disabled}
            onClick={() => onSelect(scan.id)}
          >
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="truncate font-medium">{scan.folderName}</span>
              <span className="truncate text-sm text-muted-foreground">{formatScanMatchSummary(scan)}</span>
            </span>
            <span className="min-w-0 shrink truncate text-sm text-muted-foreground">
              {formatFinishedAtMs(scan.finishedAtMs)}
            </span>
            <ChevronRight className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          </button>
        </li>
      ))}
    </ul>
  )
}