import { create } from "zustand"
import { DEFAULT_ZOOM_LEVEL } from "@/lib/prefs"

export const MIN_ZOOM_LEVEL = 0.5
export const MAX_ZOOM_LEVEL = 3
export const ZOOM_STEP = 0.05
/** The font size of the root element at a level of 1. */
export const BASE_FONT_SIZE_PX = 16

export const clampZoomLevel = (level: number) => Math.min(MAX_ZOOM_LEVEL, Math.max(MIN_ZOOM_LEVEL, level))

/** To whole percents. */
export const roundZoomLevel = (level: number) => Math.round(level * 100) / 100

interface ZoomStore {
  /** A factor, 1 is 100 %. */
  level: number
  setLevel: (level: number) => void
}

export const useZoomStore = create<ZoomStore>((set) => ({
  level: DEFAULT_ZOOM_LEVEL,
  setLevel: (level) => set({ level: clampZoomLevel(level) }),
}))
