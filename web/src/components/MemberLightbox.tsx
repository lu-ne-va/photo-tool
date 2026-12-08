import { useState } from "react"
import { Checkbox } from "@/components/ui/checkbox"
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog"
import { formatContentCreated, formatSize } from "../format"
import { isPhotoPath, showsGeneratedPreview } from "../photos"
import type { Member } from "./GroupDetail"

type MemberLightboxProps = {
  members: Member[]
  openMemberId: number
  onToggle: (memberId: number, checked: boolean) => void
  onClose: () => void
}

export function MemberLightbox({ members, openMemberId, onToggle, onClose }: MemberLightboxProps) {
  const index = members.findIndex((member) => member.id === openMemberId)
  const member = index >= 0 ? members[index] : null
  const [failedId, setFailedId] = useState<number | null>(null)
  if (!member) return null

  const url = pictureUrl(member)
  const failed = failedId === member.id

  return (
    <Dialog open onOpenChange={(next) => { if (!next) onClose() }}>
      <DialogContent layout="fullscreen">
        <div className="relative flex min-h-0 flex-1 items-center justify-center">
          {url && (
            <div className="relative max-h-full max-w-[calc(100%-8rem)]">
              {showsGeneratedPreview(member.relativePath) && <GeneratedTag />}
              {failed ? (
                <p>Preview unavailable</p>
              ) : (
                <img
                  src={url}
                  alt=""
                  className="max-h-[70vh] max-w-full object-contain"
                  onError={() => setFailedId(member.id)}
                />
              )}
            </div>
          )}
        </div>
        <div className="flex items-start gap-3 px-4 pb-4">
          <Checkbox
            checked={member.checked}
            onCheckedChange={(checked) => onToggle(member.id, checked)}
            aria-label={member.relativePath}
          />
          <div className="flex min-w-0 flex-col">
            <span className="flex items-center gap-2">
              <DialogTitle className={member.resolved ? "resolved" : "text-white"}>{member.relativePath}</DialogTitle>
              {member.resolved && <span>Resolved</span>}
            </span>
            <span>
              {formatSize(member.size)} · {member.percent}% · {member.kind}
            </span>
            {member.contentCreated && <span>{formatContentCreated(member.contentCreated)}</span>}
            <span>{index + 1} of {members.length}</span>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}

export function GeneratedTag() {
  return <span className="absolute top-0 left-0 rounded-br bg-black/80 px-1 text-xs text-white">Generated</span>
}

function pictureUrl(member: Member) {
  if (!isPhotoPath(member.relativePath)) return null
  const kind = showsGeneratedPreview(member.relativePath) ? "thumb" : "preview"
  return `/api/members/${member.id}/${kind}`
}