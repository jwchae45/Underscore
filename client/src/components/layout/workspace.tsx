import type { ReactNode } from "react"
import { ErrorBoundary } from "@/components/error-boundary"
import { CaptureWindows } from "@/components/reader/capture-windows"
import { QuickToolbar } from "@/components/reader/quick-toolbar"
import { Reader } from "@/components/reader/reader"
import { CapturesWidget } from "@/components/sidebar/captures-widget"
import { ContentsWidget } from "@/components/sidebar/contents-widget"
import { FloatsWidget } from "@/components/sidebar/floats-widget"
import { FormulasWidget } from "@/components/sidebar/formulas-widget"
import { HighlightsWidget } from "@/components/sidebar/highlights-widget"
import { ModelsWidget } from "@/components/sidebar/models-widget"
import { NotesWidget } from "@/components/sidebar/notes-widget"
import { ReferencesWidget } from "@/components/sidebar/references-widget"
import { TextBoxesWidget } from "@/components/sidebar/text-boxes-widget"
import { TranslationWidget } from "@/components/sidebar/translation-widget"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import { isToolHidden, type WidgetId } from "@/lib/sidebar"
import type { Project } from "@/lib/types"
import { useAppStore, useSettings } from "@/stores/app-store"
import { PaneProvider, usePaneStore, type Pane } from "@/stores/reader-store"
import { SidePanel } from "./side-panel"
import { ToolRail } from "./tool-rail"
import { TopBar } from "./top-bar"

const PANES: Pane[] = ["left", "right"]

const WIDGETS: Record<WidgetId, () => ReactNode> = {
  references: ReferencesWidget,
  highlights: HighlightsWidget,
  captures: CapturesWidget,
  notes: NotesWidget,
  textboxes: TextBoxesWidget,
  floats: FloatsWidget,
  formulas: FormulasWidget,
  translation: TranslationWidget,
  models: ModelsWidget,
}

export function Workspace({ project }: { project: Project }) {
  const settings = useSettings()
  const contentsOpen = useAppStore((s) => s.contentsOpen)
  const rightPanel = useAppStore((s) => s.rightPanel)
  const focusedPane = usePaneStore((s) => s.focused)
  const Widget = rightPanel && !isToolHidden(settings, rightPanel) ? WIDGETS[rightPanel] : undefined

  return (
    <div className="flex h-full flex-col bg-background text-foreground">
      <TopBar project={project} />
      <QuickToolbar palette={settings.palette} />
      <div data-workspace className="relative flex min-h-0 flex-1 overflow-hidden">
        <SidePanel
          side="left"
          open={contentsOpen}
          initialWidth={loadPrefs().contentsWidth}
          minWidth={220}
          maxWidth={480}
          onResized={(contentsWidth) => savePrefs({ contentsWidth })}
        >
          <ContentsWidget />
        </SidePanel>
        <main className="min-w-0 flex-1 overflow-hidden">
          <ErrorBoundary>
            <Reader project={project} />
          </ErrorBoundary>
        </main>
        <SidePanel
          side="right"
          open={Widget !== undefined}
          initialWidth={loadPrefs().rightWidth}
          minWidth={300}
          maxWidth="50%"
          onResized={(rightWidth) => savePrefs({ rightWidth })}
        >
          {/* What is being renamed or unfolded belongs to one paper. */}
          {Widget && <Widget key={rightPanel === "references" ? rightPanel : focusedPane} />}
        </SidePanel>
        <ToolRail />
        {PANES.map((pane) => (
          <PaneProvider key={pane} value={pane}>
            <CaptureWindows />
          </PaneProvider>
        ))}
      </div>
    </div>
  )
}
