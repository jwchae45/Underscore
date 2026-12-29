import { useEffect, useId, useState } from "react"
import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { CheckCircle2, Loader2 } from "lucide-react"
import { BrowserIcon } from "@/lib/icons"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { errorMessage } from "@/lib/api"
import type { KeyStatus } from "@/lib/types"

type Check = { kind: "idle" } | { kind: "asking" } | { kind: "refused"; reason: string }

interface Props {
  name: string
  /** What the app does with it. */
  about: string
  isOpenAtFirst?: boolean
  /** Where the service hands out keys. */
  keyPage: string
  readStatus: () => Promise<KeyStatus>
  /** Fails when the service does not accept the key. */
  check: (key: string) => Promise<void>
  store: (key: string) => Promise<void>
  clear: () => Promise<void>
}

export function ServiceCard({ name, about, isOpenAtFirst = false, keyPage, readStatus, check, store, clear }: Props) {
  const { t } = useTranslation()
  const id = useId()
  const [isOn, setOn] = useState(isOpenAtFirst)
  const [isStored, setStored] = useState(false)
  const [key, setKey] = useState("")
  const [state, setState] = useState<Check>({ kind: "idle" })
  const isAsking = state.kind === "asking"

  useEffect(() => {
    let alive = true
    setKey("")
    setState({ kind: "idle" })
    void readStatus().then(({ configured }) => {
      if (!alive) return
      setStored(configured)
      if (configured) setOn(true)
    })
    return () => {
      alive = false
    }
  }, [readStatus])

  async function turn(on: boolean) {
    setOn(on)
    if (on) return
    setKey("")
    setState({ kind: "idle" })
    if (isStored) await clear()
    setStored(false)
  }

  async function submit() {
    setState({ kind: "asking" })
    try {
      await check(key)
      await store(key)
      setStored(true)
      setKey("")
      setState({ kind: "idle" })
    } catch (err) {
      setState({ kind: "refused", reason: errorMessage(err) })
    }
  }

  return (
    <section className="space-y-3 rounded-lg border p-4 text-body">
      <div className="flex items-center gap-3">
        <Checkbox
          id={`${id}-on`}
          label={name}
          checked={isOn}
          disabled={isAsking}
          onChange={(e) => void turn(e.target.checked)}
        />
        <Label htmlFor={`${id}-on`} className="block flex-1">
          <span className="block font-medium">{name}</span>
          <span className="block text-label font-normal text-muted-foreground">{about}</span>
        </Label>
      </div>
      {isOn && (
        <form
          className="space-y-3 pl-7"
          onSubmit={(e) => {
            e.preventDefault()
            void submit()
          }}
        >
          <div className="space-y-1.5">
            <div className="flex items-center justify-between text-label">
              <label htmlFor={id}>{t("keys.label")}</label>
              {keyPage && (
                <button
                  type="button"
                  onClick={() => void openUrl(keyPage)}
                  className="inline-flex items-center gap-1 text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
                >
                  {t("setup.getKey")}
                  <BrowserIcon className="size-icon" />
                </button>
              )}
            </div>
            <div className="flex gap-2">
              <Input
                id={id}
                type="password"
                autoComplete="off"
                value={key}
                onChange={(e) => {
                  setKey(e.target.value)
                  setState({ kind: "idle" })
                }}
                placeholder={t("keys.placeholder")}
                disabled={isAsking}
              />
              <Button type="submit" variant="outline" disabled={isAsking || !key.trim()}>
                {isAsking && <Loader2 className="animate-spin" />}
                {t("setup.check")}
              </Button>
            </div>
          </div>
          {state.kind === "refused" && <p className="break-words text-label text-destructive">{state.reason}</p>}
          {isStored && state.kind === "idle" && !key && (
            <p className="flex items-center gap-1 text-label text-emerald-600 dark:text-emerald-400">
              <CheckCircle2 className="size-icon" />
              {t("keys.stored")}
            </p>
          )}
        </form>
      )}
    </section>
  )
}
