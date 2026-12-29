import { create } from "zustand"
import type { Pane } from "./reader-store"
import type { Spot } from "./tab-groups"

/** The tab that is being dragged, and where it would be put down. */
export const useTabDragStore = create<{ tabId: string | null; spot: Spot | null }>(() => ({ tabId: null, spot: null }))

const isIn = ({ left, right, top, bottom }: DOMRect, x: number, y: number) => x >= left && x <= right && y >= top && y <= bottom

/** What is at a place on the screen: a gap in a row of tabs, or a half of the reader. */
export function spotAt(x: number, y: number): Spot | null {
  for (const row of document.querySelectorAll<HTMLElement>("[data-tab-row]")) {
    if (!isIn(row.getBoundingClientRect(), x, y)) continue
    const tabs = [...row.querySelectorAll<HTMLElement>("[data-tab]")]
    const next = tabs.find((tab) => {
      const { left, width } = tab.getBoundingClientRect()
      return tab.dataset.tab !== undefined && x < left + width / 2 && tab.dataset.kept === undefined
    })
    return { pane: row.dataset.tabRow as Pane, before: next?.dataset.tab ?? null }
  }
  const panes = document.querySelector("[data-panes]")?.getBoundingClientRect()
  if (!panes || !isIn(panes, x, y)) return null
  return { pane: x < panes.left + panes.width / 2 ? "left" : "right" }
}
