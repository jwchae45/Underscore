import { useCallback, useEffect, useId, useState } from "react"
import { useTranslation } from "react-i18next"
import { AlertCircle, CheckCircle2, Trash2 } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { errorMessage } from "@/lib/api"
import type { KeyStatus } from "@/lib/types"
import { useAppDialog } from "@/stores/app-dialog-store"

interface Props {
  /** For one of several keys of a service. */
  label?: string
  readStatus: () => Promise<KeyStatus>
  store: (key: string) => Promise<void>
  clear: () => Promise<void>
}

export function KeyField({ label, readStatus, store, clear }: Props) {
  const { t } = useTranslation()
  const appDialog = useAppDialog()
  const id = useId()
  const [status, setStatus] = useState<KeyStatus | null>(null)
  const [typed, setTyped] = useState("")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const refresh = useCallback(async () => setStatus(await readStatus()), [readStatus])
  useEffect(() => {
    void refresh()
  }, [refresh])

  async function forget() {
    const ok = await appDialog.confirm({
      title: t("keys.clear"),
      message: t("keys.clearMessage"),
      confirmLabel: t("keys.clear"),
      variant: "destructive",
    })
    if (ok) await run(clear)
  }

  async function run(change: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await change()
      setTyped("")
      await refresh()
    } catch (err) {
      setError(errorMessage(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form
      className="space-y-2"
      onSubmit={(e) => {
        e.preventDefault()
        if (typed.trim()) void run(() => store(typed))
      }}
    >
      <div className="flex items-center justify-between">
        <Label htmlFor={id}>{label ?? t("keys.label")}</Label>
        {status ? <KeyState status={status} /> : <span className="h-icon" />}
      </div>
      <div className="flex gap-2">
        <Input
          id={id}
          type="password"
          autoComplete="off"
          value={typed}
          onChange={(e) => setTyped(e.target.value)}
          placeholder={t("keys.placeholder")}
          disabled={busy}
        />
        <Button type="submit" disabled={busy || !typed.trim()}>
          {t("keys.save")}
        </Button>
        {status?.configured && (
          <Button
            variant="outline"
            size="icon"
            onClick={() => void forget()}
            disabled={busy}
            aria-label={t("keys.clear")}
            title={t("keys.clear")}
          >
            <Trash2 />
          </Button>
        )}
      </div>
      {status?.fault && <p className="text-label text-destructive">{status.fault}</p>}
      {error && <p className="text-label text-destructive">{error}</p>}
    </form>
  )
}

function KeyState({ status }: { status: KeyStatus }) {
  const { t } = useTranslation()
  if (status.fault) {
    return (
      <span className="flex items-center gap-1 text-label text-destructive">
        <AlertCircle className="size-icon" />
        {t("keys.fault")}
      </span>
    )
  }
  if (!status.configured) return <span className="text-label text-muted-foreground">{t("keys.missing")}</span>
  return (
    <span className="flex items-center gap-1 text-label text-emerald-600 dark:text-emerald-400">
      <CheckCircle2 className="size-icon" />
      {t("keys.stored")}
    </span>
  )
}
