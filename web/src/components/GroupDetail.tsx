import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { isPhotoPath } from "../photos"

export type Member = {
  id: number
  relativePath: string
  size: number
  percent: number
  kind: string
  checked: boolean
  resolved: boolean
  bar: number | null
}

export type GroupDetailData = {
  groupId: number
  previewMemberId: number
  members: Member[]
}

type GroupDetailProps = {
  detail: GroupDetailData
  previewMemberId: number
  onPreview: (memberId: number) => void
  onToggle: (memberId: number, checked: boolean) => void
  onDelete: () => void
}

export function GroupDetail({
  detail,
  previewMemberId,
  onPreview,
  onToggle,
  onDelete,
}: GroupDetailProps) {
  const preview = detail.members.find((member) => member.id === previewMemberId)
  const canDelete = detail.members.some((member) => member.checked)
  return (
    <div className="flex flex-col gap-4">
      {preview && isPhotoPath(preview.relativePath) && (
        <div className="flex h-80 w-full items-center justify-center rounded-lg bg-muted">
          <img
            src={`/api/members/${preview.id}/preview`}
            alt={preview.relativePath}
            className="max-h-full max-w-full object-contain"
          />
        </div>
      )}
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
              <button type="button" onClick={() => onPreview(member.id)} className="shrink-0">
                <img
                  src={`/api/members/${member.id}/thumb`}
                  alt=""
                  className="size-12 rounded object-cover"
                />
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
            </div>
          </li>
        ))}
      </ul>
      <Button type="button" disabled={!canDelete} onClick={onDelete}>
        Delete selected
      </Button>
    </div>
  )
}

function formatSize(size: number) {
  if (size >= 1_000_000) {
    const mb = size / 1_000_000
    return `${Number.isInteger(mb) ? mb.toFixed(0) : mb.toFixed(1)} MB`
  }
  if (size >= 1_000) {
    return `${Math.round(size / 1_000)} KB`
  }
  return `${size} B`
}
