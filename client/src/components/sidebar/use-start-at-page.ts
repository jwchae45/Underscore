import { useLayoutEffect, useRef } from "react"
import { useReader } from "@/stores/reader-store"

/**
 * Shows a list that goes through the paper from the page that is read, once for each paper. `pages` has the page of each
 * child of the list.
 */
export function useStartAtPage(paperKey: string | undefined, pages: number[]) {
  const list = useRef<HTMLDivElement>(null)
  const reader = useReader()
  const startedFor = useRef<string | null>(null)
  const isFilled = pages.length > 0
  useLayoutEffect(() => {
    if (!paperKey || !isFilled || startedFor.current === paperKey) return
    startedFor.current = paperKey
    const { currentPage } = reader.getState()
    const next = pages.findIndex((page) => page >= currentPage)
    list.current!.children[next < 0 ? pages.length - 1 : next].scrollIntoView({ block: "start" })
  }, [paperKey, isFilled])
  return list
}
