import React from "react"
import ReactDOM from "react-dom/client"
import App from "./App"
import "./index.css"
import i18n from "@/i18n"
import { loadAndApplyTheme, watchSystemTheme } from "@/lib/theme"
import { AppDialogHost } from "@/components/app-dialog-host"
import { getCurrentWindow } from "@tauri-apps/api/window"
import { storeWhatIsWritten } from "@/stores/reader-store"

if (navigator.platform.startsWith("Mac")) document.documentElement.classList.add("platform-macos")

/** A pinch that nothing on the page takes would magnify the whole window. */
function keepWindowUnmagnified() {
  const keep = (e: WheelEvent) => {
    if (e.ctrlKey) e.preventDefault()
  }
  window.addEventListener("wheel", keep, { passive: false })
}

keepWindowUnmagnified()
loadAndApplyTheme()
watchSystemTheme()

/** The paper whose notes this window prints. The window of the app has none. */
const printed = new URLSearchParams(location.search).get("notes")

const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement)
if (printed) {
  // The app does not load with it what only this window needs.
  void import("@/components/export/printed-notes").then(({ PrintedNotes }) => root.render(<PrintedNotes paperKey={printed} />))
} else {
  // The window closes when this is done, also when it fails.
  void getCurrentWindow().onCloseRequested(() => storeWhatIsWritten().catch(() => {}))
  const render = () =>
    root.render(
      <React.StrictMode>
        <App />
        <AppDialogHost />
      </React.StrictMode>,
    )
  // Text without its font is laid out with each of the fonts named after it, and WebKitGTK looks for every one of them
  // again for each size and weight, which takes longer than this.
  const { common, status, home } = i18n.getResourceBundle(i18n.language, "translation")
  void document.fonts.load(`1em ${getComputedStyle(document.body).fontFamily}`, JSON.stringify([common, status, home])).then(render, render)
}
