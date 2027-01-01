import { useEffect, useRef } from "react"
import { isImeComposing } from "@/lib/keyboard"

/** Ends a form in the settings with `Escape`, which would otherwise close all of them with what is typed. */
export function useEscape(onEnd: () => void) {
  const latest = useRef(onEnd)
  latest.current = onEnd
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const isListOpen = document.querySelector("[role=option], [role=menu], [role=alertdialog]") !== null
      if (e.key !== "Escape" || isListOpen || isImeComposing(e)) return
      e.stopImmediatePropagation()
      latest.current()
    }
    window.addEventListener("keydown", onKeyDown, true)
    return () => window.removeEventListener("keydown", onKeyDown, true)
  }, [])
}
