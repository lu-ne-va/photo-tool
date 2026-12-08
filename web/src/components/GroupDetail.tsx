import { useState } from "react"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { fileParts, nameDate, nameProblem } from "../fileName"
import { formatContentCreated, memberFacts } from "../format"
import { isPhotoPath, showsGeneratedPreview } from "../photos"
import { GeneratedTag, MemberLightbox } from "./MemberLightbox"

export type Member = {
  id: number
  relativePath: string
  size: number
  percent: number
  kind: string
  checked: boolean
  resolved: boolean
  bar: number | null
  contentCreated: string | null
  fileCreated?: string | null
  fileModified?: string | null
}

export type GroupDetailData = {
  groupId: number
  previewMemberId: number
  members: Member[]
}

type GroupDetailProps = {
  detail: GroupDetailData
  onToggle: (memberId: number, checked: boolean) => void
  onDelete: () => void
  onRename: (memberId: number, name: string) => Promise<void>
}

export function GroupDetail({ detail, onToggle, onDelete, onRename }: GroupDetailProps) {
  const [openMemberId, setOpenMemberId] = useState<number | null>(null)
  const canDelete = detail.members.some((member) => member.checked)
  const lightboxOpen = detail.members.some((member) => member.id === openMemberId)
  return (
    <div className="flex flex-col gap-4">
      <ul className="m-0 flex list-none flex-col gap-2 p-0">
        {detail.members.map((member) => (
          <li
            key={member.id}
            className="flex items-start gap-3 rounded-md px-2 py-2"
            {...(member.bar === null ? {} : { "data-bar": member.bar })}
          >
            <Checkbox
              checked={member.checked}
              onCheckedChange={(checked) => onToggle(member.id, checked)}
              aria-label={member.relativePath}
            />
            {isPhotoPath(member.relativePath) && (
              <button
                type="button"
                className="relative size-36 shrink-0"
                aria-label={`Open ${member.relativePath}`}
                onClick={() => setOpenMemberId(member.id)}
              >
                <img
                  src={`/api/members/${member.id}/thumb`}
                  alt=""
                  className="size-full rounded bg-white object-contain"
                />
                {showsGeneratedPreview(member.relativePath) && <GeneratedTag />}
              </button>
            )}
            <div className="flex min-w-0 flex-col">
              <FileName member={member} onRename={onRename} />
              <span className="text-sm text-muted-foreground">{memberFacts(member)}</span>
              {member.contentCreated && (
                <span className="text-sm text-muted-foreground">
                  {formatContentCreated(member.contentCreated)}
                </span>
              )}
            </div>
          </li>
        ))}
      </ul>
      <Button type="button" disabled={!canDelete} onClick={onDelete}>
        Delete selected
      </Button>
      {lightboxOpen && openMemberId !== null && (
        <MemberLightbox
          members={detail.members}
          openMemberId={openMemberId}
          onOpenMemberId={setOpenMemberId}
          onToggle={onToggle}
          onClose={() => setOpenMemberId(null)}
        />
      )}
    </div>
  )
}

function FileName({
  member,
  onRename,
}: {
  member: Member
  onRename: (memberId: number, name: string) => Promise<void>
}) {
  const parts = fileParts(member.relativePath)
  const date = nameDate(member)
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState(parts.stem)
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)

  function start() {
    setDraft(fileParts(member.relativePath).stem)
    setError(null)
    setEditing(true)
  }

  function addDate() {
    if (!date) return
    setDraft((current) => (current.startsWith(`${date}-`) ? current : `${date}-${current}`))
  }

  async function rename() {
    const problem = nameProblem(draft, parts.extension)
    if (problem) {
      setError(problem)
      return
    }
    setSaving(true)
    setError(null)
    try {
      await onRename(member.id, draft.trim())
      setEditing(false)
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not rename")
    } finally {
      setSaving(false)
    }
  }

  if (!editing) {
    return (
      <span className="flex flex-wrap items-center gap-2">
        <span className={member.resolved ? "resolved" : undefined}>{member.relativePath}</span>
        <Button type="button" variant="outline" onClick={start}>
          Change name
        </Button>
        {member.resolved && <span>Resolved</span>}
      </span>
    )
  }

  return (
    <span className="flex flex-col gap-1">
      <span className="flex flex-wrap items-center gap-2">
        {parts.folder && <span>{parts.folder}</span>}
        <Button type="button" variant="outline" disabled={date === null || saving} onClick={addDate}>
          Add date
        </Button>
        <input
          aria-label={`Name for ${member.relativePath}`}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") setEditing(false)
            if (event.key === "Enter") void rename()
          }}
          className="min-w-0 rounded-md border px-2 py-1"
        />
        {parts.extension && <span>.{parts.extension}</span>}
        <Button type="button" disabled={saving} onClick={() => void rename()}>
          Rename
        </Button>
        <Button type="button" variant="outline" disabled={saving} onClick={() => setEditing(false)}>
          Cancel
        </Button>
      </span>
      {error && <span role="alert">{error}</span>}
    </span>
  )
}