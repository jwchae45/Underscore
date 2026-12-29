import { useRef, useState } from "react"
import { isPaperInverted, paperRenderingSetting } from "@/lib/paper-rendering"
import * as api from "@/lib/api"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import { sidebarSetting, sidebarTools, type SidebarTool } from "@/lib/sidebar"
import { saveTheme, type AppTheme } from "@/lib/theme"
import type { Palette, Settings, SettingsPatch } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { usePaneStore } from "@/stores/reader-store"
import { useZoomStore } from "@/stores/zoom-store"

/** What the sections edit. */
export interface SettingsDraft {
  openalexBaseUrl: string
  palette: Palette
  sidebarTools: SidebarTool[]
  paperInverted: boolean
  exportFont: string
  noteFontPt: number
  backgroundOnBattery: boolean
  theme: AppTheme
  zoomLevel: number
  mainOnLeft: boolean
}

export interface DraftProps {
  draft: SettingsDraft
  edit: (patch: Partial<SettingsDraft>) => void
}

export function draftOf(settings: Settings): SettingsDraft {
  const { theme, zoomLevel, mainOnLeft } = loadPrefs()
  return {
    openalexBaseUrl: settings.openalex_base_url,
    palette: settings.palette,
    sidebarTools: sidebarTools(settings),
    paperInverted: isPaperInverted(settings),
    exportFont: settings.export_font ?? "",
    noteFontPt: settings.note_font_pt,
    backgroundOnBattery: settings.background_on_battery,
    theme,
    zoomLevel,
    mainOnLeft,
  }
}

function patchOf(draft: SettingsDraft): SettingsPatch {
  return {
    openalex_base_url: draft.openalexBaseUrl,
    palette: draft.palette,
    widget_order: sidebarSetting(draft.sidebarTools),
    paper_rendering: paperRenderingSetting(draft.paperInverted),
    export_font: draft.exportFont,
    note_font_pt: draft.noteFontPt,
    background_on_battery: draft.backgroundOnBattery,
  }
}

/** Fails without a change when the library refuses a value. */
export async function storeDraft(draft: SettingsDraft): Promise<Settings> {
  const saved = await api.settingsUpdate(patchOf(draft))
  saveTheme(draft.theme)
  savePrefs({ zoomLevel: draft.zoomLevel })
  useZoomStore.getState().setLevel(draft.zoomLevel)
  usePaneStore.getState().setMainOnLeft(draft.mainOnLeft)
  return saved
}

/** A draft that is stored with every change. One that the library refuses goes back to what is stored. */
export function useStoredDraft(settings: Settings): DraftProps & { error: unknown } {
  const [draft, setDraft] = useState(() => draftOf(settings))
  const [error, setError] = useState<unknown>(null)
  const wanted = useRef(draft)
  const isStoring = useRef(false)

  /** One after the other, since a color that is dragged changes faster than it is stored. */
  async function store() {
    if (isStoring.current) return
    isStoring.current = true
    let stored: SettingsDraft | null = null
    try {
      while (stored !== wanted.current) {
        stored = wanted.current
        useAppStore.getState().setSettings(await storeDraft(stored))
      }
      setError(null)
    } catch (err) {
      setError(err)
      wanted.current = draftOf(useAppStore.getState().settings!)
      setDraft(wanted.current)
    } finally {
      isStoring.current = false
    }
  }

  function edit(patch: Partial<SettingsDraft>) {
    wanted.current = { ...wanted.current, ...patch }
    setDraft(wanted.current)
    void store()
  }

  return { draft, edit, error }
}
