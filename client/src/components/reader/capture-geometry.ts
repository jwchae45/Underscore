import type { Bounds, Point } from "@/lib/types"

const MIN_SHORT_SIDE = 40
const OPENING_RATIO = 1.15

export interface Area {
  w: number
  h: number
}

const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(value, max))

/** The nearest window of this shape that is large enough to be handled and lies inside the workspace. */
export function fitWindow({ x, y, w }: Bounds, ratio: number, area: Area): Bounds {
  const least = MIN_SHORT_SIDE * Math.max(1, ratio)
  const most = Math.max(least, Math.min(area.w, area.h * ratio))
  const width = clamp(w, least, most)
  const height = width / ratio
  return {
    x: clamp(x, 0, Math.max(0, area.w - width)),
    y: clamp(y, 0, Math.max(0, area.h - height)),
    w: width,
    h: height,
  }
}

/** The window made larger or smaller, with the point under `at` staying where it is as far as the workspace allows. */
export function zoomWindow(window: Bounds, factor: number, at: Point, area: Area): Bounds {
  const ratio = window.w / window.h
  const { w, h } = fitWindow({ ...window, w: window.w * factor }, ratio, area)
  const grown = w / window.w
  const x = at.x - (at.x - window.x) * grown
  const y = at.y - (at.y - window.y) * grown
  return fitWindow({ x, y, w, h }, ratio, area)
}

/** Where the window of a new capture opens: around the place it was taken from, a little larger. */
export function openingWindow(taken: Bounds, area: Area): Bounds {
  const centre = { x: taken.x + taken.w / 2, y: taken.y + taken.h / 2 }
  return zoomWindow(taken, OPENING_RATIO, centre, area)
}
