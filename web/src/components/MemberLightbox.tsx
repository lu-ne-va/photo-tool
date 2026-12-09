import { useEffect, useRef, useState } from "react"
import { ChevronLeft, ChevronRight, Play } from "lucide-react"
import { PreviewImage } from "@/components/PreviewImage"
import { IconButton } from "@/components/ui/icon-button"
import { Checkbox } from "@/components/ui/checkbox"
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog"
import { formatContentCreated, memberFacts } from "../format"
import { fileParts } from "../fileName"
import { isPhotoPath, isVideoPath, showsGeneratedPreview } from "../photos"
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
  const [failedIds, setFailedIds] = useState<ReadonlySet<number>>(() => new Set())
  const thumbs = useRef(new Map<number, HTMLButtonElement>())
  const stageRef = useRef<HTMLDivElement>(null)
  const [arrowCenter, setArrowCenter] = useState<number | null>(null)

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

  useEffect(() => {
    thumbs.current.get(openMemberId)?.scrollIntoView?.({ inline: "center", block: "nearest" })
  }, [openMemberId])

  useEffect(() => {
    const stage = stageRef.current
    if (!stage) return
    const update = () => {
      const media = stage.querySelector("[data-current] img, [data-current] video")
      if (!media) return
      const mediaBox = media.getBoundingClientRect()
      const stageBox = stage.getBoundingClientRect()
      setArrowCenter(mediaBox.top - stageBox.top + mediaBox.height / 2)
    }
    update()
    const observer = new ResizeObserver(update)
    observer.observe(stage)
    const media = stage.querySelector("[data-current] img, [data-current] video")
    if (media) observer.observe(media)
    return () => observer.disconnect()
  }, [openMemberId, failedIds])

  if (!member) return null

  return (
    <Dialog open onOpenChange={(nextOpen) => { if (!nextOpen) onClose() }}>
      <DialogContent layout="fullscreen" onClick={onClose}>
        <div ref={stageRef} className="relative flex min-h-0 flex-1">
          <div
            className="absolute left-3 z-10 -translate-y-1/2"
            style={{ top: arrowCenter ?? "50%" }}
            onClick={keepOpen()}
          >
            <IconButton
              type="button"
              variant="ghost"
              size="icon"
              label="Previous copy"
              disabled={index === 0}
              className="bg-background/80"
              onClick={keepOpen(() => {
                const previous = members[index - 1]
                if (previous) onOpenMemberId(previous.id)
              })}
            >
              <ChevronLeft />
            </IconButton>
          </div>
          <div className="pointer-events-none absolute inset-0 overflow-hidden">
            <div
              className="flex h-full w-full transition-transform duration-200 ease-out"
              style={{ transform: `translateX(-${index * 100}%)` }}
            >
              {members.map((item) => (
                <Slide
                  key={item.id}
                  member={item}
                  active={item.id === member.id}
                  failed={failedIds.has(item.id)}
                  onError={() => {
                    setFailedIds((current) => {
                      if (current.has(item.id)) return current
                      const next = new Set(current)
                      next.add(item.id)
                      return next
                    })
                  }}
                />
              ))}
            </div>
          </div>
          <div
            className="absolute right-3 z-10 -translate-y-1/2"
            style={{ top: arrowCenter ?? "50%" }}
            onClick={keepOpen()}
          >
            <IconButton
              type="button"
              variant="ghost"
              size="icon"
              label="Next copy"
              disabled={index === members.length - 1}
              className="bg-background/80"
              onClick={keepOpen(() => {
                const next = members[index + 1]
                if (next) onOpenMemberId(next.id)
              })}
            >
              <ChevronRight />
            </IconButton>
          </div>
        </div>
        <Caption member={member} />
        <div className="pointer-events-none flex justify-center px-4 pb-4">
          <div className="pointer-events-none flex max-w-full justify-center gap-3 overflow-x-auto px-2 py-2">
            {members.map((item) => (
              <div key={item.id} className="pointer-events-auto relative shrink-0" onClick={keepOpen()}>
                <button
                  type="button"
                  ref={(node) => {
                    if (node) thumbs.current.set(item.id, node)
                    else thumbs.current.delete(item.id)
                  }}
                  aria-label={`Show ${item.relativePath}`}
                  aria-current={item.id === member.id}
                  className={`group/thumb relative block size-16 cursor-pointer overflow-hidden rounded-md bg-muted outline-2 outline-offset-2 ${item.id === member.id ? "outline-foreground" : "outline-transparent"}`}
                  onClick={keepOpen(() => onOpenMemberId(item.id))}
                >
                  <PreviewImage src={item.thumbUrl ?? `/api/members/${item.id}/thumb`} className="size-full object-cover transition duration-150 group-hover/thumb:scale-105" />
                  <span className="absolute inset-0 bg-black/0 transition duration-150 group-hover/thumb:bg-black/20" />
                  {isVideoPath(item.relativePath) && (
                    <span className="absolute inset-0 flex items-center justify-center">
                      <Play className="size-3.5 fill-white text-white drop-shadow" aria-hidden="true" />
                    </span>
                  )}
                </button>
                <Checkbox
                  checked={item.checked}
                  onCheckedChange={(checked) => onToggle(item.id, checked)}
                  aria-label={item.relativePath}
                  className="absolute top-1 left-1 z-10 border-white bg-black/45 text-white data-checked:border-white data-checked:bg-white data-checked:text-black"
                />
              </div>
            ))}
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}

function Caption({ member }: { member: Member }) {
  const parts = fileParts(member.relativePath)
  const name = parts.extension ? `${parts.stem}.${parts.extension}` : parts.stem
  const folder = parts.folder.replace(/\/$/, "")
  const created = member.contentCreated ? formatContentCreated(member.contentCreated) : null
  return (
    <div className="pointer-events-none flex w-full min-w-0 flex-col items-center gap-0.5 px-6 pb-2 text-center">
      <span className="pointer-events-auto flex max-w-full items-center justify-center gap-2" onClick={keepOpen()}>
        <DialogTitle className={member.resolved ? "resolved max-w-full truncate text-sm font-medium" : "max-w-full truncate text-sm font-medium"}>{name}</DialogTitle>
        {member.resolved && <span className="shrink-0 text-xs">Resolved</span>}
      </span>
      <p className="pointer-events-auto flex max-w-full items-center justify-center gap-1.5 text-xs text-muted-foreground" onClick={keepOpen()}>
        {folder && <span className="min-w-0 truncate">{folder}</span>}
        {folder && <span aria-hidden="true" className="shrink-0">·</span>}
        <span className="shrink-0">{memberFacts(member)}</span>
        {created && <span aria-hidden="true" className="shrink-0">·</span>}
        {created && <span className="shrink-0">{created}</span>}
      </p>
    </div>
  )
}

function Slide({
  member,
  active,
  failed,
  onError,
}: {
  member: Member
  active: boolean
  failed: boolean
  onError: () => void
}) {
  const videoRef = useRef<HTMLVideoElement>(null)
  useEffect(() => {
    const video = videoRef.current
    if (!video) return
    if (active) void video.play()?.catch(() => {})
    else video.pause()
  }, [active])

  const url = pictureUrl(member)
  return (
    <div
      data-current={active ? "true" : undefined}
      aria-hidden={active ? undefined : true}
      className="pointer-events-none relative h-full w-full shrink-0"
    >
      {isVideoPath(member.relativePath) ? (
        <video
          ref={videoRef}
          src={member.previewUrl ?? `/api/members/${member.id}/preview`}
          poster={member.thumbUrl ?? `/api/members/${member.id}/thumb`}
          controls
          playsInline
          className="pointer-events-auto absolute inset-y-0 inset-x-14 m-auto max-h-full max-w-full object-contain"
          onClick={keepOpen()}
        />
      ) : url && (
        <div className="pointer-events-none absolute inset-y-0 inset-x-14 flex items-center justify-center">
          {active && showsGeneratedPreview(member.relativePath) && (
            <span className="pointer-events-auto" onClick={keepOpen()}>
              <GeneratedTag />
            </span>
          )}
          {failed ? (
            <p className="pointer-events-auto" onClick={keepOpen()}>Preview unavailable</p>
          ) : (
            <img
              src={url}
              alt=""
              className="pointer-events-auto max-h-full max-w-full object-contain"
              onClick={keepOpen()}
              onError={onError}
            />
          )}
        </div>
      )}
    </div>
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
  if (showsGeneratedPreview(member.relativePath)) {
    return member.thumbUrl ?? `/api/members/${member.id}/thumb`
  }
  return member.previewUrl ?? `/api/members/${member.id}/preview`
}
