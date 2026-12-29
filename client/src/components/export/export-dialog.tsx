import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { save } from "@tauri-apps/plugin-dialog"
import { Loader2 } from "lucide-react"
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Button } from "@/components/ui/button"
import { Segmented } from "@/components/ui/segmented"
import { useAppStore } from "@/stores/app-store"
import { useReaderStore } from "@/stores/reader-store"
import * as api from "@/lib/api"
import { asFileName, tabName } from "@/lib/tab-name"
import type { ExportMode } from "@/lib/types"

const MODES: ExportMode[] = ["flatten", "ocg"]

type Progress = { kind: "idle" } | { kind: "working" } | { kind: "failed"; message: string }

export function ExportDialog() {
  const { t } = useTranslation()
  const isOpen = useAppStore((s) => s.exportOpen)
  const setOpen = useAppStore((s) => s.setExportOpen)
  const paper = useReaderStore((s) => s.paper)
  const tabId = useReaderStore((s) => s.tabId)
  const project = useAppStore((s) => s.project)
  const tab = useAppStore((s) => s.tabs.find((tab) => tab.id === tabId))
  const [mode, setMode] = useState<ExportMode>("flatten")
  const [progress, setProgress] = useState<Progress>({ kind: "idle" })
  const working = progress.kind === "working"

  useEffect(() => {
    if (isOpen) setProgress({ kind: "idle" })
  }, [isOpen])

  async function run(paperKey: string) {
    try {
      const destination = await save({
        defaultPath: `${(project && tab && asFileName(tabName(project, tab))) || paperKey}-annotated.pdf`,
        filters: [{ name: "PDF", extensions: ["pdf"] }],
      })
      if (!destination) return
      setProgress({ kind: "working" })
      await api.exportPdf(paperKey, destination, mode)
      setOpen(false)
    } catch (err) {
      setProgress({ kind: "failed", message: api.errorMessage(err) })
    }
  }

  return (
    <Dialog open={isOpen} onOpenChange={(next) => !working && setOpen(next)}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t("export.title")}</DialogTitle>
        </DialogHeader>
        <Segmented
          label={t("export.title")}
          options={MODES.map((value) => ({ value, label: t(`export.${value}`) }))}
          value={mode}
          onChange={setMode}
          disabled={working}
        />
        <p className="text-label text-muted-foreground">{t(`export.about.${mode}`)}</p>
        {progress.kind === "failed" && <p className="text-destructive">{progress.message}</p>}
        <DialogFooter>
          <Button variant="outline" onClick={() => setOpen(false)} disabled={working}>
            {t("common.cancel")}
          </Button>
          <Button onClick={() => paper && void run(paper.paper_key)} disabled={!paper || working}>
            {working && <Loader2 className="animate-spin" />}
            {t("export.run")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
