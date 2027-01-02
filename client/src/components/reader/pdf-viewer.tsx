import { cloneElement, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { Copy, Languages, Sigma, SpellCheck, Trash2, Undo2 } from "lucide-react"
import * as api from "@/lib/api"
import { Button } from "@/components/ui/button"
import { NoteIcon, OpenPaperIcon, ZoomInIcon, ZoomOutIcon } from "@/lib/icons"
import { snap, usePixelRatio } from "@/lib/device-pixels"
import { isImeComposing, isTextInput } from "@/lib/keyboard"
import { shortcutOf, type Shortcut } from "@/lib/shortcuts"
import type { CitationLocation, Highlight, PageArea, Palette, PaperView, Point, Reference } from "@/lib/types"
import { highlightMenu } from "@/lib/mark-menus"
import { outputsOf } from "@/lib/extraction"
import { cn } from "@/lib/utils"
import { keepPlace, takePlace } from "@/lib/way-back"
import { useAppStore, useCanTranslate, type CitedAs } from "@/stores/app-store"
import { openMenu, SEPARATOR, type MenuEntry } from "@/stores/context-menu-store"
import { MAX_SCALE, MIN_SCALE, usePane, usePaneStore, useReader, useReaderStore, ZOOM_STEP, type JumpTarget, type Place } from "@/stores/reader-store"
import { useTranslationStore } from "@/stores/translation-store"
import { CitationPopover } from "./citation-popover"
import { CorrectionMarks } from "./correction-marks"
import { FigureRegions } from "./figure-regions"
import { copyWhenThere } from "@/components/ui/copy-button"
import { FormulaCard } from "./formula-card"
import { FormulaMarks } from "./formula-marks"
import { TextBoxLayer } from "./text-box-layer"
import { TranslationCard } from "./translation-card"
import { HighlightToolbar } from "./highlight-toolbar"
import { LinkPreview } from "./link-preview"
import { PageQueue } from "./page-queue"
import { printedOn, type PageText, type TextRange } from "./page-text"
import { PdfPage } from "./pdf-page"
import { RegionEditor } from "./region-editor"
import { StickyNoteLayer } from "./sticky-note-layer"
import { usePageGestures, type Callout, type Cited } from "./use-page-gestures"
import {
  contains,
  centerOf,
  buildMetrics,
  frame,
  inColumn,
  joinParts,
  union,
  GUTTER,
  mostVisiblePage,
  overhang,
  pageAt,
  shapeBounds,
  visibleRange,
  type PageRange,
} from "./viewer-geometry"

/** How far beyond the edges of the view pages are drawn ahead, in heights of the view. */
const PRERENDER = 2
/** How long the scale has to stand still until pages that are not on the screen are drawn with it. */
const SETTLE_MS = 220
/** How long the view has to stand still to count as the place that is read. */
const REST_MS = 1000
/** With Ctrl held, two fingers scrolling on a touchpad send steps smaller than the notch of a wheel. */
const NOTCH_PX = 30
const zoomIn = (scale: number) => scale * ZOOM_STEP
const ZOOMS: Partial<Record<Shortcut, number | ((scale: number) => number)>> = {
  zoomIn,
  zoomOut: (scale) => scale / ZOOM_STEP,
  zoomReset: 1,
}
/** The buttons at the side of a mouse. */
const WAY_BUTTONS: Record<number, "back" | "ahead"> = { 3: "back", 4: "ahead" }
const NO_HIGHLIGHTS: Highlight[] = []

const citedAs = ({ cited, raw_string }: Reference): CitedAs => ({
  workId: cited?.openalex_id ?? null,
  title: cited?.title ?? raw_string,
})

function byPage<T extends { page: number }>(items: T[]): Map<number, T[]> {
  const pages = new Map<number, T[]>()
  for (const item of items) pages.set(item.page, [...(pages.get(item.page) ?? []), item])
  return pages
}

/** Whether the Ctrl key itself is down. The wheel events of a touchpad pinch have `ctrlKey` set without it. */
function useControlKey() {
  const isDown = useRef(false)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Control") isDown.current = e.type === "keydown"
    }
    const onBlur = () => {
      isDown.current = false
    }
    window.addEventListener("keydown", onKey, true)
    window.addEventListener("keyup", onKey, true)
    window.addEventListener("blur", onBlur)
    return () => {
      window.removeEventListener("keydown", onKey, true)
      window.removeEventListener("keyup", onKey, true)
      window.removeEventListener("blur", onBlur)
    }
  }, [])
  return isDown
}

interface Props {
  paper: PaperView
  /** Where it was left the last time. */
  place: Place | null
  onRest: (place: Place) => void
  palette: Palette
  invert: boolean
}

export function PdfViewer({ paper, place: left, onRest, palette, invert }: Props) {
  const { t } = useTranslation()
  const reader = useReader()
  const scroller = useRef<HTMLDivElement>(null)
  const column = useRef<HTMLDivElement>(null)
  const calloutRef = useRef<HTMLDivElement>(null)
  const linkRef = useRef<HTMLDivElement>(null)
  const scale = useReaderStore((s) => s.scale)
  const setScale = useReaderStore((s) => s.setScale)
  const setFitWanted = useReaderStore((s) => s.setFitWanted)
  const tool = useReaderStore((s) => s.tool)
  const setTool = useReaderStore((s) => s.setTool)
  const colorId = useReaderStore((s) => s.colorId)
  const allHighlights = useReaderStore((s) => s.highlights)
  const hiddenColors = useReaderStore((s) => s.hiddenColors)
  const allNotes = useReaderStore((s) => s.notes)
  const selectedId = useReaderStore((s) => s.selectedHighlightId)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "list" ? s.pointed.id : null))
  const selectHighlight = useReaderStore((s) => s.selectHighlight)
  const deleteHighlight = useReaderStore((s) => s.deleteHighlight)
  const undo = useReaderStore((s) => s.undo)
  const redo = useReaderStore((s) => s.redo)
  const setCurrentPage = useReaderStore((s) => s.setCurrentPage)
  const setPlace = useReaderStore((s) => s.setPlace)
  const setViewportWidth = useReaderStore((s) => s.setViewportWidth)
  const jump = useReaderStore((s) => s.jump)
  const openWork = useAppStore((s) => s.openWork)
  const cut = useReaderStore((s) => s.cut)
  const setCut = useReaderStore((s) => s.setCut)
  const fixing = useReaderStore((s) => s.fixing)
  const setFixing = useReaderStore((s) => s.setFixing)
  const finishFixing = useReaderStore((s) => s.finishFixing)
  const resetFixing = useReaderStore((s) => s.resetFixing)
  const references = useReaderStore((s) => s.references)
  const found = useReaderStore((s) => s.found)
  const setFound = useReaderStore((s) => s.setFound)

  const [queue] = useState(() => new PageQueue())
  const [texts] = useState(() => new Map<number, PageText>())
  const [attempt, setAttempt] = useState(0)
  // A paper that ended the program that reads it is read again only after it was opened anew.
  const readAgain = useCallback(async () => {
    await api.paperOpen(paper.paper_key).catch(() => {})
    setAttempt((n) => n + 1)
  }, [paper.paper_key])
  const [near, setNear] = useState<PageRange>(queue.visible)
  const pixelRatio = usePixelRatio()

  const metrics = useMemo(() => buildMetrics(paper.pages, paper.page_gap), [paper.pages, paper.page_gap])
  const notes = useMemo(() => allNotes.filter((note) => note.visible), [allNotes])
  const reach = useMemo(() => overhang(metrics, notes), [metrics, notes])
  const highlights = useMemo(
    () => byPage(allHighlights.filter((h) => !hiddenColors.has(h.color_id))),
    [allHighlights, hiddenColors],
  )
  const { citation_locations: citations, bibliography, links: allLinks } = outputsOf(paper)
  const matches = useReaderStore((s) => s.matches)
  /** The formula whose LaTeX is shown next to it. */
  const [asked, setAsked] = useState<PageArea | null>(null)
  const scanned = useReaderStore((s) => s.scanned)
  const scans = useMemo(() => new Map(scanned.map((scan) => [scan.page, scan])), [scanned])
  const links = useMemo(() => byPage(allLinks), [allLinks])
  const callouts = useMemo(
    () =>
      byPage(
        citations.flatMap((citation): Callout[] => {
          const all = joinParts(citation.boxes)
          return all.map((box) => ({ ...box, all, citation }))
        }),
      ),
    [citations],
  )
  const referencesOf = (places: CitationLocation[]) =>
    places.flatMap(({ reference_ordinal }) => bibliography.find(({ ordinal }) => ordinal === reference_ordinal) ?? [])
  const ownOf = ({ own }: Cited) => referencesOf(own.map(({ citation }) => citation))
  const openEach = (cited: Reference[], besides: boolean): MenuEntry[] =>
    cited.map((reference) => {
      const label = reference.cited?.title ?? reference.parsed?.title ?? reference.raw_string
      return { kind: "action", label, icon: OpenPaperIcon, run: () => openWork(citedAs(reference), besides) }
    })

  const toDocument = useCallback(
    (x: number, y: number): Point => {
      const { left, top, width } = column.current!.getBoundingClientRect()
      const shown = width / metrics.columnWidth
      return { x: (x - left) / shown, y: (y - top) / shown }
    },
    [metrics],
  )

  const {
    draft,
    selection,
    cited,
    link,
    cursor,
    follow,
    cancel,
    thingsAt,
    highlightSelection,
    createNote,
    finishCut,
    handlers,
  } = usePageGestures({
    paperKey: paper.paper_key,
    metrics,
    texts,
    highlights,
    callouts,
    links,
    onAskFormula: setAsked,
    onCorrect: (e, place) => {
      const { correctScan } = reader.getState()
      openMenu(e, [
        { kind: "action", label: t("correction.useCorrected"), icon: SpellCheck, run: () => correctScan(place, true) },
        { kind: "action", label: t("correction.useRead"), icon: SpellCheck, run: () => correctScan(place, false) },
      ])
    },
    onOpenCited: (e, cited) => {
      const own = ownOf(cited)
      if (own.length > 1) openMenu(e, openEach(own, true))
      else if (own.length === 1) void openWork(citedAs(own[0]), true)
    },
    toDocument,
    scroller,
    column,
  })

  const track = useCallback(() => {
    const view = scroller.current!
    const { left, top } = view.getBoundingClientRect()
    const from = toDocument(left, top).y
    const to = toDocument(left, top + view.clientHeight).y
    queue.visible = visibleRange(metrics, from, to)
    const ahead = PRERENDER * (to - from)
    const next = visibleRange(metrics, from - ahead, to + ahead)
    setNear((now) => (now.first === next.first && now.last === next.last ? now : next))
    setCurrentPage(mostVisiblePage(metrics, from, to))
    const placeAt = (y: number) => {
      const page = pageAt(metrics, y)
      return { page: page.page, y: y - page.y }
    }
    const isAtEnd = view.scrollTop + view.clientHeight >= view.scrollHeight - 1
    // A heading that was jumped to stands one gutter below the edge.
    setPlace(placeAt(toDocument(left, top + 2 * GUTTER).y), isAtEnd ? placeAt(to) : null)
  }, [metrics, queue, toDocument, setCurrentPage, setPlace])

  /** Where on the screen that point is, when it is not the middle of the view. */
  const zoomedAt = useRef<Point | null>(null)
  useLayoutEffect(() => {
    const view = scroller.current!
    const measure = () => {
      const { left, top } = view.getBoundingClientRect()
      // The line at the top stays, since another height of the view has another line in its middle.
      zoomedAt.current = { x: left + view.clientWidth / 2, y: top }
      setViewportWidth(view.clientWidth)
      zoomedAt.current = null
      track()
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(view)
    return () => observer.disconnect()
  }, [track, setViewportWidth])

  // The point that stays where it is while the scale or the space around the pages changes. It is measured before the
  // change is drawn, which is when the store tells of it.
  const held = useRef<{ screen: Point; document: Point } | null>(null)
  const isControlDown = useControlKey()
  useLayoutEffect(
    () =>
      reader.subscribe((now, before) => {
        if (now.scale !== before.scale) queue.holdBack(SETTLE_MS)
        else if (now.notes === before.notes) return
        const view = scroller.current!
        const { left, top } = view.getBoundingClientRect()
        const screen = zoomedAt.current ?? { x: left + view.clientWidth / 2, y: top + view.clientHeight / 2 }
        held.current = { screen, document: toDocument(screen.x, screen.y) }
      }),
    [toDocument, reader, queue],
  )
  useLayoutEffect(() => {
    if (!held.current) return
    const { screen, document } = held.current
    held.current = null
    const { left, top } = column.current!.getBoundingClientRect()
    scroller.current!.scrollLeft += left + document.x * scale - screen.x
    scroller.current!.scrollTop += top + document.y * scale - screen.y
    track()
  })

  useEffect(() => {
    const view = scroller.current!
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return
      e.preventDefault()
      const isPinch = e.ctrlKey && !isControlDown.current
      const isNotch = !isPinch && (e.deltaMode !== WheelEvent.DOM_DELTA_PIXEL || Math.abs(e.deltaY) >= NOTCH_PX)
      const factor = isNotch ? ZOOM_STEP ** -Math.sign(e.deltaY) : Math.exp(-e.deltaY / 100)
      zoomedAt.current = { x: e.clientX, y: e.clientY }
      setFitWanted(false)
      setScale((s) => s * factor)
      zoomedAt.current = null
    }
    view.addEventListener("wheel", onWheel, { passive: false })
    return () => view.removeEventListener("wheel", onWheel)
  }, [setScale, setFitWanted, isControlDown])

  // Before the first page is drawn, so that it does not show the beginning first.
  useLayoutEffect(() => {
    if (!left) return
    // Another PDF of the paper can have fewer pages than the one it was read in.
    const page = metrics.pages[Math.min(left.page, metrics.pages.length) - 1]
    if (!page) return
    const view = scroller.current!
    const y = page.y + left.y
    view.scrollTop = y * scale - GUTTER
    track()
    // Measuring the view may just have fitted the pages to it, which is drawn next and moves everything below the top.
    if (reader.getState().scale === scale) return
    const edge = view.getBoundingClientRect()
    held.current = {
      screen: { x: edge.left + view.clientWidth / 2, y: edge.top + 2 * GUTTER },
      document: { x: metrics.columnWidth / 2, y },
    }
  }, [])
  // Heard from the store and not by a hook, because the place changes with every frame of a scroll and all pages would be
  // rendered again each time.
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>
    let unstored: Place | null = null
    const store = () => {
      clearTimeout(timer)
      if (unstored) onRest(unstored)
      unstored = null
    }
    const wait = (place: Place) => {
      clearTimeout(timer)
      unstored = place
      timer = setTimeout(store, REST_MS)
    }
    wait(reader.getState().place.top)
    const stop = reader.subscribe((now, before) => {
      // Without a paper the store is cleared for the next tab, and its place is none of this one.
      if (now.paper && now.place !== before.place) wait(now.place.top)
    })
    return () => {
      stop()
      store()
    }
  }, [reader, onRest])

  function goTo({ page, x, y, w, h = 0, align, isStep }: JumpTarget) {
    const view = scroller.current!
    const origin = page === undefined ? { x: 0, y: 0 } : metrics.pages[page - 1]
    const from = view.getBoundingClientRect()
    const to = column.current!.getBoundingClientRect()
    const start = to.top + (origin.y + y) * scale - from.top - GUTTER
    // The scroll that brings the end of it into the view, less than that to the start when it is higher than the view.
    const end = start + h * scale + 2 * GUTTER - view.clientHeight
    let top = start
    if (align === "center") top = (start + end) / 2
    if (align === "nearest") top = start < 0 ? start : Math.max(0, Math.min(start, end))
    let left = 0
    if (x !== undefined && w !== undefined) {
      const start = to.left + (origin.x + x) * scale - from.left - GUTTER
      const end = start + w * scale + 2 * GUTTER - view.clientWidth
      left = start < 0 ? start : Math.max(0, Math.min(start, end))
    }
    const within = (by: number, at: number, most: number) => Math.max(-at, Math.min(by, most - at))
    const down = within(top, view.scrollTop, view.scrollHeight - view.clientHeight)
    const right = within(left, view.scrollLeft, view.scrollWidth - view.clientWidth)
    if (Math.abs(down) < 1 && Math.abs(right) < 1) return
    const before = placeOfView()
    const now = toDocument(from.left, from.top)
    landing.current = { x: now.x + right / scale, y: now.y + down / scale }
    keepPlace(tabId, before, landing.current, isStep)
    view.scrollBy({ top, left, behavior: "smooth" })
  }
  useEffect(() => {
    if (jump) goTo(jump)
  }, [jump])

  const tabId = useReaderStore((s) => s.tabId) ?? paper.paper_key
  /** Where a jump that is still on its way will end. */
  const landing = useRef<Point | null>(null)
  function placeOfView(): Point {
    const { left, top } = scroller.current!.getBoundingClientRect()
    return landing.current ?? toDocument(left, top)
  }
  const goAlong = useRef((_: "back" | "ahead") => {})
  goAlong.current = (direction) => {
    const to = takePlace(tabId, direction, placeOfView())
    if (!to) return
    landing.current = null
    const view = scroller.current!
    const { left, top } = view.getBoundingClientRect()
    const now = toDocument(left, top)
    // WebKitGTK cuts the fraction off, which would move the place by a pixel each time.
    const by = { left: Math.round((to.x - now.x) * scale), top: Math.round((to.y - now.y) * scale) }
    view.scrollBy({ ...by, behavior: "instant" })
  }
  useEffect(() => {
    const view = scroller.current!
    const arrive = () => {
      landing.current = null
    }
    const events = ["scrollend", "wheel", "pointerdown", "keydown"]
    events.forEach((event) => view.addEventListener(event, arrive, { passive: true }))
    return () => events.forEach((event) => view.removeEventListener(event, arrive))
  }, [])

  const selected = [...highlights.values()].flat().find((h) => h.id === selectedId) ?? null
  // Also one of a color that is hidden.
  const pointed = allHighlights.find((h) => h.id === pointedId) ?? null
  const selectedBounds = selected && shapeBounds(selected)
  const selectedPage = selected && metrics.pages[selected.page - 1]

  const isFocused = usePaneStore((s) => s.focused) === usePane()
  // So that the keys scroll the paper from the start, and not only once it was clicked.
  useEffect(() => {
    const isElsewhere = isTextInput(document.activeElement) || document.querySelector("[role=dialog]")
    if (isFocused && !isElsewhere) scroller.current!.focus({ preventScroll: true })
  }, [isFocused])
  useEffect(() => {
    if (!isFocused) return
    function onKeyDown(e: KeyboardEvent) {
      const isElsewhere =
        isTextInput(e.target) ||
        (e.target instanceof Element && e.target.closest("[role=dialog]")) ||
        scroller.current?.closest("[inert]")
      if (isElsewhere || e.defaultPrevented || isImeComposing(e)) return
      const shortcut = shortcutOf(e)
      if (shortcut === "undo" || shortcut === "redo") {
        e.preventDefault()
        void (shortcut === "undo" ? undo() : redo())
      }
      const zoom = shortcut && ZOOMS[shortcut]
      if (zoom !== undefined) {
        e.preventDefault()
        setFitWanted(false)
        setScale(zoom)
      }
      if (shortcut === "drop") {
        cancel()
        setAsked(null)
        useTranslationStore.getState().close()
        setTool(null)
        selectHighlight(null)
        setFound(null)
      }
      if ((e.key === "Delete" || e.key === "Backspace") && selected) void deleteHighlight(selected.id)
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [selected, isFocused])
  useEffect(() => {
    if (!isFocused) return
    const isAway = () => document.querySelector("[role=dialog]") || scroller.current?.closest("[inert]")
    function onKeyDown(e: KeyboardEvent) {
      const direction = shortcutOf(e)
      if ((direction !== "back" && direction !== "ahead") || isTextInput(e.target) || isAway()) return
      e.preventDefault()
      goAlong.current(direction)
    }
    function onMouseUp(e: MouseEvent) {
      const direction = WAY_BUTTONS[e.button]
      if (!direction || isAway()) return
      e.preventDefault()
      goAlong.current(direction)
    }
    window.addEventListener("keydown", onKeyDown)
    window.addEventListener("mouseup", onMouseUp)
    return () => {
      window.removeEventListener("keydown", onKeyDown)
      window.removeEventListener("mouseup", onMouseUp)
    }
  }, [isFocused])

  function textOf(range: TextRange): string {
    const printed = [...texts].sort(([a], [b]) => a - b).flatMap(([page, text]) => printedOn(page, text, range))
    return printed.map((line) => line.text.trimEnd()).join("\n")
  }

  const canTranslate = useCanTranslate()
  const isTranslating = useTranslationStore((s) => s.isOn)
  const hasTranslation = useTranslationStore((s) => s.place !== null)
  const isOnOverlay = ({ target }: PointerEvent) => target instanceof Element && target.closest("[data-overlay]") !== null
  /** Text of a card can be selected to beyond its edge. */
  const wasPressedOnOverlay = useRef(false)
  const onRelease = useRef((_: PointerEvent) => {})
  onRelease.current = (e) => {
    const { isOn, place, close } = useTranslationStore.getState()
    // While it is dragged, the pointer belongs to what scrolls and not to a page.
    if (e.button !== 0 || isOnOverlay(e) || wasPressedOnOverlay.current || !scroller.current?.contains(e.target as Node)) return
    if (!selection || !isOn) return place ? close() : undefined
    translateText(selection)
  }

  /** Writes it in Korean on a card beside its end. */
  function translateText(range: TextRange) {
    const printed = [...texts].sort(([a], [b]) => a - b).flatMap(([page, text]) => printedOn(page, text, range).map((line) => ({ page, ...line })))
    if (printed.length === 0) return
    // The card belongs to the lines of the last column: the first line of a column stands above the end of the one before.
    let first = printed.length - 1
    for (; first > 0; first--) {
      const [before, line] = [printed[first - 1], printed[first]]
      if (before.page !== line.page || before.bounds.y >= line.bounds.y + line.bounds.h) break
    }
    const { page } = printed[first]
    void useTranslationStore.getState().translate(paper.paper_key, printed.map(({ text }) => text.trimEnd()), { page, area: union(printed.slice(first).map(({ bounds }) => bounds)) })
  }
  useEffect(() => {
    if (!isTranslating && !hasTranslation) return
    // After the handlers of the page, which finish the selection.
    const release = (e: PointerEvent) => void setTimeout(() => onRelease.current(e))
    const press = (e: PointerEvent) => void (wasPressedOnOverlay.current = isOnOverlay(e))
    window.addEventListener("pointerdown", press, true)
    window.addEventListener("pointerup", release)
    return () => {
      window.removeEventListener("pointerdown", press, true)
      window.removeEventListener("pointerup", release)
    }
  }, [isTranslating, hasTranslation])

  const colorAsked = useReaderStore((s) => s.colorAsked)
  const seenColor = useRef(colorAsked)
  useEffect(() => {
    if (colorAsked === seenColor.current) return
    seenColor.current = colorAsked
    if (colorAsked && selection) void highlightSelection(selection, colorAsked.color)
  }, [colorAsked])

  function copy(e: React.ClipboardEvent) {
    if (!selection) return
    e.preventDefault()
    e.clipboardData.setData("text/plain", textOf(selection))
  }

  function copyFormula(formula: PageArea) {
    setAsked(formula)
    // The card says why there is nothing to copy, and has a button for it.
    copyWhenThere(reader.getState().readFormula(formula.page, formula.area)).catch(() => {})
  }

  function openPageMenu(e: React.MouseEvent) {
    if (e.target instanceof Element && e.target.closest("[data-overlay]")) return
    const { at, isOnSelection, highlight, words, cited, formula } = thingsAt(e.clientX, e.clientY)
    if (selection && isOnSelection) {
      const text = textOf(selection)
      return openMenu(e, [
        { kind: "action", label: t("menu.copy"), icon: Copy, run: () => navigator.clipboard.writeText(text) },
        ...(canTranslate ? [{ kind: "action", label: t("translation.title"), icon: Languages, run: () => translateText(selection) } as const] : []),
        SEPARATOR,
        { kind: "colors", chosen: null, choose: (color) => highlightSelection(selection, color) },
      ])
    }
    const ofFormula: MenuEntry[] = formula ? [{ kind: "action", label: t("formula.copy"), icon: Sigma, run: () => copyFormula(formula) }] : []
    if (highlight) return openMenu(e, [...ofFormula, ...highlightMenu(reader, highlight, words, t)])
    const own = cited ? ownOf(cited) : []
    if (own.length > 0) {
      return openMenu(e, [
        ...(own.length > 1
          ? [...openEach(own, false), SEPARATOR]
          : [{ kind: "action" as const, label: t("menu.openCited"), icon: OpenPaperIcon, run: () => openWork(citedAs(own[0])) }]),
        {
          kind: "action",
          label: t("menu.copyReference"),
          icon: Copy,
          run: () => navigator.clipboard.writeText(own.map(({ raw_string }) => raw_string).join("\n")),
        },
      ])
    }
    openMenu(e, [
      ...ofFormula,
      { kind: "action", label: t("menu.noteHere"), icon: NoteIcon, run: () => createNote(at) },
      SEPARATOR,
      { kind: "action", label: t("reader.zoomIn"), icon: ZoomInIcon, isDisabled: scale >= MAX_SCALE, run: () => setScale((s) => s * ZOOM_STEP) },
      { kind: "action", label: t("reader.zoomOut"), icon: ZoomOutIcon, isDisabled: scale <= MIN_SCALE, run: () => setScale((s) => s / ZOOM_STEP) },
    ])
  }

  const listed = references.find((r) => r.id === pointedId)
  const citedAt = (referenceId: string | undefined) => {
    const ordinal = references.find((r) => r.id === referenceId)?.source_ordinal
    return citations.filter((c) => ordinal !== null && c.reference_ordinal === ordinal)
  }
  const isFound = (c: CitationLocation) => c.page === found?.page && c.sequence === found.sequence

  const px = (points: number) => snap(points * scale, pixelRatio)
  // The same elements each time, so that React passes over the pages without anything on them.
  const sheets = useMemo(
    () =>
      metrics.pages.map(({ page, x, y, w, h }) => (
        <div
          key={page}
          data-page={page}
          className="absolute overflow-hidden shadow-md"
          style={{ left: px(x), top: px(y), width: px(w), height: px(h), background: "white" }}
        />
      )),
    [metrics, scale, pixelRatio],
  )
  const width = metrics.columnWidth * scale
  const space = (beyond: number) => `max(${GUTTER + beyond * scale}px, (100% - ${width}px) / 2)`
  const isDrawing = tool === "area" || tool === "freeform" || tool === "capture" || tool === "crop" || tool === "figure"
  const shownReferences = useMemo(() => (cited ? referencesOf(cited.all) : []), [cited, bibliography])

  return (
    <div
      ref={scroller}
      tabIndex={-1}
      className="thin-scroll relative h-full w-full overflow-auto outline-none"
      style={{ background: "var(--paper-well)" }}
      onScroll={() => {
        track()
        follow()
      }}
    >
      <div
        className="min-h-full select-none"
        style={{
          width: `calc(${space(reach.left)} + ${width}px + ${space(reach.right)})`,
          paddingLeft: `round(${space(reach.left)}, ${1 / pixelRatio}px)`,
          paddingTop: GUTTER + px(reach.top),
          paddingBottom: GUTTER + reach.bottom * scale,
          cursor: isDrawing ? "crosshair" : tool === "note" ? "copy" : tool === "textbox" || tool === "formulabox" ? "text" : cursor,
        }}
        {...handlers}
        onCopy={copy}
        onContextMenu={openPageMenu}
      >
        <div ref={column} className="relative isolate" style={{ width, height: metrics.height * scale }}>
          {metrics.pages.map((box) => {
            const { page } = box
            const isNear = page >= near.first && page <= near.last
            const isSelected = selection !== null && page >= selection.from.page && page <= selection.to.page
            if (!isNear && !isSelected) return sheets[page - 1]
            return cloneElement(
              sheets[page - 1],
              undefined,
              <PdfPage
                paperKey={paper.paper_key}
                box={box}
                scale={scale}
                renderScale={scale * pixelRatio}
                invert={invert}
                queue={queue}
                attempt={attempt}
                onRetry={readAgain}
                scan={scans.get(page) ?? null}
                texts={texts}
                palette={palette}
                highlights={highlights.get(page) ?? NO_HIGHLIGHTS}
                selectedHighlight={selected?.page === page ? selected : null}
                pointedHighlight={pointed?.page === page ? pointed : null}
                searched={matches?.counts[page - 1] ? matches.text : null}
                currentMatch={matches?.current?.page === page ? matches.current.nth : null}
                draft={(draft?.kind === "highlight" && draft.marks.find((mark) => mark.page === page)?.shape) || null}
                draftColor={palette[colorId]}
                selection={isSelected ? selection : null}
                isMarking={tool === "text"}
              />,
            )
          })}

          {cited && shownReferences.length > 0 && (
            <>
              {cited.boxes.map((box, i) => (
                <div
                  key={i}
                  ref={box.page === cited.own[0].page && contains(box.bounds, centerOf(cited.own[0].bounds)) ? calloutRef : undefined}
                  className="pointer-events-none absolute rounded-[2px] bg-sky-400/20 ring-1 ring-sky-400/60"
                  style={frame({ ...box.bounds, ...inColumn(metrics.pages[box.page - 1], box.bounds) }, scale)}
                />
              ))}
              <CitationPopover references={shownReferences} anchor={calloutRef} />
            </>
          )}

          {[...new Set([...citedAt(listed?.id), ...citedAt(found?.referenceId).filter(isFound)])].map((c) =>
            joinParts(c.boxes).map((box, i) => (
              <div
                key={`${c.page} ${c.sequence} ${i}`}
                className={cn(
                  "pointer-events-none absolute rounded-[2px] outline-2",
                  isFound(c) && found?.referenceId ? "bg-amber-400/40 outline-amber-500" : "bg-sky-400/20 outline-sky-500",
                )}
                style={frame({ ...box.bounds, ...inColumn(metrics.pages[box.page - 1], box.bounds) }, scale)}
              />
            )),
          )}

          {cut && (
            <RegionEditor
              key={cut.id}
              region={cut.region}
              page={metrics.pages[cut.page - 1]}
              scale={scale}
              scroller={scroller}
              onChange={(region) => setCut({ ...cut, region })}
              onFinish={() => void finishCut()}
              onCancel={() => setCut(null)}
            />
          )}

          {tool === "formula" && <FormulaMarks metrics={metrics} first={near.first} last={near.last} scale={scale} onAsk={setAsked} />}
          {hasTranslation && <TranslationCard paperKey={paper.paper_key} metrics={metrics} scale={scale} scroller={scroller} />}
          {asked && (
            <FormulaCard
              key={`${asked.page} ${asked.area.x} ${asked.area.y} ${asked.area.w} ${asked.area.h}`}
              asked={asked}
              metrics={metrics}
              scale={scale}
              scroller={scroller}
              onClose={() => setAsked(null)}
            />
          )}
          {tool === "correction" && <CorrectionMarks metrics={metrics} first={near.first} last={near.last} scale={scale} />}
          {tool === "figure" && !fixing && <FigureRegions metrics={metrics} first={near.first} last={near.last} scale={scale} />}
          {fixing && (
            <RegionEditor
              region={fixing.region}
              page={metrics.pages[fixing.page - 1]}
              scale={scale}
              scroller={scroller}
              onChange={(region) => setFixing({ ...fixing, region })}
              onFinish={() => void finishFixing(fixing.region)}
              onCancel={() => setFixing(null)}
              onRemove={() => void finishFixing(null)}
              actions={
                <>
                  <Button variant="outline" onClick={() => void finishFixing(null)}>
                    <Trash2 />
                    {t("figures.remove")}
                  </Button>
                  {fixing.original && fixing.edit && (
                    <Button variant="outline" onClick={() => void resetFixing()}>
                      <Undo2 />
                      {t("figures.reset")}
                    </Button>
                  )}
                </>
              }
            />
          )}

          {link && (
            <>
              <div
                ref={linkRef}
                className="pointer-events-none absolute rounded-[2px] bg-sky-400/20 ring-1 ring-sky-400/60"
                style={frame({ ...link.bounds, ...inColumn(metrics.pages[link.page - 1], link.bounds) }, scale)}
              />
              <LinkPreview
                key={`${link.page} ${link.bounds.x} ${link.bounds.y}`}
                paperKey={paper.paper_key}
                link={link}
                page={paper.pages[link.target.page - 1]}
                scale={scale}
                invert={invert}
                anchor={linkRef}
              />
            </>
          )}

          {(draft?.kind === "capture" || draft?.kind === "note") && (
            <div
              className="pointer-events-none absolute border border-dashed"
              style={{
                ...frame(draft.bounds, scale),
                ...(draft.kind === "capture"
                  ? { borderColor: "rgb(56,189,248)", background: "rgba(56,189,248,0.15)" }
                  : { borderColor: palette[colorId], background: palette[colorId], opacity: 0.5 }),
              }}
            />
          )}

          <TextBoxLayer scroller={scroller} metrics={metrics} scale={scale} invert={invert} toDocument={toDocument} />
          <StickyNoteLayer notes={allNotes.filter((note) => note.visible || note.id === pointedId)} pointedId={pointedId} palette={palette} scale={scale} toDocument={toDocument} />

          {selected && selectedBounds && selectedPage && (
            <HighlightToolbar
              key={selected.id}
              highlight={selected}
              palette={palette}
              scroller={scroller}
              area={{
                x: (selectedPage.x + selectedBounds.x) * scale,
                y: (selectedPage.y + selectedBounds.y) * scale,
                w: selectedBounds.w * scale,
                h: selectedBounds.h * scale,
              }}
            />
          )}
        </div>
      </div>
    </div>
  )
}
