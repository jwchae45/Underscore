import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import {
  Cpu,
  FileText,
  GraduationCap,
  HardDrive,
  Languages,
  PanelRight,
  Plug,
  Settings2,
  Wrench,
  X,
  type LucideIcon,
} from "lucide-react"
import { GlossaryPanel } from "@/components/glossary/glossary-panel"
import { McpPanel } from "@/components/mcp/mcp-panel"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import { TermsIcon } from "@/lib/icons"
import { isImeComposing, isTextInput } from "@/lib/keyboard"
import { loadAndApplyTheme } from "@/lib/theme"
import { cn } from "@/lib/utils"
import { useAppDialogStore } from "@/stores/app-dialog-store"
import { useAppStore, useSettings, type SettingsSection } from "@/stores/app-store"
import { useStoredDraft, type DraftProps } from "./settings-draft"
import { DeveloperSection } from "./sections/developer-section"
import { GeneralSection } from "./sections/general-section"
import { ModelsSection } from "./sections/models-section"
import { PapersFolderSection } from "./sections/papers-folder-section"
import { Part } from "./sections/part"
import { ReaderSection } from "./sections/reader-section"
import { SidebarSection } from "./sections/sidebar-section"
import { SourcesSection } from "./sections/sources-section"
import { StorageSection } from "./sections/storage-section"
import { TranslationSection } from "./sections/translation-section"

/**
 * One that is eager is read while another is shown, so that it does not grow under the eyes when it is chosen. The others
 * ask the network, or are hardly ever chosen.
 */
const SECTIONS: { id: SettingsSection; icon: LucideIcon; isEager?: true }[] = [
  { id: "general", icon: Settings2, isEager: true },
  { id: "reader", icon: FileText, isEager: true },
  { id: "sidebar", icon: PanelRight, isEager: true },
  { id: "storage", icon: HardDrive },
  { id: "sources", icon: GraduationCap },
  { id: "translation", icon: Languages, isEager: true },
  { id: "glossary", icon: TermsIcon },
  { id: "models", icon: Cpu, isEager: true },
  { id: "mcp", icon: Plug, isEager: true },
  { id: "developer", icon: Wrench },
]

export function SettingsView({ section }: { section: SettingsSection }) {
  const { t } = useTranslation()
  const settings = useSettings()
  const openSettings = useAppStore((s) => s.openSettings)
  const closeSettings = useAppStore((s) => s.closeSettings)
  const { draft, edit, error } = useStoredDraft(settings)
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

  const draftProps: DraftProps = { draft, edit }

  function contentOf(id: SettingsSection) {
    switch (id) {
      case "general":
        return <GeneralSection {...draftProps} />
      case "reader":
        return <ReaderSection {...draftProps} />
      case "sidebar":
        return <SidebarSection {...draftProps} />
      case "storage":
        return (
          <>
            <Part title={t("settings.parts.papersFolder")}>
              <PapersFolderSection onMoving={setMoving} />
            </Part>
            <Part title={t("settings.parts.places")}>
              <StorageSection />
            </Part>
          </>
        )
      case "sources":
        return <SourcesSection {...draftProps} />
      case "translation":
        return <TranslationSection />
      case "glossary":
        return <GlossaryPanel />
      case "models":
        return <ModelsSection {...draftProps} />
      case "mcp":
        return <McpPanel />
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
                <div className="space-y-6">{contentOf(id)}</div>
              </div>
            </div>
          ))}
          {error !== null && (
            <p role="alert" className="shrink-0 border-t px-8 py-3 text-body text-destructive">
              {api.errorMessage(error)}
            </p>
          )}
        </div>
      </div>
    </div>
  )
}
