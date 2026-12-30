import { useEffect, useId, useState, type ReactNode } from "react"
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
import { NotionSetup } from "./notion-setup"
import { PapersFolderSection } from "./papers-folder-section"
import { Part } from "./part"
import { Rows } from "./rows"

const BYTES_PER_GB = 1e9

interface OptionProps {
  label: string
  isOn: boolean
  onChange: (isOn: boolean) => void
  /** At the end of the line, while it is on. */
  value?: ReactNode
  /** What there is to set while it is on. */
  children?: ReactNode
}

function Option({ label, isOn, onChange, value, children }: OptionProps) {
  const id = useId()
  return (
    <div className="space-y-4">
      <div className="flex min-h-target items-center gap-3">
        <Checkbox id={id} label={label} checked={isOn} onChange={(e) => onChange(e.target.checked)} />
        <Label htmlFor={id} className="flex-1">
          {label}
        </Label>
        {isOn && value}
      </div>
      {isOn && children && <div className="space-y-4 pl-7.5">{children}</div>}
    </div>
  )
}

/** The folder of the papers, what of them is in Notion too, and how much stays here then. Every change counts at once. */
export function StorageSection({ onMoving }: { onMoving: (isMoving: boolean) => void }) {
  const { t } = useTranslation()
  const state = useStorageStore((s) => s.state)
  const progress = useStorageStore((s) => s.progress)
  const refresh = useStorageStore((s) => s.refresh)
  /** What the steps of connecting are for: to keep all papers there, or to take another page. */
  const [connecting, setConnecting] = useState<"all" | "page" | null>(null)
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

  function keepAll(isOn: boolean) {
    if (isOn && !connection) return setConnecting("all")
    setConnecting(null)
    void change({ primary: isOn ? "notion" : "computer" })
  }

  const setup = (
    <NotionSetup
      workspaces={state.workspaces}
      hasDatabase={connection !== null}
      onDone={() => {
        setConnecting(null)
        void change(connecting === "all" ? { primary: "notion" } : {})
      }}
    />
  )

  return (
    <>
      <Part title={t("storage.computer")}>
        <PapersFolderSection onMoving={onMoving} />
        <Rows rows={[[t("storage.papersHere"), t("storage.papersAndSize", { count: state.papers_here, size: megabytes(state.bytes_here) })]]} />
      </Part>
      <Part title={t("storage.notion")}>
        <Option label={t("storage.keepAll")} isOn={storage.primary === "notion" || connecting === "all"} onChange={keepAll}>
          {connecting === "all" ? (
            setup
          ) : (
            <Option
              label={t("storage.limit")}
              isOn={storage.is_limited}
              onChange={(is_limited) => void change({ is_limited })}
              value={
                <NumberField
                  id="storage-capacity"
                  label={t("storage.limit")}
                  unit="GB"
                  step={0.1}
                  value={storage.capacity / BYTES_PER_GB}
                  onStore={(value) => void change({ capacity: Math.round(value * BYTES_PER_GB) })}
                  isNamed={false}
                />
              }
            >
              <NumberField id="storage-often" label={t("storage.often")} unit={t("storage.paperUnit")} step={1} value={storage.often} onStore={(often) => void change({ often: Math.round(often) })} />
              <Option label={t("storage.onlyKept")} isOn={storage.removes_only_kept} onChange={(removes_only_kept) => void change({ removes_only_kept })} />
            </Option>
          )}
        </Option>
        {connection && (
          <>
            <Rows
              rows={[
                [t("notion.workspace"), connection.workspace.name],
                [t("notion.page"), connection.page === null ? "" : connection.page || t("notion.untitled")],
                [t("storage.papersThere"), t("storage.papers", { count: state.papers_in_notion })],
              ]}
            />
            {progress && <BackupBar progress={progress} />}
            {connecting === "page" ? (
              setup
            ) : (
              <div className="flex gap-2">
                <Button variant="outline" onClick={() => void openUrl(connection.url).catch(setError)}>
                  <BrowserIcon />
                  {t("storage.openDatabase")}
                </Button>
                <Button variant="outline" onClick={() => setConnecting("page")}>
                  {t("storage.otherDatabase")}
                </Button>
              </div>
            )}
          </>
        )}
        {refused.length > 0 && (
          <div className="space-y-2">
            <Label>{t("storage.tooLarge")}</Label>
            <PaperSizes papers={refused} />
          </div>
        )}
        {error !== null && <Failure error={error} />}
      </Part>
    </>
  )
}
