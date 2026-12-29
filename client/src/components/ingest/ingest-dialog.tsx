import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { FileText, Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Button } from "@/components/ui/button"
import { Segmented } from "@/components/ui/segmented"
import { TextArea } from "@/components/ui/text-area"
import { hold, isPending, useAddingStore, type Known, type Step, type Wanted } from "@/stores/adding-store"
import { useAppStore } from "@/stores/app-store"
import * as api from "@/lib/api"
import { isWorkId } from "@/lib/format"
import { isImeComposing } from "@/lib/keyboard"
import { pickPdf, pickPdfs } from "@/lib/pdf-files"
import type { ErrorDto, OpenAlexStatus } from "@/lib/types"
import { AddingList } from "./adding-list"
import { WorkSearch } from "./work-search"

const WAYS = ["search", "address", "pdf"] as const
type Way = (typeof WAYS)[number]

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
  const [way, setWay] = useState<Way>("search")
  const [address, setAddress] = useState("")
  const [progress, setProgress] = useState<Progress>({ kind: "idle" })
  const [openalex, setOpenalex] = useState<OpenAlexStatus | null>(null)

  useEffect(() => {
    if (!isOpen) return
    setAddress("")
    setProgress({ kind: "idle" })
    api.openalexStatus().then(setOpenalex).catch(() => setOpenalex(null))
  }, [isOpen])

  const working = progress.kind === "working"
  const found = progress.kind === "failed" ? progress.work : null
  const blocked = openalex && blockedBy(openalex)
  const addresses = [...new Set(address.split("\n").map((line) => line.trim()).filter(Boolean))]
  const canAdd = addresses.length > 0 && openalex !== null && !blocked && !working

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
      setAddress("")
      return setProgress({ kind: "idle" })
    }
    const [one] = wanted
    if (!one) return
    let work = one.kind === "address" ? null : one.work
    try {
      const paperKey = await hold(
        one,
        (step) => setProgress({ kind: "working", step }),
        (found) => (work = found),
      )
      await start(paperKey)
    } catch (error) {
      setProgress({ kind: "failed", error, work })
    }
  }

  async function addPdfs() {
    try {
      const paths = await pickPdfs()
      await addAll(paths.map((path) => ({ kind: "file", path, work: null })))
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
      {found && <p className="font-medium">{found.title ?? found.openalex_id}</p>}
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
    <Dialog open={isOpen} onOpenChange={(next) => !working && (next ? setOpen(true) : close())}>
      {/* Held at its top, so that it does not jump when the way or the results change. */}
      <DialogContent className="thin-scroll top-[8vh] max-h-[84vh] translate-y-0 overflow-y-auto sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>{t("ingest.title")}</DialogTitle>
        </DialogHeader>
        <Segmented
          label={t("ingest.title")}
          options={WAYS.map((value) => ({ value, label: t(`ingest.ways.${value}`) }))}
          value={way}
          disabled={working}
          onChange={(value) => {
            setWay(value)
            setProgress({ kind: "idle" })
          }}
        />
        {blocked && way !== "pdf" && <Failure error={blocked} className="text-label text-muted-foreground" />}
        {way === "search" && <WorkSearch disabled={working || !openalex || blocked !== null} onAdd={(works) => void addAll(works.map((work) => ({ kind: "work", work })))} />}
        {way === "address" && (
          <form
            className="flex items-start gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              if (canAdd) void addAll(addresses.map((one) => ({ kind: "address", address: one })))
            }}
          >
            <TextArea
              autoFocus
              value={address}
              aria-label={t("ingest.address")}
              onChange={(e) => {
                setAddress(e.target.value)
                setProgress({ kind: "idle" })
              }}
              onKeyDown={(e) => {
                if (e.key !== "Enter" || e.shiftKey || isImeComposing(e)) return
                e.preventDefault()
                e.currentTarget.form?.requestSubmit()
              }}
              placeholder={`https://arxiv.org/abs/2310.03708\n${t("ingest.onePerLine")}`}
              disabled={working}
            />
            <Button type="submit" disabled={!canAdd}>
              {addresses.length > 1 ? t("ingest.addSeveral", { count: addresses.length }) : t("ingest.add")}
            </Button>
          </form>
        )}
        {way === "pdf" && (
          <div className="flex flex-col items-start gap-3">
            {openalex?.configured === false ? (
              <Failure error={{ code: "credential", message: t("ingest.pdfNeedsKey") }} className="text-muted-foreground" />
            ) : (
              <p className="text-muted-foreground">{t("ingest.pdfHint")}</p>
            )}
            <Button variant="outline" onClick={() => void addPdfs()} disabled={working}>
              <FileText />
              {t("ingest.choosePdfs")}
            </Button>
          </div>
        )}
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
  )
}
