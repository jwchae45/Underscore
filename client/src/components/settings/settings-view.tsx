import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import {
  BookA,
  FolderOpen,
  Globe,
  HardDrive,
  GraduationCap,
  Info,
  Languages,
  Leaf,
  Palette,
  PanelRight,
  Plug,
  ScanText,
  Wrench,
  X,
  type LucideIcon,
} from "lucide-react"
import { McpPanel } from "@/components/mcp/mcp-panel"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import { isImeComposing, isTextInput } from "@/lib/keyboard"
import { loadAndApplyTheme } from "@/lib/theme"
import { cn } from "@/lib/utils"
import { useAppDialogStore } from "@/stores/app-dialog-store"
import { useAppStore, useSettings, type SettingsSection } from "@/stores/app-store"
import { draftOf, storeDraft, type DraftProps } from "./settings-draft"
import { AboutSection } from "./sections/about-section"
import { DeveloperSection } from "./sections/developer-section"
import { GeneralSection } from "./sections/general-section"
import { InterfaceSection } from "./sections/interface-section"
import { OpenAlexSection } from "./sections/openalex-section"
import { PaletteSection } from "./sections/palette-section"
import { ResourcesSection } from "./sections/resources-section"
import { ScansSection } from "./sections/scans-section"
import { SemanticScholarSection } from "./sections/semantic-scholar-section"
import { SidebarSection } from "./sections/sidebar-section"
import { StorageSection } from "./sections/storage-section"
import { TranslationSection } from "./sections/translation-section"

/**
 * One that is eager is read while another is shown, so that it does not grow under the eyes when it is chosen. The others
 * ask the network, or are hardly ever chosen.
 */
const SECTIONS: { id: SettingsSection; icon: LucideIcon; hasDraft: boolean; isEager?: true }[] = [
  { id: "general", icon: FolderOpen, hasDraft: false, isEager: true },
  { id: "storage", icon: HardDrive, hasDraft: false },
  { id: "openalex", icon: Globe, hasDraft: true },
  { id: "semantic_scholar", icon: GraduationCap, hasDraft: false, isEager: true },
  { id: "palette", icon: Palette, hasDraft: true, isEager: true },
  { id: "sidebar", icon: PanelRight, hasDraft: true, isEager: true },
  { id: "scans", icon: ScanText, hasDraft: false, isEager: true },
  { id: "translation", icon: BookA, hasDraft: false, isEager: true },
  { id: "resources", icon: Leaf, hasDraft: true, isEager: true },
  { id: "interface", icon: Languages, hasDraft: true, isEager: true },
  { id: "mcp", icon: Plug, hasDraft: false, isEager: true },
  { id: "about", icon: Info, hasDraft: false, isEager: true },
  { id: "developer", icon: Wrench, hasDraft: false },
]

type SaveResult = { kind: "saved" } | { kind: "failed"; reason: string }

export function SettingsView({ section }: { section: SettingsSection }) {
  const { t } = useTranslation()
  const settings = useSettings()
  const setSettings = useAppStore((s) => s.setSettings)
  const openSettings = useAppStore((s) => s.openSettings)
  const closeSettings = useAppStore((s) => s.closeSettings)
  const [draft, setDraft] = useState(() => draftOf(settings))
  const [result, setResult] = useState<SaveResult | null>(null)
  const [seen, setSeen] = useState<ReadonlySet<SettingsSection>>(new Set())
  useEffect(() => setSeen((s) => new Set(s).add(section)), [section])
  // No library is open while its files move, so there is nothing to go back to.
  const [isMoving, setMoving] = useState(false)

  useEffect(() => () => void loadAndApplyTheme(), [])

  useEffect(() => {
    if (isMoving) return
    function onKeyDown(e: KeyboardEvent) {
      // A question over the settings is closed first.
      const isAsked = useAppDialogStore.getState().current !== null
      if (e.key === "Escape" && !isImeComposing(e) && !isAsked) closeSettings()
      if (e.key === "@" && !isTextInput(e.target) && !isAsked) openSettings("developer")
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [closeSettings, openSettings, isMoving])

  const draftProps: DraftProps = {
    draft,
    edit: (patch) => {
      setDraft((d) => ({ ...d, ...patch }))
      setResult(null)
    },
  }

  const isChanged = JSON.stringify(draft) !== JSON.stringify(draftOf(settings))

  async function save() {
    try {
      const saved = await storeDraft(draft)
      setSettings(saved)
      setDraft(draftOf(saved))
      setResult({ kind: "saved" })
    } catch (error) {
      setResult({ kind: "failed", reason: api.errorMessage(error) })
    }
  }

  function contentOf(id: SettingsSection) {
    switch (id) {
      case "general":
        return <GeneralSection onMoving={setMoving} />
      case "storage":
        return <StorageSection />
      case "openalex":
        return <OpenAlexSection {...draftProps} />
      case "semantic_scholar":
        return <SemanticScholarSection />
      case "palette":
        return <PaletteSection {...draftProps} />
      case "sidebar":
        return <SidebarSection {...draftProps} />
      case "scans":
        return <ScansSection />
      case "translation":
        return <TranslationSection />
      case "resources":
        return <ResourcesSection {...draftProps} />
      case "interface":
        return <InterfaceSection {...draftProps} />
      case "mcp":
        return <McpPanel />
      case "about":
        return <AboutSection />
      case "developer":
        return <DeveloperSection />
    }
  }

  return (
    <div
      className="absolute inset-0 z-50 flex items-center justify-center bg-black/45 p-8"
      onPointerDown={(e) => e.target === e.currentTarget && !isMoving && closeSettings()}
    >
      <div
        role="dialog"
        aria-modal
        aria-label={t("settings.title")}
        className="flex h-full max-h-180 w-full max-w-5xl overflow-hidden rounded-2xl border bg-background shadow-2xl"
      >
        <aside className="flex w-60 shrink-0 flex-col border-r bg-muted/30">
          <h1 className="mb-2 mt-6 flex h-target items-center px-5 text-title">{t("settings.title")}</h1>
          <nav className="thin-scroll flex-1 overflow-y-auto pb-3 pl-2 pr-[calc(--spacing(2)-var(--scrollbar-size))]">
            {SECTIONS.filter(({ id }) => id !== "developer" || id === section).map(({ id, icon: Icon }) => (
              <button
                key={id}
                type="button"
                aria-current={id === section || undefined}
                disabled={isMoving}
                onClick={() => openSettings(id)}
                className={cn(
                  "flex h-row-target w-full items-center gap-3 rounded-md px-3 text-left text-body outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50",
                  id === section
                    ? "bg-foreground/12 font-medium text-foreground"
                    : "text-muted-foreground hover:bg-accent hover:text-foreground",
                )}
              >
                <Icon className="size-icon shrink-0" />
                <span className="truncate">{t(`settings.categories.${id}`)}</span>
              </button>
            ))}
          </nav>
        </aside>
        <div className="flex min-w-0 flex-1 flex-col">
          {SECTIONS.filter(({ id, isEager }) => id === section || isEager || seen.has(id)).map(({ id }) => (
            <div key={id} hidden={id !== section} className="thin-scroll flex-1 overflow-y-auto py-6 pl-8 pr-[calc(--spacing(8)-var(--scrollbar-size))]">
              <div className="mx-auto max-w-2xl space-y-6">
                <div className="flex items-center justify-between">
                  <h2 className="text-title">{t(`settings.categories.${id}`)}</h2>
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={closeSettings}
                    disabled={isMoving}
                    // Its cross, not its frame, ends where the fields end.
                    className="-mr-3.5"
                    title={t("common.close")}
                    aria-label={t("common.close")}
                  >
                    <X />
                  </Button>
                </div>
                {contentOf(id)}
              </div>
            </div>
          ))}
          {SECTIONS.some((s) => s.id === section && s.hasDraft) && (
            <div className="shrink-0 border-t bg-background px-8 py-3">
              <div className="mx-auto flex max-w-2xl items-center justify-end gap-4">
                {result && (
                  <p className={cn("text-label", result.kind === "failed" ? "text-destructive" : "text-muted-foreground")}>
                    {result.kind === "failed" ? result.reason : t("settings.saved")}
                  </p>
                )}
                <Button disabled={!isChanged} onClick={() => void save()}>{t("common.save")}</Button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
