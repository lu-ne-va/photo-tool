import { useState } from "react"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { ScrollArea } from "@/components/ui/scroll-area"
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
  const selectedCount = detail.members.filter((member) => member.checked).length
  const lightboxOpen = detail.members.some((member) => member.id === openMemberId)
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
      <ScrollArea className="min-h-0 min-w-0 flex-1">
      <ul className="m-0 flex min-w-0 list-none flex-col gap-3 p-3">
        {detail.members.map((member) => (
          <li
            key={member.id}
            className="flex min-w-0 items-start gap-3 rounded-xl border bg-card p-3"
            {...(member.bar === null ? {} : { "data-bar": member.bar })}
          >
            <Checkbox
              checked={member.checked}
              onCheckedChange={(checked) => onToggle(member.id, checked)}
              aria-label={member.relativePath}
              className="mt-1"
            />
            {isPhotoPath(member.relativePath) && (
              <button
                type="button"
                className="relative size-24 shrink-0 sm:size-36"
                aria-label={`Open ${member.relativePath}`}
                onClick={() => setOpenMemberId(member.id)}
              >
                <img
                  src={`/api/members/${member.id}/thumb`}
                  alt=""
                  className="size-full max-w-full rounded bg-white object-contain"
                />
                {showsGeneratedPreview(member.relativePath) && <GeneratedTag />}
              </button>
            )}
            <div className="flex min-w-0 flex-1 flex-col">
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
      </ScrollArea>
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t px-3 py-2.5">
        <p className="text-sm text-muted-foreground">{selectedCount} selected</p>
        <Button type="button" className="w-full sm:w-auto" disabled={!canDelete} onClick={onDelete}>
          Delete selected
        </Button>
      </div>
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
        <span className={member.resolved ? "resolved min-w-0 wrap-anywhere" : "min-w-0 wrap-anywhere"}>{member.relativePath}</span>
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
          className="h-8 w-full min-w-0 rounded-lg border bg-background px-2 text-sm sm:w-auto sm:flex-1"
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