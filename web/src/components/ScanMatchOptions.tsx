import { Checkbox } from "@/components/ui/checkbox"
import type { ScanMatchOptionsValue } from "../scanMatchOptions"

type ScanMatchOptionsProps = {
  value: ScanMatchOptionsValue
  onChange: (value: ScanMatchOptionsValue) => void
  disabled?: boolean
}

const numberFieldClass =
  "h-8 w-16 rounded-lg border bg-background px-2 text-sm tabular-nums disabled:cursor-not-allowed disabled:opacity-50"

export function ScanMatchOptions({ value, onChange, disabled = false }: ScanMatchOptionsProps) {
  const thresholdsDisabled = disabled || !value.matchLookalikes

  function patch(partial: Partial<ScanMatchOptionsValue>) {
    onChange({ ...value, ...partial })
  }

  function setThreshold(
    key: "structureJoin" | "colorSoft" | "structureColorWaive",
    raw: string,
  ) {
    const parsed = Number.parseInt(raw, 10)
    if (Number.isNaN(parsed)) return
    patch({ [key]: parsed })
  }

  return (
    <fieldset
      disabled={disabled}
      className="flex flex-col gap-3 rounded-xl border bg-card p-4 disabled:opacity-70"
      aria-label="Scan match options"
    >
      <div>
        <p className="text-sm font-medium">What to compare</p>
        <p className="mt-1 text-xs leading-5 text-muted-foreground">
          Exact copies are always included. Names and lookalikes are optional.
        </p>
      </div>
      <label className="flex items-center gap-2 text-sm">
        <Checkbox
          checked={value.matchNames}
          onCheckedChange={(checked) => patch({ matchNames: checked === true })}
          aria-label="Find same names"
        />
        Find same names
      </label>
      <label className="flex items-center gap-2 text-sm">
        <Checkbox
          checked={value.matchLookalikes}
          onCheckedChange={(checked) => patch({ matchLookalikes: checked === true })}
          aria-label="Find lookalikes"
        />
        Find lookalikes
      </label>
      <div className="flex flex-col gap-2 pl-6">
        <label className="flex items-center gap-2 text-sm">
          <span className="min-w-0 flex-1">Structure join</span>
          <input
            type="number"
            className={numberFieldClass}
            aria-label="Structure join"
            min={0}
            max={100}
            disabled={thresholdsDisabled}
            value={value.structureJoin}
            onChange={(event) => setThreshold("structureJoin", event.target.value)}
          />
        </label>
        <label className="flex items-center gap-2 text-sm">
          <span className="min-w-0 flex-1">Color soft bar</span>
          <input
            type="number"
            className={numberFieldClass}
            aria-label="Color soft bar"
            min={0}
            max={100}
            disabled={thresholdsDisabled}
            value={value.colorSoft}
            onChange={(event) => setThreshold("colorSoft", event.target.value)}
          />
        </label>
        <label className="flex items-center gap-2 text-sm">
          <span className="min-w-0 flex-1">Structure color-waive</span>
          <input
            type="number"
            className={numberFieldClass}
            aria-label="Structure color-waive"
            min={0}
            max={100}
            disabled={thresholdsDisabled}
            value={value.structureColorWaive}
            onChange={(event) => setThreshold("structureColorWaive", event.target.value)}
          />
        </label>
      </div>
    </fieldset>
  )
}