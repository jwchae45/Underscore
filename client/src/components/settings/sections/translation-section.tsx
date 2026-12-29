import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { TextArea } from "@/components/ui/text-area"
import * as api from "@/lib/api"
import type { ServiceKey, TranslationChoice, TranslationService } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useAppStore } from "@/stores/app-store"
import { KeyField } from "./key-field"

const SERVICES: Record<TranslationService, { name: string; keys: ServiceKey[] }> = {
  deepl: { name: "DeepL", keys: ["deepl"] },
  google: { name: "Google Cloud Translation", keys: ["google"] },
  papago: { name: "Papago", keys: ["papago_id", "papago_secret"] },
  claude: { name: "Claude", keys: ["claude"] },
  openai: { name: "OpenAI", keys: ["openai"] },
  gemini: { name: "Gemini", keys: ["gemini"] },
}
const OPTIONS = [null, ...(Object.keys(SERVICES) as TranslationService[])]

/** Who translates: the model on this computer, or a company with the user's key. */
export function TranslationSection() {
  const { t } = useTranslation()
  const choice = useAppStore((s) => s.translationChoice)
  const isModelHere = useAppStore((s) => s.translationModel?.state === "ready")
  const refresh = useAppStore((s) => s.refreshTranslationModel)
  const openSettings = useAppStore((s) => s.openSettings)
  const [error, setError] = useState<unknown>(null)

  useEffect(() => void refresh().catch(setError), [refresh])

  async function change(patch: Partial<TranslationChoice>) {
    if (!choice) return
    setError(null)
    try {
      await api.translationChoose({ ...choice, ...patch })
      await refresh()
    } catch (err) {
      setError(err)
    }
  }

  if (!choice) return error !== null && <Failure error={error} />
  const { service, models, instruction } = choice
  const model = service ? models[service] : undefined
  return (
    <>
      <div role="radiogroup" aria-label={t("translator.who")} className="divide-y rounded-md border text-body">
        {OPTIONS.map((option) => (
          <label key={option} className="flex cursor-pointer items-center gap-3 px-3 py-2.5">
            <input
              type="radio"
              name="translator"
              checked={service === option}
              onChange={() => void change({ service: option })}
              className="size-4.5 shrink-0 accent-foreground"
            />
            <span className="min-w-0 flex-1">
              <span className="block font-medium">{option ? SERVICES[option].name : t("translator.here")}</span>
              <span className="block text-label text-muted-foreground">{t(`translator.about.${option ?? "here"}`)}</span>
            </span>
          </label>
        ))}
      </div>
      {error !== null && <Failure error={error} />}
      {service === null && !isModelHere && (
        <div className="flex items-center gap-3 text-body">
          <p className="min-w-0 flex-1">{t("translator.noModel")}</p>
          <Button variant="outline" onClick={() => openSettings("scans")}>{t("translator.getModel")}</Button>
        </div>
      )}
      {service && (
        <>
          <p className="text-body">{t("translator.sent", { name: SERVICES[service].name })}</p>
          {SERVICES[service].keys.map((key) => (
            <KeyField
              key={key}
              label={SERVICES[service].keys.length > 1 ? t(`translator.keys.${key}`) : undefined}
              readStatus={KEY_ACTIONS[key].readStatus}
              store={KEY_ACTIONS[key].store}
              clear={KEY_ACTIONS[key].clear}
            />
          ))}
        </>
      )}
      {service && model !== undefined && (
        <>
          <Kept key={service} label={t("translator.model")} value={model} onKeep={(value) => change({ models: { ...models, [service]: value } })} />
          <Kept key={`${service} instruction`} label={t("translator.instruction")} value={instruction} isLong onKeep={(value) => change({ instruction: value })} />
        </>
      )}
    </>
  )
}

/** The field reads its status again whenever the way to read it changes, so there is one of each. */
const KEY_ACTIONS = Object.fromEntries(
  Object.values(SERVICES)
    .flatMap(({ keys }) => keys)
    .map((key) => [
      key,
      {
        readStatus: () => api.serviceKeyStatus(key),
        store: (value: string) => api.setServiceKey(key, value),
        clear: () => api.clearServiceKey(key),
      },
    ]),
) as Record<ServiceKey, { readStatus: () => ReturnType<typeof api.serviceKeyStatus>; store: (value: string) => Promise<void>; clear: () => Promise<void> }>

interface KeptProps {
  label: string
  value: string
  isLong?: boolean
  /** An empty text brings back what the app was made with. */
  onKeep: (value: string) => Promise<void>
}

function Kept({ label, value, isLong, onKeep }: KeptProps) {
  const { t } = useTranslation()
  const [typed, setTyped] = useState(value)
  useEffect(() => setTyped(value), [value])
  const id = isLong ? "translator-instruction" : "translator-model"
  return (
    <form
      className="space-y-2"
      onSubmit={(e) => {
        e.preventDefault()
        void onKeep(typed)
      }}
    >
      <Label htmlFor={id}>{label}</Label>
      <div className={cn("flex gap-2", isLong && "flex-col")}>
        {isLong ? (
          <TextArea id={id} value={typed} onChange={(e) => setTyped(e.target.value)} spellCheck={false} className="max-h-80" />
        ) : (
          <Input id={id} value={typed} onChange={(e) => setTyped(e.target.value)} spellCheck={false} />
        )}
        <div className="flex shrink-0 justify-end gap-2">
          <Button type="button" variant="outline" onClick={() => void onKeep("")}>{t("translator.reset")}</Button>
          <Button type="submit" disabled={!typed.trim() || typed === value}>{t("common.save")}</Button>
        </div>
      </div>
    </form>
  )
}
