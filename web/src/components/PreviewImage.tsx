import { useState } from "react"

export function PreviewImage({ src, className }: { src: string; className?: string }) {
  const [failed, setFailed] = useState(false)
  if (failed) {
    return (
      <span className={`flex items-center justify-center bg-muted px-1 text-center text-[10px] leading-tight text-muted-foreground ${className ?? ""}`}>
        No preview
      </span>
    )
  }
  return <img src={src} alt="" className={className} onError={() => setFailed(true)} />
}
