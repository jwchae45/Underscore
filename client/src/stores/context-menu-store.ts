import type { MouseEvent } from "react"
import type { LucideIcon } from "lucide-react"
import { create } from "zustand"
import type { ColorId } from "@/lib/types"

export interface MenuAction {
  kind: "action"
  label: string
  icon?: LucideIcon
  run: () => unknown
  isDestructive?: boolean
  isDisabled?: boolean
}

export type MenuEntry =
  | MenuAction
  | { kind: "colors"; chosen: ColorId | null; choose: (id: ColorId) => unknown }
  | { kind: "textColors"; chosen: string | null; choose: (color: string | null) => unknown }
  | { kind: "separator" }

export const SEPARATOR: MenuEntry = { kind: "separator" }

interface ContextMenuState {
  menu: { x: number; y: number; entries: MenuEntry[] } | null
  close: () => void
}

export const useContextMenuStore = create<ContextMenuState>((set) => ({
  menu: null,
  close: () => set({ menu: null }),
}))

/** Shows what can be done with the thing that was clicked, in place of the menu of the things around it. */
export function openMenu(e: MouseEvent | globalThis.MouseEvent, entries: MenuEntry[]) {
  e.preventDefault()
  e.stopPropagation()
  useContextMenuStore.setState({ menu: { x: e.clientX, y: e.clientY, entries } })
}
