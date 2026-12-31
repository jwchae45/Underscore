import type { KeyboardEvent as ReactKeyboardEvent } from "react"

interface Combination {
  /** `main` is Command on a Mac and Ctrl elsewhere. */
  held?: "main" | "ctrl" | "alt"
  /** Left out where a keyboard may need it to type the key. */
  shift?: boolean
  /** As the event names it, in small letters. */
  key: string
}

/** Every way to do something with the keyboard, the usual one first. In the order that the settings list them. */
const SHORTCUTS = {
  settings: [{ held: "main", key: "," }],
  find: [{ held: "main", key: "f" }],
  back: [{ held: "alt", shift: false, key: "arrowleft" }],
  ahead: [{ held: "alt", shift: false, key: "arrowright" }],
  zoomIn: [{ held: "main", key: "+" }, { held: "main", key: "=" }],
  zoomOut: [{ held: "main", key: "-" }],
  zoomReset: [{ held: "main", key: "0" }],
  undo: [{ held: "main", shift: false, key: "z" }],
  redo: [{ held: "main", key: "y" }, { held: "main", shift: true, key: "z" }],
  nextTab: [{ held: "ctrl", shift: false, key: "tab" }],
  previousTab: [{ held: "ctrl", shift: true, key: "tab" }],
  closeTab: [{ held: "ctrl", key: "w" }],
  drop: [{ key: "escape" }],
} satisfies Record<string, Combination[]>

export type Shortcut = keyof typeof SHORTCUTS
export const SHORTCUT_NAMES = Object.keys(SHORTCUTS) as Shortcut[]

const isMac = navigator.platform.startsWith("Mac")

/** The one that a press of keys stands for, whatever has the focus. */
export function shortcutOf(event: KeyboardEvent | ReactKeyboardEvent): Shortcut | undefined {
  const { ctrlKey, metaKey, altKey, shiftKey } = event
  const isHeld = (held: Combination["held"]) => {
    const wanted = { ctrl: held === "ctrl" || (held === "main" && !isMac), meta: held === "main" && isMac, alt: held === "alt" }
    return ctrlKey === wanted.ctrl && metaKey === wanted.meta && altKey === wanted.alt
  }
  return SHORTCUT_NAMES.find((name) =>
    (SHORTCUTS[name] as Combination[]).some(
      ({ held, shift, key }) => isHeld(held) && (shift ?? shiftKey) === shiftKey && event.key.toLowerCase() === key,
    ),
  )
}

const WRITTEN: Record<string, string> = { arrowleft: "←", arrowright: "→", tab: "Tab", escape: "Esc" }

/** As the system writes it. */
export function keysOf(name: Shortcut): string {
  const [{ held, shift, key }] = SHORTCUTS[name] as Combination[]
  const letter = WRITTEN[key] ?? key.toUpperCase()
  if (isMac) return [held === "ctrl" && "⌃", held === "alt" && "⌥", shift && "⇧", held === "main" && "⌘", letter].filter(Boolean).join("")
  return [held === "alt" ? "Alt" : held && "Ctrl", shift && "Shift", letter].filter(Boolean).join("+")
}
