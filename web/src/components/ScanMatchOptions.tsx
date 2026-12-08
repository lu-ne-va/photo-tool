import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import type { ScanMatchOptionsValue } from "../scanMatchOptions"

type ScanMatchOptionsProps = {
  value: ScanMatchOptionsValue
  onChange: (value: ScanMatchOptionsValue) => void
  disabled?: boolean
}

const numberFieldClass = "w-16 tabular-nums"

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
    <Card size="sm" className={disabled ? "opacity-70" : undefined}>
    <fieldset disabled={disabled} className="contents" aria-label="Scan match options">
      <CardHeader>
        <CardTitle className="text-sm">What to compare</CardTitle>
        <CardDescription>
          Exact copies are always included. Names and lookalikes are optional.
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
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
          <Input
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
          <Input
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
          <Input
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
      </CardContent>
    </fieldset>
    </Card>
  )
}