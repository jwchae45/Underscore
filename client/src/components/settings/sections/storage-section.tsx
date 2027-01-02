import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { NumberField } from "@/components/ui/number-field"
import * as api from "@/lib/api"
import { megabytes } from "@/lib/format"
import type { Storage } from "@/lib/types"
import { useStorageStore } from "@/stores/storage-store"
import { NotionPart } from "./notion-part"
import { PapersFolderSection } from "./papers-folder-section"
import { Part } from "./part"
import { Rows } from "./rows"
import { SwitchRow } from "./switch-row"

const BYTES_PER_GB = 1e9

/** The folder of the papers, what of them is in Notion too, and how much stays here then. Every change counts at once. */
export function StorageSection({ onMoving }: { onMoving: (isMoving: boolean) => void }) {
  const { t } = useTranslation()
  const state = useStorageStore((s) => s.state)
  const refresh = useStorageStore((s) => s.refresh)
  const [error, setError] = useState<unknown>(null)
  useEffect(() => void refresh().catch(setError), [refresh])
  if (!state) return error === null ? null : <Failure error={error} />
  const { storage } = state
  /** Only papers that are in Notion too can leave this computer. */
  const isBackedUp = storage.primary === "notion"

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

  return (
    <>
      <Part title={t("storage.computer")}>
        <PapersFolderSection onMoving={onMoving} />
        <Rows rows={[[t("storage.papersHere"), t("storage.papersAndSize", { count: state.papers_here, size: megabytes(state.bytes_here) })]]} />
        <SwitchRow
          label={t("storage.limit")}
          isOn={isBackedUp && storage.is_limited}
          isDisabled={!isBackedUp}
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
          <SwitchRow label={t("storage.onlyKept")} isOn={storage.removes_only_kept} onChange={(removes_only_kept) => void change({ removes_only_kept })} />
        </SwitchRow>
        {error !== null && <Failure error={error} />}
      </Part>
      <NotionPart />
    </>
  )
}
