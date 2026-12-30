import { useEffect, useRef, useState, type MouseEvent, type PointerEvent, type RefObject } from "react"
import * as api from "@/lib/api"
import type { Bounds, CitationBox, CitationLocation, ColorId, DocumentLink, Highlight, HighlightShape, PageArea, Pen, Point } from "@/lib/types"
import { useReader, type Cut, type Tool } from "@/stores/reader-store"
import { openingWindow } from "./capture-geometry"
import {
  caretOf,
  glyphUnder,
  nearestCaret,
  pageText,
  placeOf,
  printedOn,
  wordsIn,
  type Caret,
  type PageText,
  type TextRange,
} from "./page-text"
import { centerOf, contains, highlightAt, intersect, pageAt, rectBetween, union, type Metrics, type PageBox } from "./viewer-geometry"

/** A press that stays within this many pixels is a click. Chromium tells its own drags from clicks by the same distance. */
const DRAG_PX = 3
const MIN_AREA_PT = 2
const MIN_DRAWN_NOTE = { w: 40, h: 30 }
/** The width of a text box that is not drawn, as far as the page has room for it. */
const TEXT_WIDTH_PT = 200
const MIN_TEXT_WIDTH_PT = 24

/** What a drag has made so far. Bounds are those in the column. */
export type Draft =
  | { kind: "highlight"; marks: { page: number; shape: HighlightShape }[] }
  | { kind: "capture"; bounds: Bounds; page: PageBox }
  | { kind: "note"; bounds: Bounds }

/** One box of a citation. */
export interface Callout {
  page: number
  bounds: Bounds
  /** Every box of the citation, this one too. */
  all: CitationBox[]
  citation: CitationLocation
}

/** What is cited at a place. */
export interface Cited {
  /** Of the numbers there, the one printed there. Several for the dash of "[4-7]", which stands for the 5 and the 6. */
  own: Callout[]
  /** With all the numbers of the range that `own` is in, in the order of the list. */
  all: CitationLocation[]
  /** The boxes of the range, or of the citation when it is in none. */
  boxes: CitationBox[]
}

interface Drag {
  tool: Tool | null
  page: PageBox
  start: Point
  /** On the screen: where the pointer went down, and where it is. */
  pressed: Point
  pointer: Point
  isMoving: boolean
  stroke: Point[]
  anchor: Caret | null
  pen: Pen
}

interface Options {
  paperKey: string
  metrics: Metrics
  /** By page, as far as they are read. */
  texts: Map<number, PageText>
  /** By page, only those that are drawn. */
  highlights: Map<number, Highlight[]>
  callouts: Map<number, Callout[]>
  links: Map<number, DocumentLink[]>
  onOpenCited: (e: MouseEvent, cited: Cited) => void
  /** An area of a scanned page was drawn, to choose how it is read. */
  onCorrect: (e: MouseEvent, place: PageArea) => void
  /** The LaTeX of an area is wanted. */
  onAskFormula: (place: PageArea | null) => void
  toDocument: (x: number, y: number) => Point
  scroller: RefObject<HTMLDivElement | null>
  column: RefObject<HTMLDivElement | null>
}

const inkOf = ({ all }: Callout) => all.reduce((sum, { bounds }) => sum + bounds.w * bounds.h, 0)

function citedAt(callouts: Map<number, Callout[]>, page: number, at: Point): Cited | null {
  const onThisPage = callouts.get(page) ?? []
  const hits = onThisPage.filter(({ bounds }) => contains(bounds, at))
  if (hits.length === 0) return null
  // The numbers that a range leaves out have the box of the whole range, over those of its ends.
  const least = Math.min(...hits.map(inkOf))
  const own = hits.filter((hit) => inkOf(hit) === least)
  const center = centerOf(own[0].bounds)
  const around = onThisPage.filter(({ bounds }) => contains(bounds, center))
  const { all: boxes } = around.reduce((widest, one) => (inkOf(one) > inkOf(widest) ? one : widest))
  const inside = boxes.flatMap((box) => (callouts.get(box.page) ?? []).filter(({ bounds }) => contains(box.bounds, centerOf(bounds))))
  const all = [...new Set([...own, ...inside].map(({ citation }) => citation))].sort((a, b) => a.reference_ordinal - b.reference_ordinal)
  return { own, all, boxes }
}

const onPage = (page: PageBox, { x, y }: Point): Point => ({ x: x - page.x, y: y - page.y })

const selectsText = (tool: Tool | null) => tool === null || tool === "text"

/** The note that an event happened on. */
function markOf({ target }: { target: EventTarget }): string | null {
  const mark = target instanceof Element ? target.closest<HTMLElement>("[data-note], [data-text-box]") : null
  return mark?.dataset.note ?? mark?.dataset.textBox ?? null
}

/** Notes and toolbars lie over the pages, and what happens on them is not meant for the page below. */
const isOverlay = ({ target }: { target: EventTarget }) =>
  target instanceof Element && target.closest("[data-overlay]") !== null

function draftOf({ tool, page, start, stroke, pen }: Drag, at: Point): Draft | null {
  const drawn = rectBetween(start, at)
  if (tool === "note") return { kind: "note", bounds: drawn }
  const highlight = (shape: HighlightShape): Draft => ({ kind: "highlight", marks: [{ page: page.page, shape }] })
  if (tool === "freeform") return stroke.length < 2 ? null : highlight({ kind: "freeform", path: stroke, pen })
  const bounds = intersect(drawn, page)
  if (bounds.w < MIN_AREA_PT || bounds.h < MIN_AREA_PT) return null
  if (tool === "capture" || tool === "crop" || tool === "figure" || tool === "correction" || tool === "formula" || tool === "textbox" || tool === "formulabox") return { kind: "capture", bounds, page }
  return highlight({ kind: "area", rect: { ...bounds, ...onPage(page, bounds) } })
}

export function usePageGestures({
  paperKey,
  metrics,
  texts,
  highlights,
  callouts,
  links,
  onOpenCited,
  onCorrect,
  onAskFormula,
  toDocument,
  scroller,
  column,
}: Options) {
  const reader = useReader()
  const drag = useRef<Drag | null>(null)
  const wasDragged = useRef(false)
  /** An area that waits for the click after the release, which would close a menu that is open by then. */
  const drawnArea = useRef<PageArea | null>(null)
  /** Where the pointer is on the screen while it is over the pages. */
  const pointer = useRef<Point | null>(null)
  const [draft, setDraft] = useState<Draft | null>(null)
  const [selection, setSelection] = useState<TextRange | null>(null)
  const [cited, setCited] = useState<Cited | null>(null)
  const [link, setLink] = useState<DocumentLink | null>(null)
  const [cursor, setCursor] = useState<"pointer" | "text" | undefined>()

  const textOf = (page: number) => texts.get(page)

  function selectedRange(): TextRange | null {
    const selected = getSelection()
    // The other pane has pages and lines of the same numbers.
    if (!selected || selected.isCollapsed || !column.current?.contains(selected.anchorNode)) return null
    const range = selected.getRangeAt(0)
    const from = caretOf(range.startContainer, range.startOffset, textOf)
    const to = caretOf(range.endContainer, range.endOffset, textOf)
    const direction = from && textOf(from.page)?.lines[from.line].direction
    return to && direction ? { from, to, direction } : null
  }

  useEffect(() => {
    const read = () => setSelection(selectedRange())
    document.addEventListener("selectionchange", read)
    return () => document.removeEventListener("selectionchange", read)
  }, [texts])

  useEffect(() => {
    // WebKit starts a selection of its own even where nothing is selectable by `user-select`. Chromium can take the
    // press for one on the text that is being selected, and then drags that text and cancels the pointer.
    const keepOurs = (e: Event) => {
      if (drag.current) e.preventDefault()
    }
    document.addEventListener("selectstart", keepOurs)
    document.addEventListener("dragstart", keepOurs)
    return () => {
      document.removeEventListener("selectstart", keepOurs)
      document.removeEventListener("dragstart", keepOurs)
    }
  }, [])

  /** A selection stays with text of the direction it began in, whatever stands in the margin next to it. */
  function caretAt(at: Point, anchor?: Caret | null): Caret | null {
    const page = pageAt(metrics, at.y)
    const text = texts.get(page.page)
    const direction = anchor ? texts.get(anchor.page)?.lines[anchor.line].direction : undefined
    const caret = text && nearestCaret(text, onPage(page, at), direction)
    return caret ? { page: page.page, ...caret } : null
  }

  function placeIn(caret: Caret | null): [Node, number] | null {
    const text = caret && texts.get(caret.page)
    return text && column.current ? placeOf(column.current, caret, text) : null
  }

  function selectAround(at: Point, unit: "word" | "line") {
    const caret = caretAt(at)
    const text = caret && texts.get(caret.page)
    if (!text) return
    const place = placeIn({ ...caret, glyph: glyphUnder(text, caret.line, onPage(pageAt(metrics, at.y), at)) })
    const selected = getSelection()
    if (!place || !selected) return
    const [node, offset] = place
    if (unit === "line") {
      selected.setBaseAndExtent(node, 0, node, node.textContent?.length ?? 0)
      return
    }
    selected.collapse(node, offset)
    selected.modify("move", "forward", "word")
    selected.modify("extend", "backward", "word")
  }

  /** Shows a draft until what it becomes is stored and drawn in its place. */
  async function keep(made: Draft, store: () => Promise<void>) {
    setDraft(made)
    try {
      await store()
    } finally {
      setDraft((shown) => (shown === made ? null : shown))
    }
  }

  async function createHighlights(made: Draft & { kind: "highlight" }, color?: ColorId) {
    const { colorId, createHighlights: create } = reader.getState()
    const inputs = made.marks.map(({ page, shape }) => ({ paper_key: paperKey, page, color_id: color ?? colorId, ...shape }))
    await keep(made, () => create(inputs))
  }

  async function highlightSelection(range = selectedRange(), color?: ColorId) {
    getSelection()?.removeAllRanges()
    if (!range) return
    const marks: { page: number; shape: HighlightShape }[] = []
    for (let page = range.from.page; page <= range.to.page; page++) {
      const text = texts.get(page) ?? pageText(await api.pdfTextLines(paperKey, page))
      const quads = printedOn(page, text, range).map(({ bounds }) => bounds)
      if (quads.length > 0) marks.push({ page, shape: { kind: "text", quads } })
    }
    if (marks.length > 0) await createHighlights({ kind: "highlight", marks }, color)
  }

  /** Stores the part of a page that was cut out as a new capture, or in place of what the capture showed before. */
  async function storeCut(cut: Cut) {
    const { captures, projectId, reloadMarks } = reader.getState()
    const workspace = scroller.current?.closest("[data-workspace]")?.getBoundingClientRect()
    const shown = column.current?.getBoundingClientRect()
    if (!projectId || !workspace || !shown) return
    const { id, page, region } = cut
    const before = captures.find((capture) => capture.id === id)
    if (before) {
      // As large on the screen as it was.
      const zoom = before.window.w / before.region.w
      await api.setCaptureRegion(before.id, region, { ...before.window, w: region.w * zoom, h: region.h * zoom })
    } else {
      const scale = shown.width / metrics.columnWidth
      const { x, y } = metrics.pages[page - 1]
      const taken = {
        x: shown.left + (x + region.x) * scale - workspace.left,
        y: shown.top + (y + region.y) * scale - workspace.top,
        w: region.w * scale,
        h: region.h * scale,
      }
      const window = openingWindow(taken, { w: workspace.width, h: workspace.height })
      await api.createCapture({ project_id: projectId, paper_key: paperKey, page, region, window })
    }
    await reloadMarks()
  }

  async function finishCut() {
    const { cut, setCut } = reader.getState()
    if (!cut) return
    try {
      await storeCut(cut)
    } finally {
      if (reader.getState().cut === cut) setCut(null)
    }
  }

  async function createNote(place: Point & { w?: number; h?: number }) {
    const { colorId, reloadMarks, editNote, setTool } = reader.getState()
    setTool(null)
    const note = await api.createNote({ paper_key: paperKey, color_id: colorId, ...place })
    await reloadMarks()
    editNote(note, "card")
  }

  function writeAt(page: PageBox, { x, y, w }: Bounds) {
    const width = Math.max(MIN_TEXT_WIDTH_PT, w)
    const is_formula = reader.getState().tool === "formulabox"
    reader.getState().writeText({ page: page.page, is_formula, rect: { x: Math.max(0, Math.min(x, page.w - width)), y, w: width, h: 0 } })
  }

  /** `opening` is the event of a click that opens what is cited. */
  function click(at: Point, count: number, opening: MouseEvent | null) {
    const { tool, selectHighlight, setFound } = reader.getState()
    setFound(null)
    onAskFormula(null)
    const page = pageAt(metrics, at.y)
    const local = onPage(page, at)
    const cited = opening && citedAt(callouts, page.page, local)
    if (cited) return onOpenCited(opening, cited)
    if (count > 1 && selectsText(tool)) {
      selectAround(at, count === 2 ? "word" : "line")
      if (tool === "text") void highlightSelection()
      return
    }
    const clicked = highlightAt(highlights.get(page.page) ?? [], local)
    selectHighlight(clicked?.id ?? null)
    if (!clicked && tool === "note") void createNote(at)
    if ((tool === "textbox" || tool === "formulabox") && contains(page, at)) writeAt(page, { ...local, w: Math.min(TEXT_WIDTH_PT, page.w - local.x), h: 0 })
  }

  function look() {
    if (!pointer.current) return
    const at = toDocument(pointer.current.x, pointer.current.y)
    const page = pageAt(metrics, at.y)
    const local = onPage(page, at)
    const cited = citedAt(callouts, page.page, local)
    const isOverText = texts.get(page.page)?.lines.some(({ bounds }) => contains(bounds, local))
    const highlight = highlightAt(highlights.get(page.page) ?? [], local)
    setCited((before) => (cited && before?.own[0] === cited.own[0] ? before : cited))
    setLink(links.get(page.page)?.find(({ bounds }) => contains(bounds, local)) ?? null)
    const { point, references } = reader.getState()
    const only = cited?.own.length === 1 ? cited.own[0].citation : null
    const reference = only && references.find((r) => r.source_ordinal === only.reference_ordinal)
    point("paper", reference?.id ?? highlight?.id ?? null)
    setCursor(cited || highlight ? "pointer" : isOverText ? "text" : undefined)
  }

  function lookAway(mark: string | null = null) {
    pointer.current = null
    reader.getState().point("paper", mark)
    setCited(null)
    setLink(null)
    setCursor(undefined)
  }

  /** Brings the drag, or what is shown under the pointer, up to date after the pointer or the pages moved. */
  function follow() {
    const current = drag.current
    if (!current) return look()
    if (!current.isMoving) return
    const at = toDocument(current.pointer.x, current.pointer.y)
    if (selectsText(current.tool)) {
      const focus = caretAt(at, current.anchor)
      current.anchor ??= focus
      const from = placeIn(current.anchor)
      const to = placeIn(focus)
      if (from && to) getSelection()?.setBaseAndExtent(...from, ...to)
      return
    }
    if (current.tool === "freeform") current.stroke = [...current.stroke, onPage(current.page, at)]
    setDraft(draftOf(current, at))
  }

  /** Scrolls while a selection is held beyond the edge of the view, by as much as it is beyond it, like the browser. */
  function scrollAlong() {
    const view = scroller.current
    const current = drag.current
    if (!view || !current) return
    const { left, top } = view.getBoundingClientRect()
    const beyond = (at: number, size: number) => Math.min(0, at) + Math.max(0, at - size)
    view.scrollBy(beyond(current.pointer.x - left, view.clientWidth), beyond(current.pointer.y - top, view.clientHeight))
    requestAnimationFrame(scrollAlong)
  }

  function startMoving(current: Drag) {
    current.isMoving = true
    setCited(null)
    setLink(null)
    if (selectsText(current.tool)) requestAnimationFrame(scrollAlong)
  }

  function onPointerDown(e: PointerEvent<HTMLDivElement>) {
    wasDragged.current = false
    if (e.button !== 0 || isOverlay(e)) return
    const { tool, penWeight } = reader.getState()
    const start = toDocument(e.clientX, e.clientY)
    const page = pageAt(metrics, start.y)
    const selected = getSelection()
    const kept =
      e.shiftKey && selectsText(tool) && selected && column.current?.contains(selected.anchorNode) ? caretOf(selected.anchorNode, selected.anchorOffset, textOf) : null
    const anchor = kept ?? (selectsText(tool) ? caretAt(start) : null)
    if (!kept) {
      const place = placeIn(anchor)
      if (place) selected?.collapse(...place)
      else selected?.removeAllRanges()
    }
    if (!selectsText(tool) && tool !== "note" && !contains(page, start)) return
    e.currentTarget.setPointerCapture(e.pointerId)
    const pressed = { x: e.clientX, y: e.clientY }
    drag.current = {
      tool,
      page,
      start,
      pressed,
      pointer: pressed,
      isMoving: false,
      stroke: [onPage(page, start)],
      anchor,
      pen: { weight: penWeight, nib: "round" },
    }
    if (kept) {
      startMoving(drag.current)
      follow()
    }
  }

  function onPointerMove(e: PointerEvent<HTMLDivElement>) {
    const current = drag.current
    if (!current && isOverlay(e)) return lookAway(markOf(e))
    pointer.current = { x: e.clientX, y: e.clientY }
    if (current) {
      current.pointer = pointer.current
      const { x, y } = current.pressed
      if (!current.isMoving && Math.hypot(e.clientX - x, e.clientY - y) >= DRAG_PX) startMoving(current)
    }
    follow()
  }

  function onPointerUp() {
    const current = drag.current
    drag.current = null
    if (!current?.isMoving) return
    wasDragged.current = true
    if (current.tool === null) return
    if (current.tool === "text") return void highlightSelection()
    const made = draftOf(current, toDocument(current.pointer.x, current.pointer.y))
    setDraft(null)
    if (made?.kind === "highlight") void createHighlights(made)
    if (made?.kind === "capture") {
      const { bounds, page } = made
      const region = { ...bounds, ...onPage(page, bounds) }
      const { setCut, setFixing } = reader.getState()
      if (current.tool === "correction") drawnArea.current = { page: page.page, area: region }
      else if (current.tool === "formula") onAskFormula({ page: page.page, area: region })
      else if (current.tool === "textbox" || current.tool === "formulabox") writeAt(page, region)
      else if (current.tool === "figure") setFixing({ page: page.page, original: null, edit: null, before: null, region })
      else if (current.tool === "crop") setCut({ id: null, page: page.page, region })
      else void keep(made, () => storeCut({ id: null, page: page.page, region }))
    }
    if (made?.kind === "note") {
      const isDrawn = made.bounds.w >= MIN_DRAWN_NOTE.w && made.bounds.h >= MIN_DRAWN_NOTE.h
      if (isDrawn) void keep(made, () => createNote(made.bounds))
      else click(current.start, 1, null)
    }
  }

  function onClick(e: MouseEvent<HTMLDivElement>) {
    const area = drawnArea.current
    drawnArea.current = null
    if (area) return onCorrect(e, area)
    if (wasDragged.current || isOverlay(e)) return
    click(toDocument(e.clientX, e.clientY), e.detail, e.ctrlKey || e.metaKey ? e : null)
  }

  function formulaAt(page: number, at: Point): PageArea | null {
    const found = reader.getState().formulas.get(page)?.find(({ bounds }) => contains(bounds, at))
    return found ? { page, area: found.bounds } : null
  }

  /** What is at a place on the screen, for the menu that is opened there. */
  function thingsAt(x: number, y: number) {
    const at = toDocument(x, y)
    const page = pageAt(metrics, at.y)
    const local = onPage(page, at)
    const text = texts.get(page.page)
    const highlight = highlightAt(highlights.get(page.page) ?? [], local)
    const selected = selection && text ? printedOn(page.page, text, selection).map(({ bounds }) => bounds) : []
    return {
      at,
      // The space between two selected lines counts too.
      isOnSelection: selected.length > 0 && contains(union(selected), local),
      highlight,
      words: highlight?.kind === "text" && text ? wordsIn(text.lines, highlight.quads) : "",
      formula: formulaAt(page.page, local),
      cited: citedAt(callouts, page.page, local),
    }
  }

  function cancel() {
    // The release that is still to come is not a click either.
    wasDragged.current = true
    drag.current = null
    setDraft(null)
  }

  return {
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
    handlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp,
      onPointerCancel: cancel,
      onPointerLeave: () => lookAway(),
      onClick,
    },
  }
}
