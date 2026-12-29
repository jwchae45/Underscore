import { useEffect, useState, type ComponentType } from "react"
import { SunMoon } from "lucide-react"
import { useTranslation } from "react-i18next"
import { PaperLinkButtons } from "@/components/paper-links"
import { CaptureIcon, FloatsIcon, FormulasIcon, HighlightIcon, ModelsIcon, NoteIcon, ReferencesIcon, TermsIcon, TextBoxIcon } from "@/lib/icons"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { isPaperInverted, paperRenderingSetting } from "@/lib/paper-rendering"
import { sidebarTools, type WidgetId } from "@/lib/sidebar"
import type { PaperLinks } from "@/lib/types"
import { useAppStore, useCanTranslate, useSettings } from "@/stores/app-store"
import { useReaderStore } from "@/stores/reader-store"

const ICONS: Record<WidgetId, ComponentType> = {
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

/** Of the paper that is read. */
function OwnLinks() {
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const [found, setFound] = useState<{ paperKey: string; links: PaperLinks } | null>(null)
  useEffect(() => {
    if (!paperKey) return
    void api.paperLinks(paperKey).then((links) => setFound({ paperKey, links }), () => {})
  }, [paperKey])
  if (!found || found.paperKey !== paperKey || !(found.links.repository || found.links.site)) return null
  return (
    <>
      <div role="separator" className="my-1 h-px w-6 bg-border" />
      <PaperLinkButtons links={found.links} side="left" />
    </>
  )
}

/** At the far end, as it changes every paper and shows nothing beside it. */
function InvertButton() {
  const { t } = useTranslation()
  const settings = useSettings()
  const setSettings = useAppStore((s) => s.setSettings)
  const hasPaper = useReaderStore((s) => s.paper !== null)
  const tool = useReaderStore((s) => s.tool)
  const setTool = useReaderStore((s) => s.setTool)
  const invert = isPaperInverted(settings)
  if (!hasPaper) return null

  async function toggle() {
    // Its regions are of use only while the paper is inverted.
    if (tool === "figure") setTool(null)
    const paper_rendering = paperRenderingSetting(!invert)
    // Seen at once, and stored while it is already seen.
    setSettings({ ...settings, paper_rendering })
    setSettings(await api.settingsUpdate({ paper_rendering }).catch(() => settings))
  }

  return (
    <IconButton label={t("reader.invert")} side="left" aria-pressed={invert} onClick={() => void toggle()} className="mt-auto">
      <SunMoon />
    </IconButton>
  )
}

/** What the right side can show. It stays while nothing is shown. */
export function ToolRail() {
  const { t } = useTranslation()
  const canTranslate = useCanTranslate()
  const canReadFormulas = useAppStore((s) => s.formulaModel?.state === "ready")
  const hasFormulas = useReaderStore((s) => s.formulas.size > 0)
  const canShow: Partial<Record<WidgetId, boolean>> = { translation: canTranslate, formulas: canReadFormulas || hasFormulas }
  const tools = sidebarTools(useSettings()).filter(({ id, isHidden }) => !isHidden && (canShow[id] ?? true))
  const shown = useAppStore((s) => s.rightPanel)
  const show = useAppStore((s) => s.setRightPanel)
  return (
    <nav aria-label={t("sidebar.title")} className="flex shrink-0 flex-col items-center gap-1 border-l bg-muted/50 px-1.5 py-2">
      {tools.map(({ id }) => {
        const Icon = ICONS[id]
        return (
          <IconButton
            key={id}
            label={t(`sidebar.${id}`)}
            side="left"
            aria-pressed={shown === id}
            onClick={() => show(shown === id ? null : id)}
          >
            <Icon />
          </IconButton>
        )
      })}
      <OwnLinks />
      <InvertButton />
    </nav>
  )
}
