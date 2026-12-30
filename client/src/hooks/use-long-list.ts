import { useLayoutEffect, useRef, useState } from "react"
import { useVirtualizer } from "@tanstack/react-virtual"

const ROWS_BEYOND = 8

interface Options {
  /** What the list scrolls in, with other things above it. */
  scroller: HTMLElement | null
  count: number
  keyOf: (index: number) => string
  /** The height of a row until it is measured. */
  usualRow: number
}

/**
 * Only the rows in and around the view are there, because a list can have hundreds. Each row takes `measure` as its ref
 * and its index as `data-index`, and `style` keeps the room of those that are not there.
 */
export function useLongList<List extends HTMLElement>({ scroller, count, keyOf, usualRow }: Options) {
  const list = useRef<List>(null)
  const [above, setAbove] = useState(0)
  useLayoutEffect(() => {
    if (scroller) setAbove(list.current!.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop)
  })
  const rows = useVirtualizer({
    count,
    getScrollElement: () => scroller,
    estimateSize: () => usualRow,
    getItemKey: keyOf,
    overscan: ROWS_BEYOND,
    scrollMargin: above,
  })
  const shown = rows.getVirtualItems()
  const paddingTop = shown.length > 0 ? shown[0].start - above : 0
  const paddingBottom = shown.length > 0 ? rows.getTotalSize() - (shown[shown.length - 1].end - above) : 0
  return { list, indexes: shown.map(({ index }) => index), measure: rows.measureElement, style: { paddingTop, paddingBottom } }
}
