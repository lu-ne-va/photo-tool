export function searchId(params: URLSearchParams, key: string) {
  const raw = params.get(key)
  if (raw === null || !/^\d+$/.test(raw)) return null
  const value = Number(raw)
  return Number.isSafeInteger(value) ? value : null
}

export function scanIdFromParam(scanParam: string | undefined) {
  if (scanParam === undefined || !/^\d+$/.test(scanParam)) return null
  const value = Number(scanParam)
  return Number.isSafeInteger(value) ? value : null
}
