import { isTauri } from "@tauri-apps/api/core"
import { getCurrentWindow } from "@tauri-apps/api/window"
import * as api from "./api"
import { loadPrefs, savePrefs } from "./prefs"

export type AppTheme = "light" | "dark" | "system"

const systemDark = matchMedia("(prefers-color-scheme: dark)")
let applied: AppTheme | null = null

/** Which of the two a choice means now. */
export function resolvedTheme(theme: AppTheme): "light" | "dark" {
  if (theme !== "system") return theme
  return systemDark.matches ? "dark" : "light"
}

function setRootClass(theme: AppTheme) {
  const { classList } = document.documentElement
  classList.remove("light", "dark")
  classList.add(resolvedTheme(theme))
  void keepBackground()
}

/** The next window has this color until its page is there. */
async function keepBackground() {
  if (!isTauri()) return
  const context = new OffscreenCanvas(1, 1).getContext("2d")!
  context.fillStyle = getComputedStyle(document.body).backgroundColor
  context.fillRect(0, 0, 1, 1)
  const [red, green, blue] = context.getImageData(0, 0, 1, 1).data
  try {
    await api.windowBackgroundKeep([red, green, blue])
  } catch {
    // The next window only begins in another color.
  }
}

async function setWindowTheme(theme: AppTheme) {
  if (!isTauri()) return
  try {
    // A window with a theme of its own can report that one as `prefers-color-scheme`, so `system` must not name one.
    await getCurrentWindow().setTheme(theme === "system" ? null : theme)
  } catch {
    // The page has its theme without the frame of the window.
  }
}

/** Shows a theme without saving it. */
export function applyTheme(theme: AppTheme): void {
  applied = theme
  setRootClass(theme)
  void setWindowTheme(theme)
}

export function saveTheme(theme: AppTheme): void {
  savePrefs({ theme })
  applyTheme(theme)
}

export function loadAndApplyTheme(): void {
  applyTheme(loadPrefs().theme)
}

/** For as long as the app runs. */
export function watchSystemTheme(): void {
  systemDark.addEventListener("change", () => {
    if (applied) setRootClass(applied)
  })
}
