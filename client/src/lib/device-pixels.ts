import { useSyncExternalStore } from "react"

function subscribe(onChange: () => void): () => void {
  let query: MediaQueryList
  // A query matches one ratio, so it tells of one change only.
  const listen = () => {
    query = matchMedia(`(resolution: ${devicePixelRatio}dppx)`)
    query.addEventListener("change", change)
  }
  const change = () => {
    query.removeEventListener("change", change)
    listen()
    onChange()
  }
  listen()
  return () => query.removeEventListener("change", change)
}

/** Device pixels per CSS pixel. The value changes when the window moves to another screen. */
export function usePixelRatio(): number {
  return useSyncExternalStore(subscribe, () => devicePixelRatio)
}

/** A length in whole device pixels. An image is only sharp in a box that starts and ends on one. */
export function snap(length: number, pixelRatio: number): number {
  return Math.round(length * pixelRatio) / pixelRatio
}
