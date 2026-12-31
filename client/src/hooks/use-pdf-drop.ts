import { useEffect, useRef, useState } from "react"
import { getCurrentWebview } from "@tauri-apps/api/webview"

const pdfsAmong = (paths: string[]) => paths.filter((path) => path.toLowerCase().endsWith(".pdf"))

/** Takes the PDFs that are dropped onto the window. Tells whether some are held over it. */
export function usePdfDrop(isWanted: boolean, onDrop: (paths: string[]) => void): boolean {
  const [isOver, setOver] = useState(false)
  const latest = useRef({ isWanted, onDrop })
  latest.current = { isWanted, onDrop }
  useEffect(() => {
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      const { isWanted, onDrop } = latest.current
      if (payload.type === "enter") setOver(isWanted && pdfsAmong(payload.paths).length > 0)
      if (payload.type === "leave" || payload.type === "drop") setOver(false)
      if (payload.type !== "drop" || !isWanted) return
      const paths = pdfsAmong(payload.paths)
      if (paths.length > 0) onDrop(paths)
    })
    return () => void stop.then((stop) => stop())
  }, [])
  return isOver
}
