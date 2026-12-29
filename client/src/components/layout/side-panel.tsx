import { useRef, useState, type ReactNode } from "react"
import { ErrorBoundary } from "@/components/error-boundary"
import { cn } from "@/lib/utils"

interface Props {
  side: "left" | "right"
  open: boolean
  initialWidth: number
  minWidth: number
  maxWidth: number | string
  onResized: (width: number) => void
  children: ReactNode
}

export function SidePanel({ side, open, initialWidth, minWidth, maxWidth, onResized, children }: Props) {
  const panelRef = useRef<HTMLElement>(null)
  const [width, setWidth] = useState(initialWidth)

  function drag(e: React.PointerEvent<HTMLDivElement>) {
    if (!panelRef.current || !e.currentTarget.hasPointerCapture(e.pointerId)) return
    const { left, right } = panelRef.current.getBoundingClientRect()
    setWidth(side === "left" ? e.clientX - left : right - e.clientX)
  }

  return (
    <aside
      ref={panelRef}
      className={cn("flex shrink-0", side === "right" && "flex-row-reverse")}
      style={open ? { width, minWidth, maxWidth } : undefined}
    >
      <div hidden={!open} className="min-w-0 flex-1 overflow-hidden">
        <ErrorBoundary>{children}</ErrorBoundary>
      </div>
      {open && (
        <div
          role="separator"
          aria-orientation="vertical"
          className="w-1.5 shrink-0 cursor-col-resize touch-none bg-border/40 transition-colors hover:bg-primary/30 active:bg-primary/40"
          onPointerDown={(e) => {
            e.preventDefault()
            e.currentTarget.setPointerCapture(e.pointerId)
          }}
          onPointerMove={drag}
          onLostPointerCapture={() => panelRef.current && onResized(panelRef.current.offsetWidth)}
        />
      )}
    </aside>
  )
}
