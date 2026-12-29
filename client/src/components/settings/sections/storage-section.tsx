import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { Failure } from "@/components/failure"
import { BackupBar } from "@/components/storage/backup-bar"
import { PaperSizes } from "@/components/storage/paper-sizes"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Label } from "@/components/ui/label"
import { NumberField } from "@/components/ui/number-field"
import { Segmented } from "@/components/ui/segmented"
import * as api from "@/lib/api"
import { megabytes } from "@/lib/format"
import { BrowserIcon } from "@/lib/icons"
import type { Storage } from "@/lib/types"
import { useStorageStore } from "@/stores/storage-store"
import { NotionSetup } from "./notion-setup"
import { Rows } from "./rows"

const BYTES_PER_GB = 1e9
const PLACES = ["computer", "notion"] as const

/** Where the PDFs are kept. Every change counts at once. */
export function StorageSection() {
  const { t } = useTranslation()
  const state = useStorageStore((s) => s.state)
  const progress = useStorageStore((s) => s.progress)
  const refresh = useStorageStore((s) => s.refresh)
  const [isSettingUp, setSettingUp] = useState(false)
  const [error, setError] = useState<unknown>(null)
  useEffect(() => void refresh().catch(setError), [refresh])
  if (!state) return error === null ? null : <Failure error={error} />
  const { storage, connection, refused } = state

  async function change(patch: Partial<Storage>) {
    setError(null)
    try {
      await api.storageSet({ ...storage, ...patch })
      await refresh()
      void api.storageBackUp()
    } catch (err) {
      setError(err)
    }
  }

  const choosePlace = (primary: Storage["primary"]) => (primary === "notion" && !connection ? setSettingUp(true) : void change({ primary }))

  return (
    <div className="space-y-6">
      <div className="space-y-2">
        <Label>{t("storage.primary")}</Label>
        <Segmented
          label={t("storage.primary")}
          options={PLACES.map((value) => ({ value, label: t(`storage.places.${value}`) }))}
          value={isSettingUp ? "notion" : storage.primary}
          onChange={(primary) => {
            setSettingUp(false)
            choosePlace(primary)
          }}
        />
      </div>
      {isSettingUp && (
        <NotionSetup
          workspaces={state.workspaces}
          hasDatabase={connection !== null}
          onDone={() => {
            setSettingUp(false)
            void change({ primary: "notion" })
          }}
        />
      )}
      {connection && !isSettingUp && (
        <div className="flex items-center gap-2">
          <span className="min-w-0 flex-1 truncate">{connection.workspace.name}</span>
          <Button variant="outline" onClick={() => void openUrl(connection.url).catch(setError)}>
            <BrowserIcon />
            {t("storage.openDatabase")}
          </Button>
          <Button variant="outline" onClick={() => setSettingUp(true)}>
            {t("storage.otherDatabase")}
          </Button>
        </div>
      )}
      {progress && <BackupBar progress={progress} />}
      <Rows
        rows={[
          [t("storage.here"), t("storage.papersAndSize", { count: state.papers_here, size: megabytes(state.bytes_here) })],
          ...(connection ? [[t("storage.inNotion"), t("storage.papers", { count: state.papers_in_notion })] as const] : []),
        ]}
      />
      {storage.primary === "notion" && !isSettingUp && (
        <div className="space-y-4">
          <NumberField
            id="storage-capacity"
            label={t("storage.capacity")}
            unit="GB"
            step={0.1}
            value={storage.capacity / BYTES_PER_GB}
            onStore={(value) => void change({ capacity: Math.round(value * BYTES_PER_GB) })}
          />
          <NumberField id="storage-often" label={t("storage.often")} unit={t("storage.paperUnit")} step={1} value={storage.often} onStore={(often) => void change({ often: Math.round(often) })} />
          <div className="flex items-center gap-3">
            <Checkbox
              id="storage-only-kept"
              label={t("storage.onlyKept")}
              checked={storage.removes_only_kept}
              onChange={(e) => void change({ removes_only_kept: e.target.checked })}
            />
            <Label htmlFor="storage-only-kept">{t("storage.onlyKept")}</Label>
          </div>
        </div>
      )}
      {refused.length > 0 && (
        <div className="space-y-2">
          <Label>{t("storage.tooLarge")}</Label>
          <PaperSizes papers={refused} />
        </div>
      )}
      {error !== null && <Failure error={error} />}
    </div>
  )
}
