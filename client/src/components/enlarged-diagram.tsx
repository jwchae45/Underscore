import { useEffect, useLayoutEffect,useRef, useState, type SyntheticEvent } from "react"
import { useTranslation } from "react-i18next"
import { Dialog as DialogPrimitive } from "@base-ui/react/dialog"
import { X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Dialog, DialogOverlay, DialogPortal } from "@/components/ui/dialog"
import { ZoomInIcon, ZoomOutIcon } from "@/lib/icons"
import { DRAWING_BOX, type Drawing } from "@/lib/mermaid"
import { cn } from "@/lib/utils"
import { useAppStore } from "@/stores/app-store"
import { ZOOM_STEP } from "@/stores/reader-store"

const MIN_ZOOM = 0.3
const MAX_ZOOM = 5

const stop = (e: SyntheticEvent) => e.stopPropagation()

/** A diagram over the whole window. */
export function EnlargedDiagram({ drawing, onClose }: { drawing: Drawing; onClose: () => void }) {
  const { t } = useTranslation()
  const [zoom, setZoom] = useState(1)
  const view = useRef<HTMLDivElement>(null)
  /** The middle of the view, as shares of what is scrolled. */
  const middle = useRef<{ x: number; y: number } | null>(null)

  function zoomBy(factor: number) {
    const { scrollLeft, scrollTop, clientWidth, clientHeight, scrollWidth, scrollHeight } = view.current!
    middle.current = { x: (scrollLeft + clientWidth / 2) / scrollWidth, y: (scrollTop + clientHeight / 2) / scrollHeight }
    setZoom(Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom * factor)))
  }
  useLayoutEffect(() => {
    if (!middle.current) return
    const { clientWidth, clientHeight, scrollWidth, scrollHeight } = view.current!
    view.current!.scrollLeft = middle.current.x * scrollWidth - clientWidth / 2
    view.current!.scrollTop = middle.current.y * scrollHeight - clientHeight / 2
  }, [zoom])

  // The settings are in the window that this lies over.
  const isSettingsOpen = useAppStore((s) => s.settingsSection !== null)
  useEffect(() => {
    if (isSettingsOpen) onClose()
  }, [isSettingsOpen, onClose])

  return (
    // React passes the events of a portal on to the note, although it is elsewhere in the page.
    <div
      className="contents"
      onPointerDown={stop}
      onPointerMove={stop}
      onPointerUp={stop}
      onClick={stop}
      onDoubleClick={stop}
      onCopy={stop}
      onContextMenu={(e) => {
        // It does not get to the window either, where the menu of the browser is prevented.
        e.preventDefault()
        e.stopPropagation()
      }}
    >
      <Dialog open onOpenChange={(open) => !open && onClose()}>
        <DialogPortal>
          <DialogOverlay data-overlay />
          <DialogPrimitive.Popup
            data-overlay
            aria-label={t("mermaid.diagram")}
            className="light fixed inset-8 z-50 flex flex-col overflow-hidden rounded-2xl border bg-background text-body text-foreground shadow-2xl outline-none"
          >
            <div className="flex shrink-0 items-center justify-end gap-1 border-b px-3 py-2">
              <Button
                variant="ghost"
                size="icon"
                onClick={() => zoomBy(1 / ZOOM_STEP)}
                disabled={zoom <= MIN_ZOOM}
                title={t("mermaid.zoomOut")}
                aria-label={t("mermaid.zoomOut")}
              >
                <ZoomOutIcon />
              </Button>
              <span className="w-14 text-center tabular-nums" aria-live="polite">
                {Math.round(zoom * 100)}%
              </span>
              <Button
                variant="ghost"
                size="icon"
                onClick={() => zoomBy(ZOOM_STEP)}
                disabled={zoom >= MAX_ZOOM}
                title={t("mermaid.zoomIn")}
                aria-label={t("mermaid.zoomIn")}
              >
                <ZoomInIcon />
              </Button>
              <Button variant="ghost" size="icon" onClick={onClose} title={t("common.close")} aria-label={t("common.close")}>
                <X />
              </Button>
            </div>
            <div ref={view} className="thin-scroll flex min-h-0 flex-1 overflow-auto p-6">
              <div className="note-markdown m-auto shrink-0" style={{ width: drawing.width * zoom }}>
                <div
                  className={cn(DRAWING_BOX, "[&>svg]:block [&>svg]:max-w-none!")}
                  dangerouslySetInnerHTML={{ __html: drawing.svg }}
                />
              </div>
            </div>
          </DialogPrimitive.Popup>
        </DialogPortal>
      </Dialog>
    </div>
  )
}
