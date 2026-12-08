import { ChevronRight } from "lucide-react"
import { useListKeyboard } from "../listKeyboard"
import { Card } from "@/components/ui/card"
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
  const list = useListKeyboard(scans.length, () => disabled)
  if (scans.length === 0) {
    return (
      <Card size="sm" className="border border-dashed shadow-none">
        <p className="px-4 text-sm font-medium">No saved scans yet.</p>
        <p className="px-4 text-sm text-muted-foreground">A finished scan shows up here, ready to reopen.</p>
      </Card>
    )
  }
  return (
    <ul aria-label="Saved scans" className="m-0 flex list-none flex-col gap-2 p-0" onKeyDown={list.onKeyDown}>
      {scans.map((scan, index) => (
        <li key={scan.id}>
          <Card size="sm" className="p-0 shadow-none transition-colors hover:bg-muted/70">
          <button
            type="button"
            ref={list.setItem(index)}
            tabIndex={index === list.current ? 0 : -1}
            aria-setsize={scans.length}
            aria-posinset={index + 1}
            className="flex w-full min-w-0 cursor-pointer items-center gap-3 px-4 py-3 text-left outline-none focus-visible:bg-accent disabled:cursor-not-allowed disabled:opacity-50"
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
          </Card>
        </li>
      ))}
    </ul>
  )
}