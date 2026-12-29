import { isPaperInverted, paperRenderingSetting } from "@/lib/paper-rendering"
import * as api from "@/lib/api"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import { sidebarSetting, sidebarTools, type SidebarTool } from "@/lib/sidebar"
import { saveTheme, type AppTheme } from "@/lib/theme"
import type { Palette, Settings, SettingsPatch } from "@/lib/types"
import { usePaneStore } from "@/stores/reader-store"
import { useZoomStore } from "@/stores/zoom-store"

/** What the sections edit and the save bar writes, all of it at once. */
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
