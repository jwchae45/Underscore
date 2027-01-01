import { useEffect, useRef, type PointerEvent, type ReactNode, type RefObject } from "react"
import { useTranslation } from "react-i18next"
import { Tooltip } from "@base-ui/react/tooltip"
import { Check, X } from "lucide-react"
import { isTextInput } from "@/lib/keyboard"
import type { Bounds, Point } from "@/lib/types"
import type { PageBox } from "./viewer-geometry"

const MIN_PT = 4
/** How many pixels an arrow key moves, with and without Shift. */
const STEP_PX = 1
const LARGE_STEP_PX = 10

/** Which sides follow the pointer: -1 the left or upper one, 1 the right or lower one. */
type Grip = { x: -1 | 0 | 1; y: -1 | 0 | 1 }
const EDGES: (Grip & { className: string })[] = [
  { x: 0, y: -1, className: "inset-x-0 -top-1.5 h-3 cursor-ns-resize" },
  { x: 0, y: 1, className: "inset-x-0 -bottom-1.5 h-3 cursor-ns-resize" },
  { x: -1, y: 0, className: "inset-y-0 -left-1.5 w-3 cursor-ew-resize" },
  { x: 1, y: 0, className: "inset-y-0 -right-1.5 w-3 cursor-ew-resize" },
]
const CORNERS: (Grip & { className: string })[] = [
  { x: -1, y: -1, className: "-left-2 -top-2 cursor-nwse-resize" },
  { x: 1, y: -1, className: "-right-2 -top-2 cursor-nesw-resize" },
  { x: -1, y: 1, className: "-bottom-2 -left-2 cursor-nesw-resize" },
  { x: 1, y: 1, className: "-bottom-2 -right-2 cursor-nwse-resize" },
]
const ARROWS: Record<string, Point> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
}

const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(value, max))

function moved(region: Bounds, by: Point, page: PageBox): Bounds {
  return { ...region, x: clamp(region.x + by.x, 0, page.w - region.w), y: clamp(region.y + by.y, 0, page.h - region.h) }
}

function resized(region: Bounds, { x, y }: Grip, by: Point, page: PageBox): Bounds {
  let [left, top, right, bottom] = [region.x, region.y, region.x + region.w, region.y + region.h]
  if (x < 0) left = clamp(left + by.x, 0, right - MIN_PT)
  if (x > 0) right = clamp(right + by.x, left + MIN_PT, page.w)
  if (y < 0) top = clamp(top + by.y, 0, bottom - MIN_PT)
  if (y > 0) bottom = clamp(bottom + by.y, top + MIN_PT, page.h)
  return { x: left, y: top, w: right - left, h: bottom - top }
}

interface Props {
  region: Bounds
  page: PageBox
  scale: number
  /** The pages. A press on them outside of the region finishes and does nothing else. */
  scroller: RefObject<HTMLElement | null>
  onChange: (region: Bounds) => void
  onFinish: () => void
  onCancel: () => void
  /** What Delete does, when it can be removed. */
  onRemove?: () => void
  /** Next to the keys. */
  actions?: ReactNode
}

/** The part of a page that is cut out, until it fits. */
export function RegionEditor(props: Props) {
  const { t } = useTranslation()
  const { region, page, scale } = props
  const frame = useRef<HTMLDivElement>(null)
  const bar = useRef<HTMLDivElement>(null)
  const cancel = useRef<HTMLDivElement>(null)
  const grip = useRef<{ kind: Grip | "move"; from: Point; region: Bounds } | null>(null)
  const latest = useRef(props)
  latest.current = props

  useEffect(() => {
    // Before anything else hears of it: the button of the tool may have the focus, and Enter would press it.
    function onKeyDown(e: KeyboardEvent) {
      const { region, page, scale, onChange, onFinish, onCancel, onRemove } = latest.current
      if (isTextInput(e.target)) return
      const arrow = ARROWS[e.key]
      if (onRemove && (e.key === "Delete" || e.key === "Backspace")) {
        e.preventDefault()
        e.stopImmediatePropagation()
        return onRemove()
      }
      if (!arrow && e.key !== "Enter" && e.key !== "Escape") return
      e.preventDefault()
      e.stopImmediatePropagation()
      if (e.key === "Enter") return onFinish()
      if (e.key === "Escape") return onCancel()
      const step = (e.shiftKey ? LARGE_STEP_PX : STEP_PX) / scale
      const by = { x: arrow.x * step, y: arrow.y * step }
      onChange(e.ctrlKey || e.metaKey ? resized(region, { x: 1, y: 1 }, by, page) : moved(region, by, page))
    }
    function onPointerDown(e: globalThis.PointerEvent) {
      const { scroller, onFinish } = latest.current
      const target = e.target as Element
      if (e.button !== 0 || [frame, bar, cancel].some(({ current }) => current?.contains(target))) return
      const pages = scroller.current
      const isOnScrollbar = target === pages && (e.offsetX > pages.clientWidth || e.offsetY > pages.clientHeight)
      if (isOnScrollbar) return
      if (pages?.contains(target)) e.stopPropagation()
      onFinish()
    }
    window.addEventListener("keydown", onKeyDown, true)
    window.addEventListener("pointerdown", onPointerDown, true)
    return () => {
      window.removeEventListener("keydown", onKeyDown, true)
      window.removeEventListener("pointerdown", onPointerDown, true)
    }
  }, [])

  const hold = (kind: Grip | "move") => ({
    onPointerDown: (e: PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return
      e.stopPropagation()
      e.currentTarget.setPointerCapture(e.pointerId)
      grip.current = { kind, from: { x: e.clientX, y: e.clientY }, region }
    },
    onPointerMove: (e: PointerEvent<HTMLDivElement>) => {
      const held = grip.current
      if (!held) return
      const by = { x: (e.clientX - held.from.x) / scale, y: (e.clientY - held.from.y) / scale }
      props.onChange(held.kind === "move" ? moved(held.region, by, page) : resized(held.region, held.kind, by, page))
    },
    onLostPointerCapture: () => {
      grip.current = null
    },
  })

  // A region can reach beyond the view, and what is to be pressed may not.
  const placing = {
    anchor: frame,
    sideOffset: 12,
    collisionBoundary: props.scroller.current ?? undefined,
    collisionPadding: 12,
    collisionAvoidance: { side: "shift", align: "shift" },
    className: "pointer-events-none z-40",
  } as const

  return (
    <div
      ref={frame}
      data-overlay
      className="absolute touch-none outline-2 outline-sky-500"
      style={{
        left: (page.x + region.x) * scale,
        top: (page.y + region.y) * scale,
        width: region.w * scale,
        height: region.h * scale,
        zIndex: 40,
        boxShadow: "0 0 0 100vmax rgba(0, 0, 0, 0.4)",
      }}
    >
      <div className="absolute inset-0 cursor-move" {...hold("move")} />
      {EDGES.map(({ className, ...sides }) => (
        <div key={className} className={`absolute ${className}`} {...hold(sides)} />
      ))}
      {CORNERS.map(({ className, ...sides }) => (
        <div key={className} className={`absolute size-4 rounded-full border-2 border-white bg-sky-500 shadow ${className}`} {...hold(sides)} />
      ))}
      <Tooltip.Root open>
        <Tooltip.Portal>
          <Tooltip.Positioner side="bottom" align="start" {...placing}>
            <Tooltip.Popup ref={bar} data-overlay className="flex select-none flex-col items-start gap-2">
              <p className="rounded-md bg-foreground px-3 py-1.5 text-label text-background">{t("captures.keys")}</p>
              {props.actions && <div className="pointer-events-auto flex gap-2">{props.actions}</div>}
            </Tooltip.Popup>
          </Tooltip.Positioner>
        </Tooltip.Portal>
      </Tooltip.Root>
      <Tooltip.Root open>
        <Tooltip.Portal>
          <Tooltip.Positioner side="top" align="end" {...placing}>
            <Tooltip.Popup ref={cancel} data-overlay className="pointer-events-auto flex gap-2">
              <button
                type="button"
                onClick={props.onFinish}
                aria-label={t("common.ok")}
                className="flex h-row-target select-none items-center gap-1.5 rounded-md bg-background px-2.5 text-label font-medium text-foreground shadow-lg hover:bg-accent"
              >
                Enter
                <Check className="size-icon text-emerald-600" />
              </button>
              <button
                type="button"
                onClick={props.onCancel}
                aria-label={t("common.cancel")}
                className="flex h-row-target select-none items-center gap-1.5 rounded-md bg-background px-2.5 text-label font-medium text-foreground shadow-lg hover:bg-accent"
              >
                Esc
                <X className="size-icon text-destructive" />
              </button>
            </Tooltip.Popup>
          </Tooltip.Positioner>
        </Tooltip.Portal>
      </Tooltip.Root>
    </div>
  )
}
