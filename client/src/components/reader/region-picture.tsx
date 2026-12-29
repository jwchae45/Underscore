import { useEffect, useRef, useState } from "react"
import { clear, putOn, showRegionPicture } from "@/lib/page-picture"
import type { Bounds } from "@/lib/types"

interface Options {
  paperKey: string
  page: number
  region: Bounds
  /** Device pixels per point. */
  renderScale: number
  /** How long to wait before a drawing that replaces another one. The first is made at once. */
  settleMs?: number
}

/** Draws a part of a page on the canvas that gets the `ref`. What was drawn before stays until it is drawn anew. */
export function useRegionPicture({ paperKey, page, region: { x, y, w, h }, renderScale, settleMs = 0 }: Options) {
  const ref = useRef<HTMLCanvasElement>(null)
  /** The canvas can come later than the hook, in a popup, and is gone from `ref` when it has to be cleared. */
  const drawnOn = useRef<HTMLCanvasElement>(null)
  const [isDrawn, setIsDrawn] = useState(false)
  useEffect(() => {
    let isCurrent = true
    const draw = () =>
      showRegionPicture(paperKey, page, { x, y, w, h }, renderScale, (image) => {
        if (!isCurrent || !ref.current) return
        drawnOn.current = ref.current
        putOn(ref.current, image)
        setIsDrawn(true)
      })
    const timer = setTimeout(() => void draw().catch(() => {}), isDrawn ? settleMs : 0)
    return () => {
      isCurrent = false
      clearTimeout(timer)
    }
    // That it is drawn is no reason to draw again.
  }, [paperKey, page, x, y, w, h, renderScale, settleMs])
  useEffect(
    () => () => {
      if (drawnOn.current) clear(drawnOn.current)
    },
    [],
  )
  return { ref, isDrawn }
}
