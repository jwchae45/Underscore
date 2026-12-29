import type { ComponentType } from "react"
import { CaptureIcon, FloatsIcon, FormulasIcon, HighlightIcon, ModelsIcon, NoteIcon, ReferencesIcon, TermsIcon, TextBoxIcon } from "./icons"
import type { WidgetId } from "./sidebar"

export const TOOL_ICONS: Record<WidgetId, ComponentType> = {
  references: ReferencesIcon,
  highlights: HighlightIcon,
  captures: CaptureIcon,
  notes: NoteIcon,
  textboxes: TextBoxIcon,
  floats: FloatsIcon,
  formulas: FormulasIcon,
  translation: TermsIcon,
  models: ModelsIcon,
}
