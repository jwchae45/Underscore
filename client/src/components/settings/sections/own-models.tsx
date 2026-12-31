import { useCallback, useState } from "react"
import { useTranslation } from "react-i18next"
import { Plus } from "lucide-react"
import { Failure } from "@/components/failure"
import * as api from "@/lib/api"
import type { LocalModel, ModelChoice, ModelPurpose } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { ModelActions } from "./model-actions"
import { ModelPicker } from "./model-picker"
import { COLUMNS, ModelTableRow, sizeOf } from "./model-table"
import { useFetching } from "./use-fetching"

/** What the app was made with, and how each purpose is fetched. */
const PURPOSES = {
  meanings: { name: "EmbeddingGemma 2", fetch: api.meaningFetch, stop: api.meaningStopFetching },
  translation: { name: "Tencent Hy-MT3-1.8B", fetch: api.translationFetch, stop: api.translationStopFetching },
} satisfies Record<ModelPurpose, unknown>

interface Props {
  purpose: ModelPurpose
  /** Nothing else does the task, such as a service. */
  isUsed?: boolean
  onUse?: () => Promise<void>
}

/** The rows of the models on this computer for a task: the one of the app, one of the user's choice, and a way to choose it. */
export function OwnModels({ purpose, isUsed = true, onUse }: Props) {
  const { t } = useTranslation()
  const { name, fetch, stop } = PURPOSES[purpose]
  const refresh = useAppStore((s) => (purpose === "meanings" ? s.refreshMeaningModel : s.refreshTranslationModel))
  const [models, setModels] = useState<LocalModel[] | null>(null)
  const [isPicking, setPicking] = useState(false)

  const look = useCallback(async () => {
    setModels(await api.modelsHere(purpose))
    await refresh()
  }, [purpose, refresh])
  const { isBusy, error, run } = useFetching(look, (models ?? []).some(({ state }) => state === "fetching"))

  const use = (isOwn: boolean) =>
    run(async () => {
      await api.modelUse(purpose, isOwn)
      await onUse?.()
    })
  const download = (isOwn: boolean) =>
    run(async () => {
      await api.modelUse(purpose, isOwn)
      await fetch()
    })
  const choose = (choice: ModelChoice) =>
    run(async () => {
      await api.modelChoose(purpose, choice)
      setPicking(false)
      await fetch()
    })

  const own = models?.find(({ chosen }) => chosen)?.chosen ?? null
  return (
    <>
      {models?.map((model) => {
        const { chosen, is_used, state } = model
        const isOwn = chosen !== null
        return (
          <ModelTableRow
            key={chosen?.repository ?? name}
            name={chosen?.repository ?? name}
            details={[chosen?.file ?? t("translator.default")]}
            ready={state === "ready" ? t("translator.installed") : undefined}
            size={sizeOf(model)}
            choice={{
              group: purpose,
              label: t("models.use"),
              isChosen: isUsed && is_used,
              isDisabled: state !== "ready" || isBusy,
              onChoose: () => void use(isOwn),
            }}
            actions={
              <ModelActions
                state={state}
                isDisabled={isBusy}
                onFetch={() => void download(isOwn)}
                onStop={() => void run(stop)}
                onRemove={() => void run(() => api.modelRemove(purpose, isOwn))}
              />
            }
          />
        )
      })}
      {models && (
        <tr>
          <td colSpan={COLUMNS}>
            <button
              type="button"
              aria-expanded={isPicking}
              onClick={() => setPicking(!isPicking)}
              className="flex w-full items-center gap-2 rounded-md px-3 py-2.5 text-left text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
            >
              <Plus className="size-icon shrink-0" />
              {t("translator.addModel")}
            </button>
            {isPicking && <ModelPicker chosen={own} isBusy={isBusy} onChoose={(choice) => void choose(choice)} />}
            {error !== null && <Failure error={error} className="px-3 pb-3" />}
          </td>
        </tr>
      )}
    </>
  )
}
