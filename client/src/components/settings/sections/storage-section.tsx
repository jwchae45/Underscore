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
import * as api from "@/lib/api"
import { megabytes } from "@/lib/format"
import { BrowserIcon } from "@/lib/icons"
import type { Storage } from "@/lib/types"
import { useStorageStore } from "@/stores/storage-store"
import { ChoiceRow } from "./choice-row"
import { NotionSetup } from "./notion-setup"
import { Rows } from "./rows"

const BYTES_PER_GB = 1e9

/** Where the PDFs are kept. Every change counts at once. */
export function StorageSection() {
  const { t } = useTranslation()
  const state = useStorageStore((s) => s.state)
  const progress = useStorageStore((s) => s.progress)
  const refresh = useStorageStore((s) => s.refresh)
  const [isSettingUp, setSettingUp] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const databaseUrl = state?.connection?.url
  useEffect(() => void refresh().catch(setError), [refresh])
  // Both can be renamed in Notion. Without a network the names of the last time stay.
  useEffect(() => {
    if (databaseUrl) void api.notionLookUpNames().then(refresh, () => {})
  }, [databaseUrl, refresh])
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

  const isInNotion = storage.primary === "notion"
  return (
    <div className="space-y-6">
      <div role="radiogroup" aria-label={t("storage.primary")} className="divide-y rounded-md border text-body">
        <ChoiceRow
          group="storage"
          name={t("storage.places.computer")}
          detail={t("storage.papersAndSize", { count: state.papers_here, size: megabytes(state.bytes_here) })}
          isChosen={!isInNotion && !isSettingUp}
          onChoose={() => {
            setSettingUp(false)
            void change({ primary: "computer" })
          }}
        >
          {isInNotion && !isSettingUp && (
            <>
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
            </>
          )}
        </ChoiceRow>
        <ChoiceRow
          group="storage"
          name={t("storage.places.notion")}
          detail={connection ? t("storage.papers", { count: state.papers_in_notion }) : t("storage.notConnected")}
          ready={connection ? t("storage.connected") : undefined}
          isChosen={isInNotion || isSettingUp}
          onChoose={() => (connection ? void change({ primary: "notion" }) : setSettingUp(true))}
        >
          {isSettingUp ? (
            <NotionSetup
              workspaces={state.workspaces}
              hasDatabase={connection !== null}
              onDone={() => {
                setSettingUp(false)
                void change({ primary: "notion" })
              }}
            />
          ) : (
            connection && (
              <>
                <Rows
                  rows={[
                    [t("notion.workspace"), connection.workspace.name],
                    [t("notion.page"), connection.page === null ? "" : connection.page || t("notion.untitled")],
                  ]}
                />
                {progress && <BackupBar progress={progress} />}
                <div className="flex gap-2">
                  <Button variant="outline" onClick={() => void openUrl(connection.url).catch(setError)}>
                    <BrowserIcon />
                    {t("storage.openDatabase")}
                  </Button>
                  <Button variant="outline" onClick={() => setSettingUp(true)}>
                    {t("storage.otherDatabase")}
                  </Button>
                </div>
              </>
            )
          )}
        </ChoiceRow>
      </div>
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
