export type DatedMember = {
  contentCreated?: string | null
  fileCreated?: string | null
  fileModified?: string | null
}

export function fileParts(relativePath: string) {
  const slash = relativePath.lastIndexOf("/")
  const folder = slash === -1 ? "" : relativePath.slice(0, slash + 1)
  const file = slash === -1 ? relativePath : relativePath.slice(slash + 1)
  const dot = file.lastIndexOf(".")
  if (dot > 0) {
    return { folder, stem: file.slice(0, dot), extension: file.slice(dot + 1) }
  }
  return { folder, stem: file, extension: null as string | null }
}

export function nameDate(member: DatedMember) {
  if (member.contentCreated) {
    const created = new Date(member.contentCreated)
    if (!Number.isNaN(created.getTime())) return formatYmd(created)
  }
  const times = [member.fileCreated, member.fileModified]
    .map((value) => (value ? new Date(value).getTime() : Number.NaN))
    .filter((time) => !Number.isNaN(time))
  if (times.length === 0) return null
  return formatYmd(new Date(Math.min(...times)))
}

export function nameProblem(stem: string, extension: string | null) {
  const name = stem.trim()
  if (name === "") return "Enter a file name"
  if (name === "." || name === "..") return "That name cannot be used"
  if (name.includes("/") || name.includes(":") || name.includes("\0") || control(name)) {
    return "That name contains a character the file system rejects"
  }
  const full = extension ? `${name}.${extension}` : name
  if (new TextEncoder().encode(full).length > 255) return "That name is too long"
  return null
}

function control(name: string) {
  return [...name].some((char) => {
    const code = char.charCodeAt(0)
    return code < 32 || code === 127
  })
}

function formatYmd(date: Date) {
  const month = String(date.getMonth() + 1).padStart(2, "0")
  const day = String(date.getDate()).padStart(2, "0")
  return `${date.getFullYear()}-${month}-${day}`
}
