export function formatFinishedAtMs(value: number) {
  return new Intl.DateTimeFormat("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  }).format(new Date(value))
}

export function formatContentCreated(value: string) {
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  return new Intl.DateTimeFormat("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  }).format(date)
}

export function memberFacts(member: { size: number; percent: number; kind: string }) {
  const size = formatSize(member.size)
  if (member.kind === "name") return `${size} · name`
  return `${size} · ${member.percent}% · ${member.kind}`
}

export function formatSize(size: number) {
  if (size >= 1_000_000) {
    const mb = size / 1_000_000
    return `${Number.isInteger(mb) ? mb.toFixed(0) : mb.toFixed(1)} MB`
  }
  if (size >= 1_000) {
    return `${Math.round(size / 1_000)} KB`
  }
  return `${size} B`
}