import { useCallback, useEffect, useState } from "react"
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
import { ChoiceGroup, ChoiceRow } from "./choice-row"
import { KeyField } from "./key-field"
import { LocalModels } from "./local-models"

const SERVICES: Record<TranslationService, { name: string | null; keys: ServiceKey[] }> = {
  deepl: { name: "DeepL", keys: ["deepl"] },
  google: { name: "Google Cloud Translation", keys: ["google"] },
  papago: { name: "Papago", keys: ["papago_id", "papago_secret"] },
  claude: { name: "Claude", keys: ["claude"] },
  openai: { name: "OpenAI", keys: ["openai"] },
  gemini: { name: "Gemini", keys: ["gemini"] },
  endpoint: { name: null, keys: ["endpoint"] },
}
const GROUPS = [
  { title: "translator.apis", services: ["deepl", "google", "papago"] },
  { title: "translator.llms", services: ["claude", "openai", "gemini"] },
  { title: "translator.own", services: ["endpoint"] },
] as const satisfies { title: string; services: TranslationService[] }[]
const KEYS = Object.values(SERVICES).flatMap(({ keys }) => keys)

/** Who translates: a model on this computer, a company with the user's key, or a server of the user. */
export function TranslationSection() {
  const { t } = useTranslation()
  const choice = useAppStore((s) => s.translationChoice)
  const refresh = useAppStore((s) => s.refreshTranslationModel)
  const [stored, setStored] = useState<ReadonlySet<ServiceKey>>(new Set())
  const [error, setError] = useState<unknown>(null)

  const readKeys = useCallback(async () => {
    const all = await Promise.all(KEYS.map(async (key) => ({ key, status: await api.serviceKeyStatus(key) })))
    setStored(new Set(all.filter(({ status }) => status.configured).map(({ key }) => key)))
  }, [])
  useEffect(() => void Promise.all([refresh(), readKeys()]).catch(setError), [refresh, readKeys])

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
  const { service, models, instruction, endpoint } = choice

  const isReady = (option: TranslationService) =>
    option === "endpoint" ? Boolean(endpoint && models.endpoint) : SERVICES[option].keys.every((key) => stored.has(key))
  const nameOf = (option: TranslationService) => SERVICES[option].name ?? t("translator.endpoint")
  const about = (option: TranslationService) => (option === "deepl" || option === "gemini" || option === "endpoint" ? t(`translator.about.${option}`) : undefined)

  function settingsOf(option: TranslationService) {
    const { keys } = SERVICES[option]
    const model = models[option]
    return (
      <>
        {option === "endpoint" && (
          <Kept id="translator-endpoint" label={t("translator.address")} value={endpoint} placeholder="http://localhost:11434/v1" onKeep={(value) => change({ endpoint: value })} />
        )}
        {option === "endpoint" && (
          <Kept id="translator-model" label={t("translator.model")} value={model ?? ""} onKeep={(value) => change({ models: { ...models, [option]: value } })} />
        )}
        {keys.map((key) => (
          <KeyField
            key={key}
            label={key === "papago_id" || key === "papago_secret" || key === "endpoint" ? t(`translator.keys.${key}`) : undefined}
            readStatus={KEY_STATUS[key]}
            store={(value) => api.setServiceKey(key, value).then(readKeys)}
            clear={() => api.clearServiceKey(key).then(readKeys)}
          />
        ))}
        {model !== undefined && option !== "endpoint" && (
          <Kept id="translator-model" label={t("translator.model")} value={model} hasDefault onKeep={(value) => change({ models: { ...models, [option]: value } })} />
        )}
        {model !== undefined && (
          <Kept id="translator-instruction" label={t("translator.instruction")} value={instruction} hasDefault isLong onKeep={(value) => change({ instruction: value })} />
        )}
        <p className="text-label text-muted-foreground">{t("translator.sent", { name: nameOf(option) })}</p>
      </>
    )
  }

  return (
    <div role="radiogroup" aria-label={t("translator.who")} className="space-y-6">
      <LocalModels isUsed={service === null} onUse={() => change({ service: null })} />
      {GROUPS.map(({ title, services }) => (
        <ChoiceGroup key={title} title={t(title)}>
          {services.map((option) => (
            <ChoiceRow
              key={option}
              group="translator"
              name={nameOf(option)}
              detail={about(option)}
              ready={isReady(option) ? t("translator.connected") : undefined}
              isChosen={service === option}
              onChoose={() => void change({ service: option })}
            >
              {service === option && settingsOf(option)}
            </ChoiceRow>
          ))}
        </ChoiceGroup>
      ))}
      {error !== null && <Failure error={error} />}
    </div>
  )
}

/** The field reads its status again whenever the way to read it changes, so there is one of each. */
const KEY_STATUS = Object.fromEntries(KEYS.map((key) => [key, () => api.serviceKeyStatus(key)])) as Record<ServiceKey, () => ReturnType<typeof api.serviceKeyStatus>>

interface KeptProps {
  id: string
  label: string
  value: string
  placeholder?: string
  isLong?: boolean
  /** An empty text brings back what the app was made with. */
  hasDefault?: boolean
  onKeep: (value: string) => Promise<void>
}

function Kept({ id, label, value, placeholder, isLong, hasDefault, onKeep }: KeptProps) {
  const { t } = useTranslation()
  const [typed, setTyped] = useState(value)
  useEffect(() => setTyped(value), [value])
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
          <Input id={id} value={typed} placeholder={placeholder} onChange={(e) => setTyped(e.target.value)} spellCheck={false} />
        )}
        <div className="flex shrink-0 justify-end gap-2">
          {hasDefault && <Button type="button" variant="outline" onClick={() => void onKeep("")}>{t("translator.reset")}</Button>}
          <Button type="submit" disabled={(hasDefault && !typed.trim()) || typed === value}>{t("common.save")}</Button>
        </div>
      </div>
    </form>
  )
}
