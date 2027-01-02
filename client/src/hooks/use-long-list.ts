import { useLayoutEffect, useRef, useState } from "react"
import { observeElementRect, useVirtualizer } from "@tanstack/react-virtual"

const ROWS_BEYOND = 8

interface Options {
  /** What the list scrolls in, with other things above it. */
  scroller: HTMLElement | null
  count: number
  keyOf: (index: number) => string
  /** The height of a row until it is measured. */
  usualRow: number
  /** The row that is on top at first, once for each `of`. */
  start?: { of: string | undefined; index: number }
}

/**
 * Only the rows in and around the view are there, because a list can have hundreds. Each row takes `measure` as its ref
 * and its index as `data-index`, and `style` keeps the room of those that are not there.
 */
export function useLongList<List extends HTMLElement>({ scroller, count, keyOf, usualRow, start }: Options) {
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
    // While it is hidden it has no height, and without its rows it would be empty for a frame when it is back.
    observeElementRect: (own, tell) => observeElementRect(own, (size) => size.height > 0 && tell(size)),
    scrollMargin: above,
    initialOffset: start && start.index * usualRow,
  })
  const startedFor = useRef<string | null>(null)
  useLayoutEffect(() => {
    if (!scroller || !start?.of || count === 0 || startedFor.current === start.of) return
    startedFor.current = start.of
    rows.scrollToIndex(start.index, { align: "start" })
  })
  const shown = rows.getVirtualItems()
  const paddingTop = shown.length > 0 ? shown[0].start - above : 0
  // The room of all before there is one, as a scroller that is as high as its rows would have no height and get none.
  const paddingBottom = rows.getTotalSize() - (shown.length > 0 ? shown[shown.length - 1].end - above : 0)
  return { list, indexes: shown.map(({ index }) => index), measure: rows.measureElement, style: { paddingTop, paddingBottom } }
}
