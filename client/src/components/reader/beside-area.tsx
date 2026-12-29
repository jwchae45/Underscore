import { useRef, type AriaRole, type ReactNode, type RefObject } from "react"
import { Popover } from "@base-ui/react/popover"
import type { Bounds } from "@/lib/types"
import { cn } from "@/lib/utils"

interface Props {
  /** What it belongs to, in pixels of the column. */
  area: Bounds
  scroller: RefObject<HTMLElement | null>
  /** As a dialog, which the library makes of it, it would turn off the keys of the reader. */
  role: AriaRole
  label?: string
  width?: number
  className?: string
  children: ReactNode
}

/** Below an area of the pages, or above it where there is more room, and always inside of the view. */
export function BesideArea({ area, scroller, role, label, width, className, children }: Props) {
  const frame = useRef<HTMLDivElement>(null)
  return (
    <>
      <div ref={frame} className="pointer-events-none absolute" style={{ left: area.x, top: area.y, width: area.w, height: area.h }} />
      {/* Escape and a press elsewhere are for the page, which takes it away. */}
      <Popover.Root
        open
        onOpenChange={(_, details) => {
          details.cancel()
          details.allowPropagation()
        }}
      >
        {/* In there the wheel moves the pages also over it. */}
        <Popover.Portal container={scroller}>
          <Popover.Positioner
            anchor={frame}
            side="bottom"
            align="start"
            sideOffset={6}
            collisionBoundary={scroller.current ?? undefined}
            collisionPadding={8}
            // Above or below one that fills the view there is no room, so it stands on it.
            collisionAvoidance={{ side: area.h > (scroller.current?.clientHeight ?? 0) / 2 ? "shift" : "flip" }}
            className="z-30"
          >
            <Popover.Popup
              role={role}
              aria-label={label}
              data-overlay
              initialFocus={false}
              finalFocus={false}
              className={cn("max-h-(--available-height) max-w-(--available-width) cursor-auto border bg-popover text-popover-foreground", className)}
              style={{ width }}
            >
              {children}
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </>
  )
}
