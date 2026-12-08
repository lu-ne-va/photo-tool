import { useState } from "react"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { formatContentCreated, formatSize } from "../format"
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
}

export function GroupDetail({ detail, onToggle, onDelete }: GroupDetailProps) {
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
              <span className="flex items-center gap-2">
                <span className={member.resolved ? "resolved" : undefined}>{member.relativePath}</span>
                {member.resolved && <span>Resolved</span>}
              </span>
              <span className="text-sm text-muted-foreground">
                {formatSize(member.size)} · {member.percent}% · {member.kind}
              </span>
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