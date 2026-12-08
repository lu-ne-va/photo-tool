import { formatFinishedAtMs } from "../format"
import { defaultScanMatchOptions } from "./ScanMatchOptions"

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

export function formatScanMatchSummary(scan: ScanListItem): string {
  const matchNames = scan.matchNames ?? defaultScanMatchOptions.matchNames
  const matchLookalikes = scan.matchLookalikes ?? defaultScanMatchOptions.matchLookalikes
  const structureJoin = scan.structureJoin ?? defaultScanMatchOptions.structureJoin
  const colorSoft = scan.colorSoft ?? defaultScanMatchOptions.colorSoft
  const structureColorWaive =
    scan.structureColorWaive ?? defaultScanMatchOptions.structureColorWaive

  const parts = ["Exact"]
  if (matchNames) parts.push("Names")
  if (matchLookalikes) {
    parts.push(`Lookalikes (${structureJoin} / ${colorSoft} / ${structureColorWaive})`)
  }
  return parts.join(" · ")
}

export function ScanList({ scans, onSelect, disabled = false }: ScanListProps) {
  if (scans.length === 0) {
    return <p className="text-sm text-muted-foreground">No saved scans yet.</p>
  }
  return (
    <ul className="m-0 flex list-none flex-col gap-2 p-0">
      {scans.map((scan) => (
        <li key={scan.id}>
          <button
            type="button"
            className="flex w-full flex-col rounded-md border px-3 py-2 text-left hover:bg-muted disabled:cursor-not-allowed disabled:opacity-50"
            disabled={disabled}
            onClick={() => onSelect(scan.id)}
          >
            <span className="font-medium">{scan.folderName}</span>
            <span className="text-sm text-muted-foreground">
              {formatFinishedAtMs(scan.finishedAtMs)}
            </span>
            <span className="text-sm text-muted-foreground">{formatScanMatchSummary(scan)}</span>
          </button>
        </li>
      ))}
    </ul>
  )
}