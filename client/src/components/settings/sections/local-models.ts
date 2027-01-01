import { useCallback, useState } from "react"
import * as api from "@/lib/api"
import type { ModelId, ModelPurpose, Presence, Task } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { useFetching } from "./use-fetching"

/** A model on this computer, or one that can be brought here. */
export interface LocalModel {
  id: ModelId
  /** The one of them that does the task, unless an API does it. */
  isUsed: boolean
  presence: Presence
  /** With what comes with the app. */
  size: number
  use: () => Promise<void>
  fetch: () => Promise<void>
  stop: () => Promise<void>
  /** Null for what comes with the app. */
  remove: (() => Promise<void>) | null
}

/** Brings the one that is in use here. */
export const FETCH: Record<ModelPurpose, () => Promise<void>> = { translation: api.translationFetch, meanings: api.meaningFetch }

const ofPurpose = (purpose: ModelPurpose, stop: () => Promise<void>) => async (): Promise<LocalModel[]> =>
  (await api.modelsHere(purpose)).map(({ chosen, is_used: isUsed, ...presence }) => {
    const isOwn = chosen !== null
    const use = () => api.modelUse(purpose, isOwn)
    return {
      id: isOwn ? `own_${purpose}` : purpose,
      isUsed,
      presence,
      size: presence.bytes,
      use,
      fetch: async () => {
        await use()
        await FETCH[purpose]()
      },
      stop,
      remove: () => api.modelRemove(purpose, isOwn),
    }
  })

const MODELS: Record<Task, () => Promise<LocalModel[]>> = {
  translation: ofPurpose("translation", api.translationStopFetching),
  meanings: ofPurpose("meanings", api.meaningStopFetching),
  formulas: async () => {
    const presence = await api.formulaModel()
    return [
      { id: "formulas", isUsed: true, presence, size: presence.bytes, use: async () => {}, fetch: api.formulaFetch, stop: api.formulaStopFetching, remove: api.formulaRemove },
    ]
  },
  scans: async () => {
    const [models, { model: used }] = await Promise.all([api.ocrModels(), api.ocrChoice()])
    return models.map(({ model, size, ...presence }) => ({
      id: model,
      isUsed: model === used,
      presence,
      size,
      use: async () => api.ocrChoose({ ...(await api.ocrChoice()), model }),
      fetch: () => api.ocrFetch(model),
      stop: () => api.ocrStopFetching(model),
      remove: presence.bytes === 0 ? null : () => api.ocrRemove(model),
    }))
  },
}

export function useLocalModels(task: Task) {
  const refreshTask = useAppStore((s) => s.refreshTask)
  const [models, setModels] = useState<LocalModel[] | null>(null)
  const look = useCallback(async () => {
    setModels(await MODELS[task]())
    await refreshTask(task)
  }, [task, refreshTask])
  return { models, ...useFetching(look, (models ?? []).some(({ presence }) => presence.state === "fetching")) }
}
