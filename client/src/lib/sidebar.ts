import type { Settings } from "./types"

export type WidgetId = "references" | "highlights" | "captures" | "notes" | "textboxes" | "floats" | "formulas" | "translation" | "models"

export interface SidebarTool {
  id: WidgetId
  isHidden: boolean
}

const DEFAULT_ORDER: readonly WidgetId[] = ["references", "highlights", "captures", "notes", "textboxes", "floats", "formulas", "translation", "models"]
const HIDDEN = "-"

/** Every tool once: first the ones the setting names, in its order. One the setting does not know is shown. */
export function sidebarTools({ widget_order }: Pick<Settings, "widget_order">): SidebarTool[] {
  const named = (widget_order ?? "").split(",")
  return DEFAULT_ORDER.map((id) => {
    const isHidden = named.includes(HIDDEN + id)
    const at = named.indexOf(isHidden ? HIDDEN + id : id)
    return { id, isHidden, at: at < 0 ? named.length : at }
  })
    .sort((a, b) => a.at - b.at)
    .map(({ id, isHidden }) => ({ id, isHidden }))
}

export function sidebarSetting(tools: readonly SidebarTool[]): string {
  return tools.map(({ id, isHidden }) => (isHidden ? HIDDEN + id : id)).join(",")
}

export const isToolHidden = (settings: Pick<Settings, "widget_order">, id: WidgetId) =>
  sidebarTools(settings).some((tool) => tool.id === id && tool.isHidden)
