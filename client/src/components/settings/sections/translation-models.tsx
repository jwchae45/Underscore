import { useCallback, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import * as api from "@/lib/api"
import type { ServiceKey, TranslationChoice, TranslationService } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { KeptField } from "./kept-field"
import { KeyField } from "./key-field"
import { ModelTable, ModelTableRow } from "./model-table"
import { OwnModels } from "./own-models"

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

/** Where Ollama and LM Studio answer unless they are told otherwise. */
const USUAL_SERVERS = ["http://localhost:11434/v1", "http://localhost:1234/v1"]

/** Who translates: a model on this computer, a company with the user's key, or a server of the user. */
export function TranslationModels() {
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
          <KeptField id="translator-endpoint" label={t("translator.address")} value={endpoint} placeholder={USUAL_SERVERS[0]} offers={async () => USUAL_SERVERS} onKeep={(value) => change({ endpoint: value })} />
        )}
        {option === "endpoint" && (
          <KeptField id="translator-model" label={t("translator.model")} value={model ?? ""} offers={() => api.modelsAt(endpoint)} onKeep={(value) => change({ models: { ...models, [option]: value } })} />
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
          <KeptField id="translator-model" label={t("translator.model")} value={model} hasDefault onKeep={(value) => change({ models: { ...models, [option]: value } })} />
        )}
        {model !== undefined && (
          <KeptField id="translator-instruction" label={t("translator.instruction")} value={instruction} hasDefault isLong onKeep={(value) => change({ instruction: value })} />
        )}
        <p className="text-label text-muted-foreground">{t("translator.sent", { name: nameOf(option) })}</p>
      </>
    )
  }

  return (
    <div className="space-y-3">
      <ModelTable choice={t("models.use")}>
        <OwnModels purpose="translation" isUsed={service === null} onUse={() => change({ service: null })} />
        {GROUPS.flatMap(({ title, services }) =>
          services.map((option) => (
            <ModelTableRow
              key={option}
              name={nameOf(option)}
              details={[t(title), about(option)].filter(Boolean)}
              ready={isReady(option) ? t("translator.connected") : undefined}
              size={option === "endpoint" ? undefined : t("translator.online")}
              choice={{ group: "translation", label: t("models.use"), isChosen: service === option, onChoose: () => void change({ service: option }) }}
            >
              {service === option && settingsOf(option)}
            </ModelTableRow>
          )),
        )}
      </ModelTable>
      {error !== null && <Failure error={error} />}
    </div>
  )
}

/** The field reads its status again whenever the way to read it changes, so there is one of each. */
const KEY_STATUS = Object.fromEntries(KEYS.map((key) => [key, () => api.serviceKeyStatus(key)])) as Record<ServiceKey, () => ReturnType<typeof api.serviceKeyStatus>>
