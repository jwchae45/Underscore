import { useEffect, useLayoutEffect, useRef, useState, type FocusEvent, type PointerEvent, type RefObject } from "react"

/** Shorter than this the pointer only passes over a row. */
const STAYS_MS = 300
/** How long one takes to open and to close. */
export const FOLD_MS = 200

/** It moves only when the first one opens and when the last one closes, and not on the way from one to the next. */
export type FoldState = "closed" | "opening" | "open" | "closing"

interface Unfolded {
  id: string | null
  moves: boolean
  /** The one that is on its way to be closed. */
  closing: string | null
}
const NOTHING: Unfolded = { id: null, moves: true, closing: null }

/** The rows as they are while none is open. */
interface Folded {
  /** Where the first one begins, below what stands above the list. */
  start: number
  /** From there on. */
  ends: number[]
  scrollTop: number
}

const rowAt = (ends: number[], y: number) => (y < 0 ? -1 : ends.findIndex((end) => y < end))

/**
 * Opens the row of a list where the pointer stays, downwards. The way to the next row is as long as a folded one, as if
 * nothing was open. The rows are the children of the element that takes `listProps`, in the order of `ids`.
 */
export function useUnfolding(ids: string[], onPoint?: (id: string | null) => void, given?: RefObject<HTMLDivElement | null>) {
  const [unfolded, setUnfolded] = useState(NOTHING)
  const own = useRef<HTMLDivElement>(null)
  const list = given ?? own
  const folded = useRef<Folded | null>(null)
  const pointedId = useRef<string | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  /** Where a row was on the screen before the one above it closed. */
  const kept = useRef<{ row: Element; top: number } | null>(null)
  useEffect(() => () => clearTimeout(timer.current), [])

  const viewOf = () => list.current!.parentElement!
  function measure(): Folded {
    let end = 0
    const ends = [...list.current!.children].map((row) => (end += row.getBoundingClientRect().height))
    const { scrollTop } = viewOf()
    const start = list.current!.getBoundingClientRect().top - viewOf().getBoundingClientRect().top + scrollTop
    return { start, ends, scrollTop }
  }

  function show(id: string) {
    if (id === pointedId.current) return
    pointedId.current = id
    onPoint?.(id)
    clearTimeout(timer.current)
    if (unfolded.id !== null) setUnfolded({ id, moves: false, closing: null })
    else timer.current = setTimeout(() => setUnfolded({ id, moves: true, closing: null }), STAYS_MS)
  }

  function leave() {
    folded.current = null
    pointedId.current = null
    onPoint?.(null)
    clearTimeout(timer.current)
    if (unfolded.id === null) return
    setUnfolded({ id: null, moves: true, closing: unfolded.id })
    timer.current = setTimeout(() => setUnfolded(NOTHING), FOLD_MS)
  }

  /** The fields make their row higher, and whoever writes there does not look for another one. */
  const isWriting = () => list.current!.querySelector("input, textarea") !== null

  function onPointerMove({ clientY }: PointerEvent) {
    if (isWriting()) return
    if (unfolded.id === null || folded.current?.ends.length !== ids.length) {
      // One that is still closing is higher than a folded one.
      if (unfolded.closing !== null) return
      folded.current = measure()
    }
    const { start, ends, scrollTop } = folded.current!
    const at = rowAt(ends, clientY - viewOf().getBoundingClientRect().top + scrollTop - start)
    // Beyond the last row that one stays open.
    if (at >= 0) show(ids[at])
  }

  /** Scrolling shows the rest of what is open. Only when that is out from under the pointer another one opens. */
  function onScroll(pointerY: number) {
    if (unfolded.id === null || !folded.current || isWriting()) return
    const rows = [...list.current!.children]
    const at = rows.findIndex((row) => pointerY < row.getBoundingClientRect().bottom)
    if (at < 0 || ids[at] === unfolded.id) return
    const { start, ends } = folded.current
    const { top } = rows[at].getBoundingClientRect()
    if (pointerY < top) return
    const begin = at === 0 ? 0 : ends[at - 1]
    const within = Math.min(pointerY - top, ends[at] - begin - 1)
    folded.current.scrollTop = start + begin + within - (pointerY - viewOf().getBoundingClientRect().top)
    kept.current = { row: rows[at], top }
    show(ids[at])
  }
  const pointerY = useRef<number | null>(null)
  const scrolled = useRef(onScroll)
  scrolled.current = onScroll
  useEffect(() => {
    const view = list.current?.parentElement
    if (!view) return
    const onViewScroll = () => pointerY.current !== null && scrolled.current(pointerY.current)
    view.addEventListener("scroll", onViewScroll, { passive: true })
    return () => view.removeEventListener("scroll", onViewScroll)
  }, [ids.length > 0])
  useLayoutEffect(() => {
    if (!kept.current) return
    const { row, top } = kept.current
    kept.current = null
    viewOf().scrollTop += row.getBoundingClientRect().top - top
  }, [unfolded])

  return {
    listProps: {
      ref: list,
      onPointerMove: (e: PointerEvent) => {
        pointerY.current = e.clientY
        onPointerMove(e)
      },
      onPointerLeave: () => {
        pointerY.current = null
        leave()
      },
      // For the keyboard, which goes from row to row.
      onFocus: (e: FocusEvent) => {
        const at = e.target.matches(":focus-visible") ? [...list.current!.children].findIndex((row) => row.contains(e.target)) : -1
        if (at >= 0) show(ids[at])
      },
      onBlur: (e: FocusEvent) => {
        if (pointerY.current === null && !list.current!.contains(e.relatedTarget)) leave()
      },
    },
    stateOf: (id: string): FoldState => {
      if (id === unfolded.id) return unfolded.moves ? "opening" : "open"
      return id === unfolded.closing ? "closing" : "closed"
    },
  }
}
