import { useCallback, useEffect, useRef, useState, type PointerEvent } from "react"
import { useTranslation } from "react-i18next"
import { FileText, Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import { isPaperInverted } from "@/lib/paper-rendering"
import { pickPdf } from "@/lib/pdf-files"
import type { Project, ProjectTab } from "@/lib/types"
import { useAppStore, useSettings } from "@/stores/app-store"
import { PaneProvider, usePaneStore, useReaderStore, type Pane, type Place } from "@/stores/reader-store"
import { DropPlaces } from "./drop-places"
import { FindBar } from "./find-bar"
import { GarbledNotice } from "./garbled-notice"
import { PdfViewer } from "./pdf-viewer"
import { ScanProgress } from "./scan-progress"

/** One paper, or two next to each other. */
export function Reader({ project }: { project: Project }) {
  const tabs = useAppStore((s) => s.tabs)
  const rightTabId = usePaneStore((s) => s.rightTabId)
  const closeRight = usePaneStore((s) => s.closeRight)
  const [share, setShare] = useState(0.5)
  const panes = useRef<HTMLDivElement>(null)
  const left = tabs.find((tab) => tab.is_active)
  const right = tabs.find((tab) => tab.id === rightTabId && !tab.is_active)

  // Its tab was closed, or its paper came to the left.
  useEffect(() => {
    if (rightTabId && !right) closeRight()
  }, [rightTabId, right, closeRight])
  useEffect(() => closeRight, [closeRight])

  function drag(e: PointerEvent<HTMLDivElement>) {
    if (!panes.current || !e.currentTarget.hasPointerCapture(e.pointerId)) return
    const { left, width } = panes.current.getBoundingClientRect()
    setShare(Math.min(0.75, Math.max(0.25, (e.clientX - left) / width)))
  }

  return (
    <div ref={panes} data-panes className="relative flex h-full">
      <PaperPane pane="left" project={project} tab={left} size={right ? `${share * 100}%` : "100%"} />
      {right && (
        <>
          <div
            role="separator"
            aria-orientation="vertical"
            className="w-1.5 shrink-0 cursor-col-resize touch-none bg-border transition-colors hover:bg-primary/40"
            onPointerDown={(e) => {
              e.preventDefault()
              e.currentTarget.setPointerCapture(e.pointerId)
            }}
            onPointerMove={drag}
          />
          <PaperPane pane="right" project={project} tab={right} size={`${(1 - share) * 100}%`} />
        </>
      )}
      <DropPlaces />
    </div>
  )
}

interface PaneProps {
  pane: Pane
  project: Project
  tab: ProjectTab | undefined
  size: string
}

function PaperPane({ pane, size, ...paper }: PaneProps) {
  const focus = usePaneStore((s) => s.focus)
  const isMarked = usePaneStore((s) => s.rightTabId !== null && s.focused === pane)
  return (
    <PaneProvider value={pane}>
      <section
        className="relative min-w-0 shrink grow-0"
        style={{ flexBasis: size }}
        onPointerDownCapture={() => focus(pane)}
        onFocusCapture={() => focus(pane)}
        onWheelCapture={() => focus(pane)}
      >
        <Paper {...paper} />
        <FindBar key={paper.tab?.id} />
        {/* Which of two papers the sides are about. */}
        {isMarked && <div className="pointer-events-none absolute inset-x-0 top-0 z-20 h-0.5 bg-primary" />}
      </section>
    </PaneProvider>
  )
}

function Paper({ project, tab }: { project: Project; tab: ProjectTab | undefined }) {
  const { t } = useTranslation()
  const settings = useSettings()
  const keysStored = useAppStore((s) => s.keysStored)
  const paper = useReaderStore((s) => s.paper)
  /** The tab that paper is of. The one of `tab` is read after it is chosen. */
  const shownTabId = useReaderStore((s) => s.tabId)
  const loadError = useReaderStore((s) => s.loadError)
  const load = useReaderStore((s) => s.load)
  const clear = useReaderStore((s) => s.clear)
  const refreshMarks = useReaderStore((s) => s.refreshMarks)
  const reloadReferences = useReaderStore((s) => s.reloadReferences)
  const leaveAt = useAppStore((s) => s.leaveAt)
  const tabId = tab?.id
  const paperKey = tab?.paper_key
  // The viewer waits for a rest again when this changes, and storing the place renders this component.
  const onRest = useCallback((place: Place) => void (shownTabId && leaveAt(shownTabId, place)), [shownTabId, leaveAt])

  useEffect(() => {
    if (tab) void load(tab)
    // Not again when it is left at another place.
  }, [project.id, tabId, paperKey, keysStored, load])

  useEffect(() => clear, [clear])

  // Another program on this computer can change these, and nothing tells the app when it does.
  useEffect(() => {
    const reload = () => void Promise.all([refreshMarks(), reloadReferences()]).catch(() => {})
    window.addEventListener("focus", reload)
    return () => window.removeEventListener("focus", reload)
  }, [refreshMarks, reloadReferences])

  return (
    <div className="relative h-full">
      {paper ? (
        <>
          <PdfViewer
            key={shownTabId}
            paper={paper}
            place={tab?.place ?? null}
            onRest={onRest}
            palette={settings.palette}
            invert={isPaperInverted(settings)}
          />
          <ScanProgress />
          <GarbledNotice />
        </>
      ) : loadError === null ? (
        <div className="flex h-full items-center justify-center gap-2 text-body text-muted-foreground">
          <Loader2 className="size-icon animate-spin" />
          {t("common.loading")}
        </div>
      ) : (
        <div className="flex h-full flex-col items-center justify-center gap-3 p-6 text-body">
          <Failure error={loadError} />
          {api.errorCode(loadError) === "not_held" && tab && (
            <MissingPdf paperKey={tab.paper_key} onReplaced={() => load(tab)} />
          )}
        </div>
      )}
    </div>
  )
}

function MissingPdf({ paperKey, onReplaced }: { paperKey: string; onReplaced: () => Promise<void> }) {
  const { t } = useTranslation()

  async function choose() {
    const source = await pickPdf()
    if (!source) return
    await api.importPdfAs(source, paperKey)
    await onReplaced()
  }

  return (
    <Button variant="outline" onClick={() => void choose()}>
      <FileText />
      {t("common.choosePdf")}
    </Button>
  )
}
