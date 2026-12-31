import { useState } from "react"
import { useTranslation } from "react-i18next"
import { open } from "@tauri-apps/plugin-dialog"
import { AlertTriangle, FolderOpen } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import type { FolderInspection } from "@/lib/types"

interface Props {
  pickLabel: string
  useLabel: string
  /** One to take without looking for another. */
  suggested?: string | null
  /** Takes the chosen folder. What it throws is shown under it. */
  onUse: (path: string) => Promise<void>
}

export function FolderPicker({ pickLabel, useLabel, suggested, onUse }: Props) {
  const { t } = useTranslation()
  const [inspection, setInspection] = useState<FolderInspection | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [busy, setBusy] = useState(false)

  async function pick() {
    const path = await open({ directory: true, multiple: false, title: t("folder.pickTitle") })
    if (!path) return
    setError(null)
    setInspection(await api.inspectFolder(path))
  }

  async function use(path: string) {
    setBusy(true)
    setError(null)
    try {
      await onUse(path)
      setInspection(null)
    } catch (err) {
      setError(err)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="space-y-3 text-body">
      {suggested && !inspection && (
        <div className="flex items-center gap-3 rounded-md border bg-muted/40 p-3">
          <p className="min-w-0 flex-1 break-all">{suggested}</p>
          <Button onClick={() => void use(suggested)} disabled={busy}>
            {useLabel}
          </Button>
        </div>
      )}
      <Button variant="outline" onClick={() => void pick()} disabled={busy}>
        <FolderOpen />
        {pickLabel}
      </Button>
      {inspection && (
        <div className="space-y-2 rounded-md border bg-muted/40 p-3">
          <p className="break-all">{inspection.papers_dir}</p>
          {inspection.problem && (
            <p className="flex items-start gap-2 text-destructive">
              <AlertTriangle className="mt-0.5 size-icon shrink-0" />
              {inspection.problem}
            </p>
          )}
          {inspection.warnings.map((w) => (
            <p key={w} className="flex items-start gap-2 text-amber-600 dark:text-amber-400">
              <AlertTriangle className="mt-0.5 size-icon shrink-0" />
              {w}
            </p>
          ))}
          <Button onClick={() => void use(inspection.papers_dir)} disabled={busy || !inspection.usable}>
            {useLabel}
          </Button>
        </div>
      )}
      {error !== null && <Failure error={error} />}
    </div>
  )
}
