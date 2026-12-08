import { createContext, useContext, useState, type ReactNode } from "react"
import { createPortal } from "react-dom"
import { ScrollArea } from "@/components/ui/scroll-area"

const outsideColumn = Symbol("outside-column")
const ColumnActionsSlot = createContext<HTMLElement | null | typeof outsideColumn>(outsideColumn)

export function ColumnActions({ children }: { children: ReactNode }) {
  const slot = useContext(ColumnActionsSlot)
  if (slot === outsideColumn) return children
  if (!slot) return null
  return createPortal(children, slot)
}

export function Column({
  label,
  title,
  meta,
  scroll = false,
  actions,
  children,
}: {
  label: string
  title: string
  meta?: string
  scroll?: boolean
  actions?: ReactNode
  children: ReactNode
}) {
  const [slot, setSlot] = useState<HTMLDivElement | null>(null)
  const body = scroll ? (
    <ScrollArea className="min-h-0 min-w-0 flex-1">
      <div className="min-w-0 max-w-full">{children}</div>
    </ScrollArea>
  ) : (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">{children}</div>
  )
  return (
    <section aria-label={label} className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden bg-background">
      <header className="flex shrink-0 items-center justify-between gap-3 border-b px-3 py-2.5 sm:px-4">
        <h2 className="shrink-0 text-sm font-medium tracking-tight">{title}</h2>
        <div className="flex min-w-0 items-center justify-end gap-3">
          {actions}
          <div ref={setSlot} className="flex min-w-0 items-center empty:hidden" />
          {meta && <p className="min-w-0 truncate text-xs text-muted-foreground">{meta}</p>}
        </div>
      </header>
      <ColumnActionsSlot.Provider value={slot}>{body}</ColumnActionsSlot.Provider>
    </section>
  )
}
