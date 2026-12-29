import type { Bounds, CitationBox, Highlight, HighlightShape, PageSize, Point, StickyNote } from "@/lib/types"

/** How far beyond its stroke a pen highlight can still be clicked. */
const PEN_REACH_PT = 3
/** The space around the pages in the reader, in pixels. */
export const GUTTER = 16

export interface PageBox extends Bounds {
  page: number
}

/** The pages one below the other and centred, in points from the top left corner of the column. */
export interface Metrics {
  columnWidth: number
  height: number
  gap: number
  pages: PageBox[]
}

export interface PageRange {
  first: number
  last: number
}

export function buildMetrics(pages: PageSize[], gap: number): Metrics {
  const columnWidth = pages.reduce((m, p) => Math.max(m, p.width), 0)
  let y = 0
  const boxes: PageBox[] = []
  for (const p of pages) {
    boxes.push({ page: p.page, x: (columnWidth - p.width) / 2, y, w: p.width, h: p.height })
    y += p.height + gap
  }
  const height = boxes.length ? y - gap : 0
  return { columnWidth, height, gap, pages: boxes }
}

/** The page a height belongs to: a gap is shared by its two pages, and what lies above or below goes to the nearest. */
export function pageAt(metrics: Metrics, y: number): PageBox {
  const box = metrics.pages.find((p) => y < p.y + p.h + metrics.gap / 2)
  return box ?? metrics.pages[metrics.pages.length - 1]
}

export function contains(box: Bounds, point: Point): boolean {
  return point.x >= box.x && point.x <= box.x + box.w && point.y >= box.y && point.y <= box.y + box.h
}

export const centerOf = ({ x, y, w, h }: Bounds): Point => ({ x: x + w / 2, y: y + h / 2 })

export function rectBetween(a: Point, b: Point): Bounds {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) }
}

export function intersect(a: Bounds, b: Bounds): Bounds {
  const x = Math.max(a.x, b.x)
  const y = Math.max(a.y, b.y)
  return {
    x,
    y,
    w: Math.max(0, Math.min(a.x + a.w, b.x + b.w) - x),
    h: Math.max(0, Math.min(a.y + a.h, b.y + b.h) - y),
  }
}

export function union(boxes: Bounds[]): Bounds {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity]
  for (const { x, y, w, h } of boxes) {
    left = Math.min(left, x)
    top = Math.min(top, y)
    right = Math.max(right, x + w)
    bottom = Math.max(bottom, y + h)
  }
  return { x: left, y: top, w: right - left, h: bottom - top }
}

/**
 * One box for the parts of a citation that stand next to each other on a line, such as its author and its year. Only
 * punctuation is between them.
 */
export function joinParts(parts: CitationBox[]): CitationBox[] {
  const joined: CitationBox[] = []
  for (const part of parts) {
    const last = joined[joined.length - 1]
    const isBeside =
      last?.page === part.page &&
      part.bounds.x >= last.bounds.x &&
      part.bounds.y < last.bounds.y + last.bounds.h &&
      last.bounds.y < part.bounds.y + part.bounds.h
    if (isBeside) joined[joined.length - 1] = { page: part.page, bounds: union([last.bounds, part.bounds]) }
    else joined.push(part)
  }
  return joined
}

export function shapeBounds(shape: HighlightShape): Bounds {
  if (shape.kind === "area") return shape.rect
  if (shape.kind === "text") return union(shape.quads)
  const { weight } = shape.pen
  return union(shape.path.map((p) => ({ x: p.x - weight / 2, y: p.y - weight / 2, w: weight, h: weight })))
}

function distanceToSegment(point: Point, a: Point, b: Point): number {
  const dx = b.x - a.x
  const dy = b.y - a.y
  const length = dx * dx + dy * dy
  const along = length === 0 ? 0 : ((point.x - a.x) * dx + (point.y - a.y) * dy) / length
  const t = Math.min(1, Math.max(0, along))
  return Math.hypot(point.x - a.x - t * dx, point.y - a.y - t * dy)
}

function covers(shape: HighlightShape, point: Point): boolean {
  if (shape.kind === "area") return contains(shape.rect, point)
  if (shape.kind === "text") return shape.quads.some((quad) => contains(quad, point))
  const reach = shape.pen.weight / 2 + PEN_REACH_PT
  return shape.path.some((p, i) => distanceToSegment(point, shape.path[Math.max(0, i - 1)], p) <= reach)
}

/** The highlight drawn on top at a point of its page. */
export function highlightAt(highlights: Highlight[], point: Point): Highlight | undefined {
  return highlights.filter((highlight) => covers(highlight, point)).pop()
}

/** How far notes reach beyond each side of the page column. */
export function overhang({ columnWidth, height }: Metrics, notes: StickyNote[]) {
  return {
    left: Math.max(0, ...notes.map((n) => -n.x)),
    top: Math.max(0, ...notes.map((n) => -n.y)),
    right: Math.max(0, ...notes.map((n) => n.x + n.w - columnWidth)),
    bottom: Math.max(0, ...notes.map((n) => n.y + n.h - height)),
  }
}

/** The pages between two heights of the column. */
export function visibleRange({ pages }: Metrics, top: number, bottom: number): PageRange {
  const first = pages.find((p) => p.y + p.h >= top)?.page ?? pages.length
  const next = pages.find((p) => p.y > bottom)?.page ?? pages.length + 1
  return { first, last: Math.max(first, next - 1) }
}

/** The page that covers most of what lies between two heights of the column. */
export function mostVisiblePage({ pages }: Metrics, top: number, bottom: number): number {
  const cover = (p: PageBox) => Math.min(p.y + p.h, bottom) - Math.max(p.y, top)
  return pages.reduce((best, p) => (cover(p) > cover(best) ? p : best)).page
}

/** Where a point of a page is in the column. */
export const inColumn = (page: Point, { x, y }: Point): Point => ({ x: page.x + x, y: page.y + y })

/** How to place an element over a part of the column. */
export const frame = ({ x, y, w, h }: Bounds, scale: number) => ({
  left: x * scale,
  top: y * scale,
  width: w * scale,
  height: h * scale,
})
