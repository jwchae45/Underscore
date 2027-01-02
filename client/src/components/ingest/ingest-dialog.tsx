import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { FileText, Loader2 } from "lucide-react"
import { PaperTitle } from "@/components/paper-title"
import { Failure } from "@/components/failure"
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Button } from "@/components/ui/button"
import { hold, isPending, useAddingStore, type Known, type Step, type Wanted } from "@/stores/adding-store"
import { useAppStore } from "@/stores/app-store"
import { usePdfDrop } from "@/hooks/use-pdf-drop"
import * as api from "@/lib/api"
import { isWorkId } from "@/lib/format"
import { pickPdf, pickPdfs } from "@/lib/pdf-files"
import type { ErrorDto, OpenAlexStatus } from "@/lib/types"
import { AddingList } from "./adding-list"
import { WorkSearch } from "./work-search"

type Progress =
  | { kind: "idle" }
  | { kind: "working"; step: Step }
  /** `work` is the paper that was asked for, when it was found before the failure. */
  | { kind: "failed"; error: unknown; work: Known | null }

export function IngestDialog() {
  const { t } = useTranslation()
  const isOpen = useAppStore((s) => s.ingestOpen)
  const setOpen = useAppStore((s) => s.setIngestOpen)
  const openProject = useAppStore((s) => s.openProject)
  const identify = useAppStore((s) => s.identify)
  const add = useAddingStore((s) => s.add)
  const clear = useAddingStore((s) => s.clear)
  const isAdding = useAddingStore((s) => s.adding.some(isPending))
  const isAtHome = useAppStore((s) => s.location?.state === "ready" && !s.project && !s.setupFrom && !s.isHeadless && s.settingsSection === null)
  const [progress, setProgress] = useState<Progress>({ kind: "idle" })
  const [openalex, setOpenalex] = useState<OpenAlexStatus | null>(null)

  useEffect(() => {
    // What went wrong is forgotten when it is closed, by whatever way.
    if (!isOpen) return setProgress({ kind: "idle" })
    api.openalexStatus().then(setOpenalex).catch(() => setOpenalex(null))
  }, [isOpen])

  const working = progress.kind === "working"
  const found = progress.kind === "failed" ? progress.work : null
  const blocked = openalex && blockedBy(openalex)

  function blockedBy(status: OpenAlexStatus): ErrorDto | null {
    if (status.fault) return { code: "credential", message: t("ingest.keychainFault", { fault: status.fault }) }
    if (!status.configured) return { code: "credential", message: t("ingest.needsKey") }
    if (status.exhausted_for_seconds === null) return null
    const minutes = Math.ceil(status.exhausted_for_seconds / 60)
    return { code: "exhausted", message: t("ingest.exhausted", { minutes }) }
  }

  async function start(paperKey: string) {
    setProgress({ kind: "working", step: "start" })
    const project = await api.projectStart(paperKey)
    const opening = openProject(project.id)
    if (!isWorkId(paperKey)) void identify(paperKey, opening)
    await opening
    close()
  }

  /** One is opened as soon as it is there. Several are added one after the other. */
  async function addAll(wanted: Wanted[]) {
    if (wanted.length > 1 || isAdding) {
      add(wanted)
      return setProgress({ kind: "idle" })
    }
    const [one] = wanted
    if (!one) return
    let work = one.kind === "address" ? null : one.work
    try {
      const paperKey = await hold(
        one,
        (step) => setProgress({ kind: "working", step }),
        (found) => (work = found.work ?? null),
      )
      await start(paperKey)
    } catch (error) {
      setProgress({ kind: "failed", error, work })
    }
  }

  const addFiles = (paths: string[]) => addAll(paths.map((path) => ({ kind: "file", path, work: null })))

  // Over a paper it would not be clear what becomes of it.
  const isDropWanted = (isOpen || isAtHome) && !working
  const isOver = usePdfDrop(isDropWanted, (paths) => {
    setOpen(true)
    void addFiles(paths)
  })

  async function addPdfs() {
    try {
      await addFiles(await pickPdfs())
    } catch (error) {
      setProgress({ kind: "failed", error, work: null })
    }
  }

  async function addPdfOf(work: Known) {
    const path = await pickPdf()
    if (path) await addAll([{ kind: "file", path, work }])
  }

  async function openAdded(projectId: string) {
    await openProject(projectId)
    close()
  }

  function close() {
    clear()
    setOpen(false)
  }

  const failure = progress.kind === "failed" && (
    <div className="flex flex-col items-start gap-2 rounded-lg border bg-muted/40 p-4">
      {found && <p className="font-medium"><PaperTitle text={found.title ?? found.openalex_id} /></p>}
      <Failure error={progress.error} />
      {found && (
        <Button variant="outline" onClick={() => void addPdfOf(found)}>
          <FileText />
          {t("fetch.openOwn")}
        </Button>
      )}
    </div>
  )

  return (
    <>
      <Dialog open={isOpen} onOpenChange={(next) => !working && (next ? setOpen(true) : close())}>
        {/* Held at its top, so that it does not jump when the way or the results change. */}
        <DialogContent className="thin-scroll top-[8vh] max-h-[84vh] translate-y-0 overflow-y-auto sm:max-w-3xl">
          <DialogHeader>
            <DialogTitle>{t("ingest.title")}</DialogTitle>
          </DialogHeader>
          {blocked && <Failure provider="openalex" error={{ ...blocked, message: `${blocked.message} ${t("ingest.arxivAnyway")}` }} className="text-label text-muted-foreground" />}
          <WorkSearch
            disabled={working}
            canSearch={openalex !== null && blocked === null}
            onAdd={(wanted) => void addAll(wanted)}
            onEdit={() => setProgress({ kind: "idle" })}
          />
          <div className="flex items-center gap-3">
            <Button variant="outline" onClick={() => void addPdfs()} disabled={working}>
              <FileText />
              {t("ingest.choosePdfs")}
            </Button>
            <span className="text-label text-muted-foreground">{t("ingest.orDrop")}</span>
          </div>
          {failure}
          <AddingList onOpen={(projectId) => void openAdded(projectId).catch((error) => setProgress({ kind: "failed", error, work: null }))} />
          {progress.kind === "working" && (
            <p className="flex items-center gap-2 text-muted-foreground">
              <Loader2 className="size-icon animate-spin" />
              {t(`ingest.step.${progress.step}`)}
            </p>
          )}
        </DialogContent>
      </Dialog>
      {isOver && (
        <div className="pointer-events-none fixed inset-4 z-60 flex items-center justify-center rounded-2xl border-2 border-dashed border-foreground/40 bg-background/90 text-title">
          {t("ingest.drop")}
        </div>
      )}
    </>
  )
}
