import { useCallback, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Plus, Trash2, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { megabytes } from "@/lib/format"
import type { LocalModel, ModelChoice } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { ChoiceGroup, ChoiceRow } from "./choice-row"
import { ModelPicker } from "./model-picker"

const DEFAULT_NAME = "Tencent Hy-MT3-1.8B"
/** How often a model that is fetched is asked how far it is. */
const PROGRESS_MS = 300

interface Props {
  /** A model on this computer translates, and not a service. */
  isUsed: boolean
  onUse: () => Promise<void>
}

/** The models on this computer that translate: the one of the app, and one of the user's choice. */
export function LocalModels({ isUsed, onUse }: Props) {
  const { t } = useTranslation()
  const refreshModel = useAppStore((s) => s.refreshTranslationModel)
  const [models, setModels] = useState<LocalModel[] | null>(null)
  const [isPicking, setPicking] = useState(false)
  const [isWorking, setWorking] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const isFetching = isWorking || (models ?? []).some(({ state }) => state === "fetching")

  const look = useCallback(async () => {
    setModels(await api.modelsHere("translation"))
    await refreshModel()
  }, [refreshModel])
  useEffect(() => void look().catch(setError), [look])
  useEffect(() => {
    if (!isFetching) return
    const timer = setInterval(() => void look().catch(setError), PROGRESS_MS)
    return () => clearInterval(timer)
  }, [isFetching, look])

  async function run(action: () => Promise<void>) {
    setError(null)
    setWorking(true)
    try {
      await action()
    } catch (err) {
      setError(err)
    } finally {
      setWorking(false)
      await look().catch(setError)
    }
  }

  const use = (isOwn: boolean) =>
    run(async () => {
      await api.modelUse("translation", isOwn)
      await onUse()
    })
  const download = (isOwn: boolean) =>
    run(async () => {
      await api.modelUse("translation", isOwn)
      await api.translationFetch()
    })
  const choose = (choice: ModelChoice) =>
    run(async () => {
      await api.modelChoose("translation", choice)
      await api.translationFetch()
      setPicking(false)
    })

  const own = models?.find(({ chosen }) => chosen)?.chosen ?? null
  return (
    <div className="space-y-2">
      <ChoiceGroup title={t("translator.local")}>
        {models?.map(({ chosen, is_used, state, bytes, bytes_here }) => {
          const isOwn = chosen !== null
          const name = chosen?.repository ?? DEFAULT_NAME
          const status = state === "ready" ? megabytes(bytes) : state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)} %` : t("translator.notInstalled", { size: megabytes(bytes) })
          return (
            <ChoiceRow
              key={name}
              group="translator"
              name={name}
              detail={[chosen?.file ?? t("translator.default"), status].join(", ")}
              ready={state === "ready" ? t("translator.installed") : undefined}
              isChosen={isUsed && is_used}
              isDisabled={state !== "ready" || isFetching}
              onChoose={() => void use(isOwn)}
              actions={
                state === "fetching" ? (
                  <IconButton size="row" label={t("scans.stop")} onClick={() => void run(api.translationStopFetching)}>
                    <X />
                  </IconButton>
                ) : state === "ready" ? (
                  <IconButton size="row" isDestructive label={t("translator.remove")} disabled={isFetching} onClick={() => void run(() => api.modelRemove("translation", isOwn))}>
                    <Trash2 />
                  </IconButton>
                ) : (
                  <Button variant="outline" size="sm" disabled={isFetching} onClick={() => void download(isOwn)}>
                    {t("translator.download")}
                  </Button>
                )
              }
            />
          )
        })}
        {models && (
          <div>
            <button
              type="button"
              aria-expanded={isPicking}
              onClick={() => setPicking(!isPicking)}
              className="flex w-full items-center gap-3 px-3 py-2.5 text-left text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
              <Plus className="size-4.5 shrink-0" />
              {t("translator.addModel")}
            </button>
            {isPicking && <ModelPicker chosen={own} isBusy={isFetching} onChoose={(choice) => void choose(choice)} />}
          </div>
        )}
      </ChoiceGroup>
      {error !== null && <Failure error={error} className="text-body" />}
    </div>
  )
}
