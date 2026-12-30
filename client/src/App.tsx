import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { RefreshCw } from "lucide-react"
import type { Project } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { useUpdateStore } from "@/stores/update-store"
import { BASE_FONT_SIZE_PX, useZoomStore } from "@/stores/zoom-store"
import { isImeComposing } from "@/lib/keyboard"
import { watchMemory } from "@/lib/memory-history"
import { loadPrefs } from "@/lib/prefs"
import { ContextMenu } from "@/components/context-menu"
import { ErrorBoundary } from "@/components/error-boundary"
import { ExportDialog } from "@/components/export/export-dialog"
import { Failure } from "@/components/failure"
import { HomeScreen } from "@/components/home/home-screen"
import { ProjectEditDialog } from "@/components/home/project-edit-dialog"
import { IngestDialog } from "@/components/ingest/ingest-dialog"
import { McpScreen } from "@/components/mcp/mcp-screen"
import { SettingsView } from "@/components/settings/settings-view"
import { SetupScreen } from "@/components/setup/setup-screen"
import { PapersFolderPrompt } from "@/components/storage/papers-folder-prompt"
import { StorageNotices } from "@/components/storage/storage-notice"
import { Button } from "@/components/ui/button"
import { TooltipProvider } from "@/components/ui/tooltip"

/** Two thirds of the program. The first screen does not wait for it, and it is there before a paper is opened. */
let workspace: typeof import("@/components/layout/workspace") | null = null
async function loadWorkspace() {
  workspace ??= await import("@/components/layout/workspace")
}

/** Not by `lazy`, which holds back what it shows for 0.3 s even when it is there already. */
function OpenedProject({ project }: { project: Project }) {
  const [, setIsLoaded] = useState(workspace !== null)
  useEffect(() => {
    if (!workspace) void loadWorkspace().then(() => setIsLoaded(true))
  }, [])
  return workspace && <workspace.Workspace project={project} />
}

function applyDocumentZoom(level: number) {
  document.documentElement.style.fontSize = `${BASE_FONT_SIZE_PX * level}px`
}

function Screen() {
  const project = useAppStore((s) => s.project)
  const setupFrom = useAppStore((s) => s.setupFrom)
  const isHeadless = useAppStore((s) => s.isHeadless)
  if (isHeadless) return <McpScreen />
  if (setupFrom) return <SetupScreen from={setupFrom} />
  return project ? <OpenedProject project={project} /> : <HomeScreen />
}

export default function App() {
  const { t } = useTranslation()
  const location = useAppStore((s) => s.location)
  const bootError = useAppStore((s) => s.bootError)
  const boot = useAppStore((s) => s.boot)
  const settingsSection = useAppStore((s) => s.settingsSection)
  const openSettings = useAppStore((s) => s.openSettings)
  const refreshLibrary = useAppStore((s) => s.refreshLibrary)
  const zoomLevel = useZoomStore((s) => s.level)

  useEffect(() => {
    useZoomStore.getState().setLevel(loadPrefs().zoomLevel)
    void boot().finally(() => requestAnimationFrame(() => void loadWorkspace()))
  }, [boot])

  // Without a network nobody has to hear of it.
  useEffect(() => void useUpdateStore.getState().look(), [])
  useEffect(watchMemory, [])

  useEffect(() => {
    applyDocumentZoom(zoomLevel)
  }, [zoomLevel])

  // Another program on this computer can change the library, and nothing tells the app when it does.
  useEffect(() => {
    const refresh = () => void refreshLibrary().catch(() => {})
    window.addEventListener("focus", refresh)
    return () => window.removeEventListener("focus", refresh)
  }, [refreshLibrary])

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const isMac = document.documentElement.classList.contains("platform-macos")
      const isHeld = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey
      if (e.key !== "," || !isHeld || e.altKey || isImeComposing(e)) return
      e.preventDefault()
      // Settings that are open stay at their section, which may be moving the library.
      if (useAppStore.getState().settingsSection === null) openSettings()
    }
    // Before the fields, which may keep their keys to themselves.
    window.addEventListener("keydown", onKeyDown, true)
    return () => window.removeEventListener("keydown", onKeyDown, true)
  }, [openSettings])

  if (bootError !== null) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-4 p-6 text-body">
        <Failure error={bootError} className="max-w-md text-center" />
        <Button variant="outline" onClick={() => void boot()}>
          <RefreshCw />
          {t("common.retry")}
        </Button>
      </div>
    )
  }

  if (!location) {
    return (
      <div className="flex h-full items-center justify-center text-body text-muted-foreground">
        {t("common.loading")}
      </div>
    )
  }

  if (location.state !== "ready") return <PapersFolderPrompt location={location} />

  return (
    <ErrorBoundary>
      <TooltipProvider delay={300}>
        <div className="relative h-full">
          <div className="h-full" inert={settingsSection !== null}>
            <Screen />
          </div>
          {settingsSection && <SettingsView section={settingsSection} />}
        </div>
        <IngestDialog />
        <ExportDialog />
        <ProjectEditDialog />
        <ContextMenu />
        <StorageNotices />
      </TooltipProvider>
    </ErrorBoundary>
  )
}
