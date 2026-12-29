import { useEffect, useState, type ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { X } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import { megabytes } from "@/lib/format"
import { useStorageStore } from "@/stores/storage-store"
import { useAppStore } from "@/stores/app-store"
import { BackupBar } from "./backup-bar"
import { PaperSizes } from "./paper-sizes"

function Frame({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const { t } = useTranslation()
  return (
    <section role="status" aria-label={title} className="w-96 max-w-[calc(100vw-2rem)] space-y-3 rounded-xl border bg-popover p-4 text-body text-popover-foreground shadow-lg">
      <div className="flex items-start gap-2">
        <h2 className="min-w-0 flex-1 pt-1 font-medium">{title}</h2>
        <IconButton size="row" label={t("common.close")} onClick={onClose}>
          <X />
        </IconButton>
      </div>
      {children}
    </section>
  )
}

/** How far the backup is, and what the user has to know or decide about where papers are kept. */
export function StorageNotices() {
  const { t } = useTranslation()
  const progress = useStorageStore((s) => s.progress)
  const isProgressHidden = useStorageStore((s) => s.isProgressHidden)
  const hideProgress = useStorageStore((s) => s.hideProgress)
  // The settings show it themselves.
  const isShownInSettings = useAppStore((s) => s.settingsSection === "storage")
  const notice = useStorageStore((s) => s.notice)
  const closeNotice = useStorageStore((s) => s.closeNotice)
  const makeRoom = useStorageStore((s) => s.makeRoom)
  const refresh = useStorageStore((s) => s.refresh)
  useEffect(() => void refresh().catch(() => {}), [refresh])
  const [error, setError] = useState<unknown>(null)
  const remove = (paperKey: string, losesIt: boolean) => {
    setError(null)
    void makeRoom(paperKey, losesIt).catch(setError)
  }

  return (
    <div className="pointer-events-none fixed right-4 top-14 z-[60] flex flex-col gap-3 *:pointer-events-auto">
      {progress && !isProgressHidden && !isShownInSettings && (
        <Frame title={t("storage.backingUp")} onClose={hideProgress}>
          <BackupBar progress={progress} />
        </Frame>
      )}
      {notice?.kind === "failed" && (
        <Frame title={t("storage.failed")} onClose={closeNotice}>
          <Failure error={notice.error} keySection="storage" />
        </Frame>
      )}
      {notice?.kind === "backed_up" && (
        <Frame title={t("storage.refused", { count: notice.refused.length })} onClose={closeNotice}>
          <PaperSizes papers={notice.refused} />
        </Frame>
      )}
      {notice?.kind === "full" && (
        <Frame title={t("storage.full")} onClose={closeNotice}>
          <p>{t("storage.onlyHere", { title: notice.only_here.title })}</p>
          {error !== null && <Failure error={error} className="text-label" />}
          <div className="flex flex-col gap-2">
            <Button variant="destructive" className="h-auto min-h-target justify-start whitespace-normal py-2 text-left" onClick={() => remove(notice.only_here.paper_key, true)}>
              {t("storage.removeThis", { size: megabytes(notice.only_here.bytes) })}
            </Button>
            {notice.kept && (
              <Button variant="outline" className="h-auto min-h-target justify-start whitespace-normal py-2 text-left" onClick={() => remove(notice.kept!.paper_key, false)}>
                {t("storage.removeKept", { title: notice.kept.title, size: megabytes(notice.kept.bytes) })}
              </Button>
            )}
          </div>
        </Frame>
      )}
    </div>
  )
}
