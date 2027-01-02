import type { WidgetId } from "./sidebar"
import type { AppTheme } from "./theme"
import type { Task } from "./types"

const KEY = "underscore:prefs"

/** What the projects can be sorted by. */
export const PROJECT_ORDERS = ["opened", "added", "published"] as const
export type ProjectOrder = (typeof PROJECT_ORDERS)[number]

export interface Prefs {
  theme: AppTheme
  zoomLevel: number
  /** Null until the user chooses one. */
  language: string | null
  contentsWidth: number
  rightWidth: number
  contentsOpen: boolean
  rightPanel: WidgetId | null
  /** The first screen shows the projects that have all of these tags. */
  tagIds: string[]
  /** And that are of this venue. */
  venue: string | null
  projectOrder: ProjectOrder
  /** The oldest on top. */
  isOrderAscending: boolean
  /** Whether the main paper of a project stays on the left of two. */
  mainOnLeft: boolean
  /** Starred terms stand before the others. */
  starredFirst: boolean
  /** The papers that stay as they are though their letters cannot be copied. */
  garbledKept: string[]
  /** The ids of the APIs in the table of each task. */
  taskApis: Partial<Record<Task, string[]>>
}

export const DEFAULT_ZOOM_LEVEL = 1

const DEFAULTS: Prefs = {
  theme: "system",
  zoomLevel: DEFAULT_ZOOM_LEVEL,
  language: null,
  contentsWidth: 320,
  rightWidth: 380,
  contentsOpen: true,
  rightPanel: null,
  tagIds: [],
  venue: null,
  projectOrder: "opened",
  isOrderAscending: false,
  mainOnLeft: true,
  starredFirst: false,
  garbledKept: [],
  taskApis: {},
}

export function loadPrefs(): Prefs {
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return { ...DEFAULTS }
    const stored = JSON.parse(raw) as Partial<Prefs>
    const prefs = { ...DEFAULTS, ...stored }
    // An older version could sort by more.
    if (PROJECT_ORDERS.includes(prefs.projectOrder)) return prefs
    return { ...prefs, projectOrder: DEFAULTS.projectOrder, isOrderAscending: DEFAULTS.isOrderAscending }
  } catch {
    return { ...DEFAULTS }
  }
}

export function savePrefs(patch: Partial<Prefs>): Prefs {
  const next = { ...loadPrefs(), ...patch }
  try {
    localStorage.setItem(KEY, JSON.stringify(next))
  } catch {
  }
  return next
}
