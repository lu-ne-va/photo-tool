import { useState } from "react"
import { useListKeyboard } from "../listKeyboard"
import { CalendarPlus, Check, Pencil, Play, Trash2, X } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { ScrollArea } from "@/components/ui/scroll-area"
import { fileParts, nameDate, nameProblem } from "../fileName"
import { formatContentCreated, memberFacts } from "../format"
import { isPhotoPath, isVideoPath, showsGeneratedPreview } from "../photos"
import { PreviewImage } from "@/components/PreviewImage"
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
  thumbUrl?: string
  previewUrl?: string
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
  openMemberId?: number | null
  onOpenMemberId?: (memberId: number | null) => void
}

export function GroupDetail({
  detail,
  onToggle,
  onDelete,
  onRename,
  openMemberId: controlledMemberId = null,
  onOpenMemberId,
}: GroupDetailProps) {
  const [localMemberId, setLocalMemberId] = useState<number | null>(null)
  const openMemberId = onOpenMemberId ? controlledMemberId : localMemberId
  function chooseMember(memberId: number | null) {
    if (onOpenMemberId) onOpenMemberId(memberId)
    else setLocalMemberId(memberId)
  }
  const canDelete = detail.members.some((member) => member.checked)
  const selectedCount = detail.members.filter((member) => member.checked).length
  const lightboxOpen = detail.members.some((member) => member.id === openMemberId)
  const list = useListKeyboard(detail.members.length)
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
      <ScrollArea className="min-h-0 min-w-0 flex-1">
      <ul aria-label="Copies" className="m-0 flex min-w-0 list-none flex-col gap-1 p-2" onKeyDown={list.onKeyDown}>
        {detail.members.map((member, index) => (
          <li
            key={member.id}
            ref={list.setItem(index)}
            tabIndex={index === list.current ? 0 : -1}
            aria-setsize={detail.members.length}
            aria-posinset={index + 1}
            className="flex cursor-pointer scroll-m-2 items-center gap-3 rounded-lg px-2 py-1.5 outline-none hover:bg-muted/70 focus-visible:bg-accent"
            {...(member.bar === null ? {} : { "data-bar": member.bar })}
            onClick={(event) => openCopy(event, member, () => chooseMember(member.id))}
            onKeyDown={(event) => {
              if (event.key !== "Enter" || event.target !== event.currentTarget) return
              if (!canPreview(member.relativePath)) return
              event.preventDefault()
              chooseMember(member.id)
            }}
          >
            <Checkbox
              checked={member.checked}
              onCheckedChange={(checked) => onToggle(member.id, checked)}
              aria-label={member.relativePath}
              className="shrink-0"
            />
            {(isPhotoPath(member.relativePath) || isVideoPath(member.relativePath)) && (
              <button
                type="button"
                className="group/thumb relative size-24 shrink-0 cursor-pointer overflow-hidden rounded-lg bg-muted"
                aria-label={`Open ${member.relativePath}`}
                onClick={() => chooseMember(member.id)}
              >
                <PreviewImage
                  src={member.thumbUrl ?? `/api/members/${member.id}/thumb`}
                  className="size-full object-cover transition duration-150 group-hover/thumb:scale-105"
                />
                <span className="absolute inset-0 bg-black/0 transition duration-150 group-hover/thumb:bg-black/20" />
                {isVideoPath(member.relativePath) && (
                  <span className="absolute inset-0 flex items-center justify-center">
                    <Play className="size-5 fill-white text-white drop-shadow" aria-hidden="true" />
                  </span>
                )}
                {showsGeneratedPreview(member.relativePath) && <GeneratedTag />}
              </button>
            )}
            <div className="flex min-w-0 flex-1 flex-col justify-center gap-0.5">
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
      <div className="flex h-14 shrink-0 items-center justify-between gap-2 border-t px-3">
        <p className="text-sm text-muted-foreground">{selectedCount} selected</p>
        <Button type="button" variant="outline" size="sm" disabled={!canDelete} onClick={onDelete}>
          <Trash2 />
          Delete selected
        </Button>
      </div>
      {lightboxOpen && openMemberId !== null && (
        <MemberLightbox
          members={detail.members}
          openMemberId={openMemberId}
          onOpenMemberId={chooseMember}
          onToggle={onToggle}
          onClose={() => chooseMember(null)}
        />
      )}
    </div>
  )
}

function canPreview(path: string) {
  return isPhotoPath(path) || isVideoPath(path)
}

function openCopy(event: { target: EventTarget }, member: Member, open: () => void) {
  if (!canPreview(member.relativePath)) return
  if (!(event.target instanceof Element)) return
  if (event.target.closest("button, input, textarea, [role=checkbox]")) return
  open()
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
      <span className="flex min-w-0 items-center gap-1">
        <span className={member.resolved ? "resolved min-w-0 truncate text-sm font-medium leading-5" : "min-w-0 truncate text-sm font-medium leading-5"}>{member.relativePath}</span>
        <IconButton type="button" variant="ghost" size="icon-xs" label="Change name" className="shrink-0" onClick={start}>
          <Pencil />
        </IconButton>
        {member.resolved && <Badge variant="outline" className="text-emerald-700">Resolved</Badge>}
      </span>
    )
  }

  return (
    <span className="flex flex-col gap-1">
      <span className="flex flex-wrap items-center gap-2">
        {parts.folder && <span>{parts.folder}</span>}
        <IconButton type="button" variant="ghost" size="icon-sm" label="Add date" disabled={date === null || saving} onClick={addDate}>
          <CalendarPlus />
        </IconButton>
        <Input
          aria-label={`Name for ${member.relativePath}`}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Escape") setEditing(false)
            if (event.key === "Enter") void rename()
          }}
          className="w-full sm:w-auto sm:flex-1"
        />
        {parts.extension && <span>.{parts.extension}</span>}
        <IconButton type="button" size="icon-sm" label="Rename" disabled={saving} onClick={() => void rename()}>
          <Check />
        </IconButton>
        <IconButton type="button" variant="ghost" size="icon-sm" label="Cancel" disabled={saving} onClick={() => setEditing(false)}>
          <X />
        </IconButton>
      </span>
      {error && <span role="alert">{error}</span>}
    </span>
  )
}