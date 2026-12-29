import type { Bounds, Direction, Point, TextLine } from "@/lib/types"
import { union } from "./viewer-geometry"

const SAME_LINE_OVERLAP = 0.5

/** The boxes of a line as if the page were turned until the line reads to the right. */
interface UprightLine {
  bounds: Bounds
  glyphs: Bounds[]
  /**
   * Where a pointer belongs to the line: as wide as its neighbours above and below, so that the blank end of a short
   * line is not taken for the line at the same height in the next column.
   */
  reach: Bounds
}

export interface PageText {
  lines: TextLine[]
  upright: UprightLine[]
}

/** A place between two glyphs: before `glyph`, or the end of the line when there is no such glyph. */
export interface Caret {
  page: number
  line: number
  glyph: number
}

export interface TextRange {
  from: Caret
  to: Caret
  /** Text that runs in any other direction, such as a stamp in the margin, is not part of the range. */
  direction: Direction
}

export interface PrintedLine {
  bounds: Bounds
  text: string
}

/** Where a box would be if the page were turned until text of this direction reads to the right. */
function turn(direction: Direction, box: Bounds): Bounds {
  const { x, y, w, h } = box
  switch (direction) {
    // Nearly all text, and a page has thousands of letters: one box for both is enough.
    case "right":
      return box
    case "down":
      return { x: y, y: -x - w, w: h, h: w }
    case "left":
      return { x: -x - w, y: -y - h, w, h }
    case "up":
      return { x: -y - h, y: x, w: h, h: w }
  }
}

const TURNS_BACK: Record<Direction, Direction> = { right: "right", down: "up", left: "left", up: "down" }

const turnPoint = (direction: Direction, { x, y }: Point): Point => turn(direction, { x, y, w: 0, h: 0 })

export function pageText(lines: TextLine[]): PageText {
  const turned = lines.map(({ direction, bounds, glyphs }) => ({
    direction,
    bounds: turn(direction, bounds),
    glyphs: glyphs.map((glyph) => turn(direction, glyph.bounds)),
  }))
  const areStacked = (upper: number, lower: number) => {
    const [a, b] = [turned[upper], turned[lower]]
    return (
      a?.direction === b?.direction &&
      b.bounds.y > a.bounds.y &&
      b.bounds.x < a.bounds.x + a.bounds.w &&
      a.bounds.x < b.bounds.x + b.bounds.w
    )
  }
  const upright = turned.map(({ bounds, glyphs }, i) => {
    const column = [bounds]
    if (areStacked(i - 1, i)) column.push(turned[i - 1].bounds)
    if (areStacked(i, i + 1)) column.push(turned[i + 1].bounds)
    const { x, w } = union(column)
    return { bounds, glyphs, reach: { x, w, y: bounds.y, h: bounds.h } }
  })
  return { lines, upright }
}

function distance(point: Point, box: Bounds): number {
  const dx = Math.max(box.x - point.x, 0, point.x - box.x - box.w)
  const dy = Math.max(box.y - point.y, 0, point.y - box.y - box.h)
  return Math.hypot(dx, dy)
}

/**
 * The place in a page's text nearest to a point of that page, in lines of the given direction if there are any. Null
 * on a page without text.
 */
export function nearestCaret(
  { lines, upright }: PageText,
  point: Point,
  direction?: Direction,
): Omit<Caret, "page"> | null {
  const isMeant = (line: TextLine) => line.direction === direction
  const hasMeant = lines.some(isMeant)
  let nearest: { line: number; reach: number; text: number } | null = null
  for (let line = 0; line < lines.length; line++) {
    if (hasMeant && !isMeant(lines[line])) continue
    const at = turnPoint(lines[line].direction, point)
    const { bounds, reach } = upright[line]
    const candidate = { line, reach: distance(at, reach), text: distance(at, bounds) }
    if (
      !nearest ||
      candidate.reach < nearest.reach ||
      (candidate.reach === nearest.reach && candidate.text < nearest.text)
    )
      nearest = candidate
  }
  if (!nearest) return null
  const { line } = nearest
  const { x } = turnPoint(lines[line].direction, point)
  const next = upright[line].glyphs.findIndex((glyph) => x < glyph.x + glyph.w / 2)
  return { line, glyph: next === -1 ? lines[line].glyphs.length : next }
}

/** The glyph of a line that a point lies on, or else the last one. */
export function glyphUnder({ lines, upright }: PageText, line: number, point: Point): number {
  const { x } = turnPoint(lines[line].direction, point)
  const under = upright[line].glyphs.findIndex((glyph) => x < glyph.x + glyph.w)
  return under === -1 ? lines[line].glyphs.length - 1 : under
}

/** What a range covers of the lines one page shows. */
export function printedOn(page: number, { lines, upright }: PageText, range: TextRange): PrintedLine[] {
  const { from, to, direction } = range
  const printed: PrintedLine[] = []
  if (page < from.page || page > to.page) return printed
  const last = page === to.page ? to.line : lines.length - 1
  for (let i = page === from.page ? from.line : 0; i <= last; i++) {
    if (lines[i].direction !== direction) continue
    const { glyphs } = lines[i]
    const start = page === from.page && i === from.line ? from.glyph : 0
    const end = page === to.page && i === to.line ? to.glyph : glyphs.length
    let [left, right, text] = [Infinity, -Infinity, ""]
    for (let g = start; g < end; g++) {
      const { x, w } = upright[i].glyphs[g]
      text += glyphs[g].text
      if (w <= 0) continue
      left = Math.min(left, x)
      right = Math.max(right, x + w)
    }
    if (left > right) continue
    const { y, h } = upright[i].bounds
    const bounds = { x: left, w: right - left, y, h }
    const previous = printed[printed.length - 1]
    if (previous && isSameLine(previous.bounds, bounds)) {
      previous.bounds = union([previous.bounds, bounds])
      previous.text += text
    } else printed.push({ bounds, text })
  }
  return printed.map(({ bounds, text }) => ({ bounds: turn(TURNS_BACK[direction], bounds), text }))
}

/** The words inside these boxes of a page, in the order they are read. */
export function wordsIn(lines: TextLine[], boxes: Bounds[]): string {
  const isInside = ({ x, y, w, h }: Bounds) =>
    boxes.some((box) => distance({ x: x + w / 2, y: y + h / 2 }, box) === 0)
  return lines
    .map(({ glyphs }) =>
      glyphs
        .filter((glyph) => isInside(glyph.bounds))
        .map((glyph) => glyph.text)
        .join("")
        .trim(),
    )
    .filter(Boolean)
    .join(" ")
}

/** A raised or lowered piece of a line arrives as a line of its own. */
function isSameLine(a: Bounds, b: Bounds): boolean {
  const shared = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y)
  return shared >= SAME_LINE_OVERLAP * Math.min(a.h, b.h)
}

/** The caret a place in the text layer stands for. Null outside the text layer. */
export function caretOf(
  node: Node | null,
  offset: number,
  textOf: (page: number) => PageText | undefined,
): Caret | null {
  const element = node?.parentElement?.closest<HTMLElement>("[data-line]")
  const page = Number(element?.closest<HTMLElement>("[data-page]")?.dataset.page)
  const line = Number(element?.dataset.line)
  const glyphs = textOf(page)?.lines[line]?.glyphs
  if (!glyphs) return null
  let passed = 0
  const glyph = glyphs.findIndex((g) => (passed += g.text.length) > offset)
  return { page, line, glyph: glyph === -1 ? glyphs.length : glyph }
}

/** Where a caret is in the text layer below `root`, in the terms of the browser's selection. */
export function placeOf(root: HTMLElement, caret: Caret, text: PageText): [Node, number] | null {
  const node = root.querySelector(`[data-page="${caret.page}"] [data-line="${caret.line}"]`)?.firstChild
  if (!node) return null
  const before = text.lines[caret.line].glyphs.slice(0, caret.glyph)
  return [node, before.reduce((length, g) => length + g.text.length, 0)]
}
