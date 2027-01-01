import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent } from "react"
import { useTranslation } from "react-i18next"
import { EyeOff } from "lucide-react"
import { captureMenu } from "@/lib/mark-menus"
import { openMenu } from "@/stores/context-menu-store"
import * as api from "@/lib/api"
import { snap, usePixelRatio } from "@/lib/device-pixels"
import { isPaperInverted } from "@/lib/paper-rendering"
import type { Bounds, Capture, Point } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useSettings } from "@/stores/app-store"
import { usePane, usePaneStore, useReader, useReaderStore } from "@/stores/reader-store"
import { fitWindow, zoomWindow, type Area } from "./capture-geometry"
import { PaperInversion } from "./paper-inversion"
import { useRegionPicture } from "./region-picture"

const SETTLE_MS = 250
const NOTCH_ZOOM = 1.05
/** The most that one event of a trackpad pinch counts for. */
const PINCH_PX = 200 * Math.log(NOTCH_ZOOM)

/** Where a drag of the window or its corner began. */
interface Grip {
  pointer: Point
  window: Bounds
}

function CaptureWindow({
  capture,
  area,
  order,
  isPointed,
  onRaise,
}: {
  capture: Capture
  area: Area
  order: number
  /** In the list. */
  isPointed: boolean
  onRaise: () => void
}) {
  const { t } = useTranslation()
  const reader = useReader()
  const reloadMarks = useReaderStore((s) => s.reloadMarks)
  const point = useReaderStore((s) => s.point)
  const pane = usePane()
  const focusPane = usePaneStore((s) => s.focus)
  const invert = isPaperInverted(useSettings())
  const frame = useRef<HTMLDivElement>(null)
  const grip = useRef<Grip | null>(null)
  const [held, setHeld] = useState<Bounds | null>(null)
  const { paper_key, page, region } = capture
  const ratio = region.w / region.h
  const shown = fitWindow(held ?? capture.window, ratio, area)

  // Stored once it rests, and also when it goes away before that.
  const unsaved = useRef<Bounds | null>(null)
  unsaved.current = held
  useEffect(() => {
    if (!held) return
    const save = async () => {
      await api.setCaptureWindow(capture.id, held)
      await reloadMarks()
      setHeld((now) => (now === held ? null : now))
    }
    const timer = setTimeout(() => void save(), SETTLE_MS)
    return () => clearTimeout(timer)
  }, [held])
  useEffect(
    () => () => {
      if (unsaved.current) void api.setCaptureWindow(capture.id, unsaved.current)
    },
    [],
  )

  const pixelRatio = usePixelRatio()
  const renderScale = (shown.w / region.w) * pixelRatio
  const { ref: picture, isDrawn } = useRegionPicture({
    paperKey: paper_key,
    page,
    region,
    renderScale,
    settleMs: SETTLE_MS,
  })

  const zoom = useRef((_: WheelEvent) => {})
  zoom.current = (e) => {
    e.preventDefault()
    const corner = frame.current!.getBoundingClientRect()
    const at = { x: shown.x + e.clientX - corner.left, y: shown.y + e.clientY - corner.top }
    const pinched = Math.max(-PINCH_PX, Math.min(PINCH_PX, e.deltaY))
    const factor = e.ctrlKey || e.metaKey ? Math.exp(-pinched / 100) : NOTCH_ZOOM ** -Math.sign(e.deltaY)
    setHeld((now) => zoomWindow(now ?? shown, factor, at, area))
  }
  useEffect(() => {
    const element = frame.current!
    const onWheel = (e: WheelEvent) => zoom.current(e)
    element.addEventListener("wheel", onWheel, { passive: false })
    return () => element.removeEventListener("wheel", onWheel)
  }, [])

  const grab = (kind: "move" | "resize") => ({
    onPointerDown: (e: PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0 || e.target !== e.currentTarget) return
      e.currentTarget.setPointerCapture(e.pointerId)
      grip.current = { pointer: { x: e.clientX, y: e.clientY }, window: shown }
    },
    onPointerMove: (e: PointerEvent<HTMLDivElement>) => {
      const from = grip.current
      if (!from || e.target !== e.currentTarget) return
      const dx = e.clientX - from.pointer.x
      const dy = e.clientY - from.pointer.y
      const { x, y, w, h } = from.window
      if (kind === "move") return setHeld(fitWindow({ x: x + dx, y: y + dy, w, h }, ratio, area))
      // The corner moves along the diagonal, and no further than the workspace reaches from the opposite corner.
      const wider = (ratio * (dx * ratio + dy)) / (ratio * ratio + 1)
      setHeld(fitWindow({ x, y, w: Math.min(w + wider, area.w - x, (area.h - y) * ratio), h }, ratio, area))
    },
    onLostPointerCapture: () => {
      grip.current = null
    },
  })

  return (
    <div
      ref={frame}
      role="group"
      tabIndex={0}
      aria-label={capture.name}
      title={capture.name}
      className={cn(
        invert ? "dark" : "light",
        "pointer-events-auto absolute isolate cursor-grab touch-none select-none overflow-hidden rounded-md shadow-xl outline-none ring-1 ring-border focus-visible:ring-2 focus-visible:ring-ring active:cursor-grabbing",
        isPointed && "ring-2 ring-foreground",
      )}
      style={{
        left: snap(shown.x, pixelRatio),
        top: snap(shown.y, pixelRatio),
        width: snap(shown.w, pixelRatio),
        height: snap(shown.h, pixelRatio),
        zIndex: order,
        background: "white",
      }}
      onPointerEnter={() => point("paper", capture.id)}
      onPointerLeave={() => point("paper", null)}
      onFocus={onRaise}
      onPointerDownCapture={() => {
        focusPane(pane)
        onRaise()
      }}
      onContextMenu={(e) => openMenu(e, captureMenu(reader, capture, t))}
      {...grab("move")}
    >
      <canvas ref={picture} width={0} height={0} className="pointer-events-none size-full" />
      {!isDrawn && <div className="pointer-events-none absolute inset-0 animate-pulse bg-muted" />}
      {invert && <PaperInversion paperKey={paper_key} page={page} view={region} />}
      <button
        type="button"
        onClick={() => void api.setCaptureVisible(capture.id, false).then(reloadMarks)}
        className="absolute right-1 top-1 flex size-row-target items-center justify-center rounded-md bg-background/80 text-muted-foreground hover:bg-background hover:text-foreground"
        title={t("captures.hide")}
        aria-label={t("captures.hide")}
      >
        <EyeOff className="size-icon" />
      </button>
      <div
        className="absolute bottom-0 right-0 size-icon cursor-nwse-resize"
        style={{ background: "linear-gradient(135deg, transparent 50%, rgba(0,0,0,0.35) 50%)" }}
        {...grab("resize")}
      />
    </div>
  )
}

export function CaptureWindows() {
  const captures = useReaderStore((s) => s.captures)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "list" ? s.pointed.id : null))
  const layer = useRef<HTMLDivElement>(null)
  const [area, setArea] = useState<Area | null>(null)
  /** The windows that were brought to the front, the last one on top. */
  const [raised, setRaised] = useState<string[]>([])

  useLayoutEffect(() => {
    const element = layer.current!
    const measure = () => setArea({ w: element.clientWidth, h: element.clientHeight })
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  return (
    <div ref={layer} className="pointer-events-none absolute inset-0 z-30 overflow-hidden">
      {area &&
        captures
          .filter((capture) => capture.visible)
          .map((capture) => (
            <CaptureWindow
              key={capture.id}
              capture={capture}
              area={area}
              order={capture.id === pointedId ? raised.length + 1 : raised.indexOf(capture.id) + 1}
              isPointed={capture.id === pointedId}
              onRaise={() => setRaised((ids) => [...ids.filter((id) => id !== capture.id), capture.id])}
            />
          ))}
    </div>
  )
}
