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

export type ScanListItemMatchFields = {
  matchNames?: boolean
  matchLookalikes?: boolean
  structureJoin?: number
  colorSoft?: number
  structureColorWaive?: number
}

export function formatScanMatchSummary(scan: ScanListItemMatchFields): string {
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