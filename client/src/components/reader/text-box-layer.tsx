import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type PointerEvent, type RefObject } from "react"
import { useTranslation } from "react-i18next"
import { Popover } from "@base-ui/react/popover"
import { Trash2 } from "lucide-react"
import { Formula } from "@/components/formula"
import { Dropdown } from "@/components/ui/dropdown"
import { IconButton } from "@/components/ui/icon-button"
import { Swatch } from "@/components/ui/swatch"
import { TextArea } from "@/components/ui/text-area"
import { textBoxMenu } from "@/lib/mark-menus"
import { FORMULA_BOX, TEXT_BOX, TEXT_COLORS } from "@/lib/note-look"
import { type Bounds, type Point, type TextBox } from "@/lib/types"
import { cn } from "@/lib/utils"
import { openMenu } from "@/stores/context-menu-store"
import { useReader, useReaderStore, type TextDraft } from "@/stores/reader-store"
import { inColumn, pageAt, type Metrics } from "./viewer-geometry"

const SIZES = [8, 9, 10, 11, 12, 14, 16, 20, 24, 32]
const MIN_WIDTH_PT = 24
/** As for the pages: a press that stays within it is a click. */
const DRAG_PX = 3

interface Props {
  metrics: Metrics
  scale: number
  invert: boolean
  toDocument: (x: number, y: number) => Point
  scroller: RefObject<HTMLElement | null>
}

/** Text that the user wrote onto the pages, and the one that is written now. */
export function TextBoxLayer(props: Props) {
  const boxes = useReaderStore((s) => s.textBoxes)
  const draft = useReaderStore((s) => s.textDraft)
  const draftNumber = useReaderStore((s) => s.textDraftNumber)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "list" ? s.pointed.id : null))
  return (
    <>
      {boxes
        .filter(({ id }) => id !== draft?.id)
        .map((box) => (
          <ShownText key={box.id} box={box} isPointed={box.id === pointedId} {...props} />
        ))}
      {draft && <WrittenText key={draftNumber} draft={draft} {...props} />}
    </>
  )
}

/** Black where nothing else is chosen, which is white on a paper that is shown inverted. */
const shownColor = (color: string | null, invert: boolean) => color ?? (invert ? "white" : "black")

function placed({ page, rect }: { page: number; rect: Bounds }, isFormula: boolean, metrics: Metrics, scale: number): CSSProperties {
  const { x, y } = inColumn(metrics.pages[page - 1], rect)
  return { left: x * scale, top: y * scale, width: isFormula ? undefined : rect.w, transform: `scale(${scale})` }
}

function ShownText({ box, isPointed, metrics, scale, invert, toDocument }: Props & { box: TextBox; isPointed: boolean }) {
  const { t } = useTranslation()
  const reader = useReader()
  const [held, setHeld] = useState<{ page: number; rect: Bounds } | null>(null)
  const grip = useRef<{ kind: "move" | "widen"; pressed: Point; from: Point; isMoving: boolean } | null>(null)
  const place = held ?? box

  const grab = (kind: "move" | "widen") => ({
    onPointerDown: (e: PointerEvent<HTMLElement>) => {
      if (e.button !== 0) return
      e.stopPropagation()
      e.currentTarget.setPointerCapture(e.pointerId)
      grip.current = { kind, pressed: { x: e.clientX, y: e.clientY }, from: toDocument(e.clientX, e.clientY), isMoving: false }
    },
    onPointerMove: (e: PointerEvent<HTMLElement>) => {
      const now = grip.current
      if (!now) return
      if (!now.isMoving && Math.hypot(e.clientX - now.pressed.x, e.clientY - now.pressed.y) < DRAG_PX) return
      now.isMoving = true
      const at = toDocument(e.clientX, e.clientY)
      const by = { x: at.x - now.from.x, y: at.y - now.from.y }
      const page = metrics.pages[box.page - 1]
      if (now.kind === "widen") {
        const w = Math.min(Math.max(MIN_WIDTH_PT, box.rect.w + by.x), page.w - box.rect.x)
        return setHeld({ page: box.page, rect: { ...box.rect, w } })
      }
      const corner = inColumn(page, box.rect)
      setHeld(onPageAt(metrics, { x: corner.x + by.x, y: corner.y + by.y }, box.rect))
    },
    onLostPointerCapture: () => {
      const now = grip.current
      grip.current = null
      if (!now) return
      if (!now.isMoving) return now.kind === "move" ? reader.getState().writeText(box) : undefined
      void store(now.kind)
    },
  })

  const shown = useRef<HTMLDivElement>(null)
  async function store(kind: "move" | "widen") {
    if (!held) return
    // The lines break elsewhere in another width.
    const h = kind === "widen" ? (shown.current?.offsetHeight ?? held.rect.h) : held.rect.h
    await reader.getState().storeText({ ...box, page: held.page, rect: { ...held.rect, h: Math.min(h, metrics.pages[held.page - 1].h - held.rect.y) } })
    setHeld(null)
  }

  return (
    <div
      ref={shown}
      data-overlay
      data-text-box={box.id}
      title={t("textboxes.hint")}
      className={cn(box.is_formula ? FORMULA_BOX : TEXT_BOX, "group absolute cursor-move select-none rounded-[1px] outline-1 outline-transparent hover:outline-sky-500", isPointed && "outline-2 outline-sky-500")}
      style={{ ...placed(place, box.is_formula, metrics, scale), fontSize: box.size_pt, color: shownColor(box.color, invert) }}
      onContextMenu={(e) => openMenu(e, textBoxMenu(reader, box, t))}
      {...grab("move")}
    >
      {box.is_formula ? (
        <Formula latex={box.text} isDisplay />
      ) : (
        <>
          {box.text}
          <div className="absolute inset-y-0 -right-[3px] w-[6px] cursor-ew-resize group-hover:bg-sky-500/60" {...grab("widen")} />
        </>
      )}
    </div>
  )
}

/** On the page that is there, and not beyond its edges. */
function onPageAt(metrics: Metrics, corner: Point, { w, h }: Bounds): { page: number; rect: Bounds } {
  const page = pageAt(metrics, corner.y + h / 2)
  const within = (at: number, size: number, all: number) => Math.max(0, Math.min(at, all - size))
  return { page: page.page, rect: { x: within(corner.x - page.x, w, page.w), y: within(corner.y - page.y, h, page.h), w, h } }
}

function WrittenText({ draft, metrics, scale, invert, scroller }: Props & { draft: TextDraft }) {
  const { t } = useTranslation()
  const reader = useReader()
  const update = useReaderStore((s) => s.updateText)
  const field = useRef<HTMLTextAreaElement>(null)
  const { rect, size_pt, color: chosen, text, is_formula } = draft
  const drawn = useRef<HTMLDivElement>(null)
  const frame = useRef<HTMLDivElement>(null)
  /** In a portal, so that no edge of the page cuts it off. */
  const bar = useRef<HTMLDivElement>(null)
  const startX = useRef(rect.x)

  // A text at the foot of the page moves up while it grows.
  useLayoutEffect(() => {
    const page = metrics.pages[draft.page - 1]
    const shown = is_formula ? drawn.current! : field.current!
    const h = shown.offsetHeight
    const w = is_formula ? Math.min(shown.offsetWidth, page.w) : rect.w
    // LaTeX that is half typed is shown as text, which can be much wider than the formula.
    const x = Math.max(0, Math.min(startX.current, page.w - w))
    const y = Math.max(0, Math.min(rect.y, page.h - h))
    if (h !== rect.h || w !== rect.w || y !== rect.y || x !== rect.x) update({ rect: { x, y, w, h: Math.min(h, page.h) } })
  }, [text, size_pt, rect.w])

  function atEnd() {
    const { length } = field.current!.value
    field.current!.setSelectionRange(length, length)
    return field.current
  }
  useEffect(() => {
    if (!is_formula) atEnd()!.focus({ preventScroll: true })
  }, [])

  function choose(look: Partial<TextDraft>) {
    update(look)
    // The menu gives the focus back to its button first.
    setTimeout(() => field.current?.focus({ preventScroll: true }))
  }

  const color = shownColor(chosen, invert)
  return (
    <div
      ref={frame}
      data-overlay
      className="absolute z-10 origin-top-left"
      style={placed(draft, is_formula, metrics, scale)}
      onBlur={(e) => {
        // To its own bar, a menu of it, or another window.
        const isKept = !document.hasFocus() || e.currentTarget.contains(e.relatedTarget) || bar.current?.contains(e.relatedTarget) || e.relatedTarget?.closest("[role=menu]")
        if (!isKept) void reader.getState().finishText()
      }}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || e.nativeEvent.isComposing) return
        e.stopPropagation()
        void reader.getState().finishText()
      }}
    >
      {/* It hears of Escape before the frame does. */}
      <Popover.Root open onOpenChange={(_, { reason }) => reason === "escape-key" && void reader.getState().finishText()}>
        <Popover.Portal>
          <Popover.Positioner
            anchor={frame}
            side="top"
            align="start"
            sideOffset={4}
            collisionBoundary={scroller.current ?? undefined}
            collisionPadding={8}
            className="z-40"
          >
            <Popover.Popup
              ref={bar}
              // As a dialog it would turn off the keys of the reader.
              role="toolbar"
              data-overlay
              // The field of a formula is in here, and can only be focused once this has its place.
              initialFocus={is_formula ? atEnd : false}
              finalFocus={false}
              className="w-max rounded-lg border bg-popover p-1 text-body text-popover-foreground shadow-lg"
              onMouseDown={(e) => e.target !== field.current && e.preventDefault()}
            >
              <div className="flex items-center gap-1">
                <Dropdown
                  label={t("textboxes.size")}
                  finalFocus={field}
                  sections={[SIZES.map((size) => ({ label: `${size} pt`, isChosen: size === size_pt, run: () => choose({ size_pt: size }) }))]}
                >
                  {size_pt} pt
                </Dropdown>
                <Swatch color={shownColor(null, invert)} label={t("textboxes.plain")} isChosen={chosen === null} onClick={() => choose({ color: null })} />
                {TEXT_COLORS.map(({ color, labelKey }) => (
                  <Swatch key={color} color={color} label={t(labelKey)} isChosen={chosen === color} onClick={() => choose({ color })} />
                ))}
                <AnyColor chosen={chosen} onChoose={(color) => update({ color })} />
                <IconButton size="row" isDestructive label={t("common.delete")} onClick={() => void reader.getState().deleteText(draft.id)}>
                  <Trash2 />
                </IconButton>
              </div>
              {is_formula && (
                <TextArea
                  ref={field}
                  rows={2}
                  value={text}
                  aria-label={t("textboxes.latex")}
                  placeholder={t("textboxes.latex")}
                  spellCheck={false}
                  onChange={(e) => update({ text: e.target.value })}
                  className="mt-1 max-h-40 w-0 min-w-full font-code"
                />
              )}
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
      {is_formula ? (
        <div ref={drawn} className={cn(FORMULA_BOX, "min-h-[1em] min-w-[1em] outline-1 outline-dashed outline-sky-500")} style={{ fontSize: size_pt, color }}>
          <Formula latex={text} isDisplay />
        </div>
      ) : (
        <textarea
          ref={field}
          rows={1}
          value={text}
          aria-label={t("textboxes.text")}
          spellCheck={false}
          onChange={(e) => update({ text: e.target.value })}
          className={cn(TEXT_BOX, "field-sizing-content block w-full resize-none overflow-hidden bg-transparent p-0 outline-1 outline-dashed outline-sky-500")}
          style={{ fontSize: size_pt, color, caretColor: color }}
        />
      )}
    </div>
  )
}

/** The palette of the browser. What was chosen there last fills the middle of the rainbow. */
function AnyColor({ chosen, onChoose }: { chosen: string | null; onChoose: (color: string) => void }) {
  const { t } = useTranslation()
  const isOwn = chosen !== null && !TEXT_COLORS.some(({ color }) => color === chosen)
  return (
    <label
      title={t("textboxes.anyColor")}
      className="flex size-row-target shrink-0 items-center justify-center rounded-md hover:bg-accent has-focus-visible:ring-2 has-focus-visible:ring-ring"
    >
      <span
        className={cn("flex size-icon items-center justify-center rounded-full", isOwn && "ring-2 ring-foreground ring-offset-2 ring-offset-popover")}
        style={{ background: "conic-gradient(red, yellow, lime, cyan, blue, magenta, red)" }}
      >
        {isOwn && <span className="size-1/2 rounded-full border border-white" style={{ background: chosen }} />}
      </span>
      <input
        type="color"
        aria-label={t("textboxes.anyColor")}
        value={chosen ?? "#000000"}
        onChange={(e) => onChoose(e.target.value)}
        className="sr-only"
      />
    </label>
  )
}
