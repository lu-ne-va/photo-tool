import type { ReactNode } from "react"
import { ScrollArea } from "@/components/ui/scroll-area"

export function Column({
  label,
  title,
  meta,
  scroll = false,
  children,
}: {
  label: string
  title: string
  meta?: string
  scroll?: boolean
  children: ReactNode
}) {
  const body = scroll ? (
    <ScrollArea className="min-h-0 min-w-0 flex-1">
      <div className="min-w-0 max-w-full">{children}</div>
    </ScrollArea>
  ) : (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">{children}</div>
  )
  return (
    <section aria-label={label} className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden bg-background">
      <header className="flex shrink-0 items-baseline justify-between gap-3 border-b px-3 py-2.5 sm:px-4">
        <h2 className="shrink-0 text-sm font-medium tracking-tight">{title}</h2>
        {meta && <p className="min-w-0 truncate text-xs text-muted-foreground">{meta}</p>}
      </header>
      {body}
    </section>
  )
}
