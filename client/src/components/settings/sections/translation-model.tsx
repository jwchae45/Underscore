import { useCallback, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import * as api from "@/lib/api"
import type { LocalModel } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { FetchedModel, type Measures } from "./fetched-models"
import { useFetching } from "./use-fetching"

/** The one that the app was made with. Others are added in the settings. */
export function TranslationModel({ isMeasured }: Measures) {
  const { t } = useTranslation()
  const refreshModel = useAppStore((s) => s.refreshTranslationModel)
  const [model, setModel] = useState<LocalModel | null>(null)
  const look = useCallback(async () => {
    const here = await api.modelsHere("translation")
    setModel(here.find(({ chosen }) => chosen === null) ?? null)
    await refreshModel()
  }, [refreshModel])
  const { error, run } = useFetching(look, model?.state === "fetching")

  async function fetch() {
    await api.modelUse("translation", false)
    await api.translationFetch()
  }

  return (
    <>
      {model && (
        <FetchedModel
          name={t("setup.translation")}
          about={t("setup.about.translation")}
          model={model}
          measures={isMeasured && "translation"}
          onFetch={() => void run(fetch)}
          onRemove={() => void run(() => api.modelRemove("translation", false))}
          onStop={() => void run(api.translationStopFetching)}
        />
      )}
      {error !== null && <Failure error={error} className="text-body" />}
    </>
  )
}
