import * as api from "@/lib/api"
import { isMainTab } from "@/lib/tab-name"
import type { ProjectTab } from "@/lib/types"
import { useAppStore } from "./app-store"
import { otherPane, storeLeftDrafts, usePaneStore, type Pane } from "./reader-store"

/** Where a tab is put down: on the paper of a side, or in its row in front of another tab, or at the end with null. */
export type Spot = { pane: Pane; before?: string | null }

const paneOf = (tabId: string): Pane => (usePaneStore.getState().rightIds.includes(tabId) ? "right" : "left")

/** Whether a tab is the main paper and the user wants that on the left. */
export function isKeptLeft(tab: ProjectTab): boolean {
  const { project } = useAppStore.getState()
  return usePaneStore.getState().mainOnLeft && project !== null && isMainTab(project, tab)
}

export function inOrder(tabs: ProjectTab[]): ProjectTab[] {
  return [...tabs].sort((a, b) => Number(isKeptLeft(b)) - Number(isKeptLeft(a)) || a.tab_order - b.tab_order)
}

const groupOf = (pane: Pane) => inOrder(useAppStore.getState().tabs).filter((tab) => paneOf(tab.id) === pane)

const shownOn = (pane: Pane) =>
  pane === "right" ? usePaneStore.getState().rightTabId : (useAppStore.getState().tabs.find((tab) => tab.is_active)?.id ?? null)

/** The one before a tab that goes away, or the one after the first. */
function neighbourOf(tabId: string, group: ProjectTab[]): string | null {
  const at = group.findIndex((tab) => tab.id === tabId)
  return (group[at - 1] ?? group[at + 1])?.id ?? null
}

let last: Promise<unknown> = Promise.resolve()

/** One after the other, as each goes by the tabs that the one before leaves. */
const inTurn =
  <Args extends unknown[]>(work: (...args: Args) => Promise<void>) =>
  (...args: Args): Promise<void> => {
    const done = last.then(() => work(...args))
    last = done.catch(() => {})
    return done
  }

const isThere = (tabId: string) => useAppStore.getState().tabs.some((tab) => tab.id === tabId)

/** Shows these two next to each other, or only the left one, in one step: a tab cannot be on both sides in between. */
async function arrange(left: string, right: { ids: string[]; shown: string } | null, focused: Pane, closing?: string) {
  const { project, setTabs } = useAppStore.getState()
  if (!project) return
  if (shownOn("left") !== left) {
    // While the library cannot be written the tab would stay, and nothing would say that the text is not stored.
    await storeLeftDrafts()
    await api.projectActivateTab(project.id, left)
  }
  setTabs(closing ? await api.projectCloseTab(project.id, closing) : await api.projectTabs(project.id))
  usePaneStore.getState().setRight(right, focused)
}

const rightSide = () => {
  const { rightIds, rightTabId } = usePaneStore.getState()
  return rightTabId ? { ids: rightIds, shown: rightTabId } : null
}

async function show(tabId: string) {
  if (!isThere(tabId)) return
  const { focus, showOnRight } = usePaneStore.getState()
  const pane = paneOf(tabId)
  if (shownOn(pane) === tabId) return focus(pane)
  if (pane === "right") return showOnRight(tabId)
  await arrange(tabId, rightSide(), "left")
}

async function split(tabId: string) {
  const { tabs } = useAppStore.getState()
  const tab = tabs.find((one) => one.id === tabId)
  const read = shownOn("left")
  if (!tab || !read) return
  const [left, right] = isKeptLeft(tab) || tabId === read ? [tabId, read] : [read, tabId]
  if (left !== right) return arrange(left, { ids: [right], shown: right }, "right")
  // The one that is read moves over, and its neighbour comes in its place.
  const next = neighbourOf(tabId, inOrder(tabs))
  if (next && !isKeptLeft(tab)) await arrange(next, { ids: [tabId], shown: tabId }, "right")
}

async function reorder(tabId: string, { pane, before }: Spot) {
  const { project, tabs, setTabs } = useAppStore.getState()
  if (!project || before === undefined || before === tabId) return
  const ids = inOrder(tabs).map((tab) => tab.id).filter((id) => id !== tabId)
  const end = ids.reduce((end, id, i) => (paneOf(id) === pane ? i + 1 : end), 0)
  ids.splice(before === null ? end : ids.indexOf(before), 0, tabId)
  setTabs(tabs.map((tab) => ({ ...tab, tab_order: ids.indexOf(tab.id) })))
  setTabs(await api.projectOrderTabs(project.id, ids))
}

async function put(tabId: string, spot: Spot) {
  const tab = useAppStore.getState().tabs.find((one) => one.id === tabId)
  const { rightTabId, rightIds } = usePaneStore.getState()
  if (!tab || (spot.pane === "right" && isKeptLeft(tab))) return
  if (!rightTabId && spot.pane === "right") return split(tabId)
  const from = paneOf(tabId)
  if (from !== spot.pane && rightTabId) {
    const isLeaving = shownOn(from) === tabId
    const next = isLeaving ? neighbourOf(tabId, groupOf(from)) : shownOn(from)
    const there = useAppStore.getState().tabs.find((one) => one.id === shownOn(spot.pane))
    const swapped = next === null && there && !isKeptLeft(there) ? there.id : next
    const right = spot.pane === "right" ? [...rightIds, tabId].filter((id) => id !== swapped) : rightIds.filter((id) => id !== tabId)
    if (spot.pane === "right" && swapped) await arrange(swapped, { ids: right, shown: tabId }, "right")
    if (spot.pane === "left") {
      const ids = swapped && !right.includes(swapped) ? [...right, swapped] : right
      await arrange(tabId, swapped ? { ids, shown: swapped } : null, "left")
    }
  } else if (spot.before === undefined) await show(tabId)
  await reorder(tabId, spot)
}

async function close(tabId: string) {
  if (!isThere(tabId)) return
  const left = shownOn("left")
  if (!left) return
  const right = rightSide()
  const next = neighbourOf(tabId, groupOf(paneOf(tabId)))
  const { focused } = usePaneStore.getState()
  if (right?.ids.includes(tabId)) {
    const shown = right.shown === tabId ? next : right.shown
    const ids = right.ids.filter((id) => id !== tabId)
    return arrange(left, shown ? { ids, shown } : null, shown ? focused : "left", tabId)
  }
  if (left !== tabId) return arrange(left, right, focused, tabId)
  if (next) return arrange(next, right, focused, tabId)
  // Nothing is left on the left, so the right side becomes all there is.
  if (right) return arrange(right.shown, null, "left", tabId)
}

let latestShown = 0
const showLatest = inTurn(async (tabId: string, asked: number) => {
  if (asked === latestShown) await show(tabId)
})

/** Shows a tab on the side it belongs to, unless another one is asked for before its turn comes. */
export const showTab = (tabId: string) => showLatest(tabId, ++latestShown)

/** Opens the paper next to the one that is read, on the right as far as the main paper may leave the left. */
export const splitWith = inTurn(split)

/** Puts a dragged tab down. The last tab of a side changes places with the one that is shown on the other. */
export const putTab = inTurn(put)

export const closeTab = inTurn(close)

/** The pane that a paper which is opened from the one that is read goes to. */
export const paneForNew = (): Pane => {
  const { rightTabId, focused } = usePaneStore.getState()
  return rightTabId ? otherPane(focused) : "left"
}
