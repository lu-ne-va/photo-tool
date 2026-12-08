import { useEffect, useState } from "react"
import { ChevronLeft, ChevronRight } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog"
import { formatContentCreated, formatSize } from "../format"
import { isPhotoPath, showsGeneratedPreview } from "../photos"
import type { Member } from "./GroupDetail"

type MemberLightboxProps = {
  members: Member[]
  openMemberId: number
  onOpenMemberId: (memberId: number) => void
  onToggle: (memberId: number, checked: boolean) => void
  onClose: () => void
}

export function MemberLightbox({ members, openMemberId, onOpenMemberId, onToggle, onClose }: MemberLightboxProps) {
  const index = members.findIndex((member) => member.id === openMemberId)
  const member = index >= 0 ? members[index] : null
  const [failedId, setFailedId] = useState<number | null>(null)

  useEffect(() => {
    if (!member) return
    function onKey(event: KeyboardEvent) {
      if (event.key === "ArrowLeft") {
        event.preventDefault()
        const previous = members[index - 1]
        if (previous) onOpenMemberId(previous.id)
      }
      if (event.key === "ArrowRight") {
        event.preventDefault()
        const next = members[index + 1]
        if (next) onOpenMemberId(next.id)
      }
    }
    document.addEventListener("keydown", onKey, true)
    return () => document.removeEventListener("keydown", onKey, true)
  }, [index, member, members, onOpenMemberId])

  if (!member) return null

  const url = pictureUrl(member)
  const failed = failedId === member.id

  return (
    <Dialog open onOpenChange={(nextOpen) => { if (!nextOpen) onClose() }}>
      <DialogContent layout="fullscreen" onClick={onClose}>
        <div className="relative flex min-h-0 flex-1 items-center justify-center">
          <div className="absolute left-3" onClick={keepOpen()}>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label="Previous copy"
              disabled={index === 0}
              className="text-white"
              onClick={keepOpen(() => {
                const previous = members[index - 1]
                if (previous) onOpenMemberId(previous.id)
              })}
            >
              <ChevronLeft />
            </Button>
          </div>
          {url && (
            <div className="relative max-h-full max-w-[calc(100%-8rem)]" onClick={keepOpen()}>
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
          <div className="absolute right-3" onClick={keepOpen()}>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label="Next copy"
              disabled={index === members.length - 1}
              className="text-white"
              onClick={keepOpen(() => {
                const next = members[index + 1]
                if (next) onOpenMemberId(next.id)
              })}
            >
              <ChevronRight />
            </Button>
          </div>
        </div>
        <div className="flex items-start gap-3 px-4 pb-4" onClick={keepOpen()}>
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

function keepOpen(action?: () => void) {
  return (event: { stopPropagation: () => void }) => {
    event.stopPropagation()
    action?.()
  }
}

function pictureUrl(member: Member) {
  if (!isPhotoPath(member.relativePath)) return null
  const kind = showsGeneratedPreview(member.relativePath) ? "thumb" : "preview"
  return `/api/members/${member.id}/${kind}`
}