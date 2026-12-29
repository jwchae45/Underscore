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

/** A window with a theme of its own can report that one as `prefers-color-scheme`, so `system` must not name one. */
const ownTheme = (theme: AppTheme) => (theme === "system" ? null : theme)

function setRootClass(theme: AppTheme) {
  const { classList } = document.documentElement
  classList.remove("light", "dark")
  classList.add(resolvedTheme(theme))
  void keepLook(theme)
}

/** The next window looks like this until its page is there. */
async function keepLook(theme: AppTheme) {
  if (!isTauri()) return
  const context = new OffscreenCanvas(1, 1).getContext("2d")!
  context.fillStyle = getComputedStyle(document.body).backgroundColor
  context.fillRect(0, 0, 1, 1)
  const [red, green, blue] = context.getImageData(0, 0, 1, 1).data
  try {
    await api.windowLookKeep({ background: [red, green, blue], theme: ownTheme(theme) })
  } catch {
    // The next window only begins in another look.
  }
}

async function setWindowTheme(theme: AppTheme) {
  if (!isTauri()) return
  try {
    await getCurrentWindow().setTheme(ownTheme(theme))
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
