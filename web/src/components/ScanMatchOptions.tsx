import { Checkbox } from "@/components/ui/checkbox"

export type ScanMatchOptionsValue = {
  matchNames: boolean
  matchLookalikes: boolean
  structureJoin: number
  colorSoft: number
  structureColorWaive: number
}

export const defaultScanMatchOptions: ScanMatchOptionsValue = {
  matchNames: true,
  matchLookalikes: true,
  structureJoin: 75,
  colorSoft: 45,
  structureColorWaive: 88,
}

type ScanMatchOptionsProps = {
  value: ScanMatchOptionsValue
  onChange: (value: ScanMatchOptionsValue) => void
  disabled?: boolean
}

const numberFieldClass =
  "w-16 rounded-md border bg-background px-2 py-1 text-sm disabled:cursor-not-allowed disabled:opacity-50"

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
      className="flex flex-col gap-3 border-0 p-0"
      aria-label="Scan match options"
    >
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
          <span className="min-w-40">Structure join</span>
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
          <span className="min-w-40">Color soft bar</span>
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
          <span className="min-w-40">Structure color-waive</span>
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