import type { Point } from "./types"

const MOST_PLACES = 100
/** Two places closer than this are the same, as a scroll ends at whole pixels. */
const SAME_PT = 3

interface Way {
  back: Point[]
  ahead: Point[]
  /** Where the last jump ended, unless the user came back from there. */
  landed: Point | null
}

/** Of each tab, for as long as the app runs. The points are the top left of the view, in the document. */
const ways = new Map<string, Way>()

function wayOf(tabId: string): Way {
  const way = ways.get(tabId) ?? { back: [], ahead: [], landed: null }
  ways.set(tabId, way)
  return way
}

const isSame = (a: Point, b: Point | null) => b !== null && Math.hypot(a.x - b.x, a.y - b.y) < SAME_PT

/** After a jump. `isStep` is for one of many in a row: nobody has read where the one before it ended. */
export function keepPlace(tabId: string, from: Point, to: Point, isStep = false) {
  const way = wayOf(tabId)
  if (!isStep || !isSame(from, way.landed)) way.back = [...way.back, from].slice(-MOST_PLACES)
  way.ahead = []
  way.landed = to
}

/** The place to go to from `here`, back or ahead. Null when there is none. */
export function takePlace(tabId: string, direction: "back" | "ahead", here: Point): Point | null {
  const way = wayOf(tabId)
  const to = way[direction].pop()
  if (!to) return null
  way[direction === "back" ? "ahead" : "back"].push(here)
  way.landed = null
  return to
}
