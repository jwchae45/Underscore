import type { Settings } from "./types"

const INVERTED = "invert"

export function isPaperInverted(settings: Settings): boolean {
  return settings.paper_rendering === INVERTED
}

export function paperRenderingSetting(inverted: boolean): string {
  return inverted ? INVERTED : ""
}
