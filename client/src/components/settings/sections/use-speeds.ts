import { useEffect, useRef, useState } from "react"
import * as api from "@/lib/api"
import type { ModelId, ModelTime, Task } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"

export const timeOf = (times: ModelTime[], task: Task, apiId: string | null, name: string | null | undefined) =>
  times.find((time) => time.task === task && time.api_id === apiId && time.model === name)

/** With three digits, as more of them change from one use to the next. */
export const pace = (tokens: number | null | undefined) => tokens != null && Number(tokens.toPrecision(3)).toLocaleString("en")

/** The time to the first of an answer. */
export const firstAfter = (ms: number | null | undefined) =>
  ms != null && (ms < 999.5 ? `${Math.round(ms)} ms` : `${Number((ms / 1000).toPrecision(3)).toLocaleString("en")} s`)

async function isMeasured(task: Task, id: ModelId) {
  const [times, about] = await Promise.all([api.modelTimes(), api.modelsAbout()])
  return timeOf(times, task, null, about[id]?.name)?.is_measured ?? false
}

/**
 * Measures the models that are here and were not measured yet, and tells which one is at it. `device` is what they
 * run on, and null measures nothing.
 */
export function useSpeeds(task: Task, ready: ModelId[], device: string | null): ModelId | null {
  const [measured, setMeasured] = useState<ModelId | null>(null)
  const ending = useRef<Promise<void>>(Promise.resolve())
  const ids = ready.join(" ")
  useEffect(() => {
    if (device === null || ids === "") return
    let isCurrent = true
    const measure = async () => {
      // It would stop what begins here.
      await ending.current
      for (const id of ids.split(" ") as ModelId[]) {
        if (!isCurrent || (await isMeasured(task, id)) || !isCurrent) continue
        setMeasured(id)
        await api.speedMeasure(task, id, () => {})
      }
    }
    // Nobody asked for it, and the column stays empty.
    void measure()
      .catch(() => {})
      .then(() => isCurrent && setMeasured(null))
    return () => {
      isCurrent = false
      setMeasured(null)
      ending.current = api.speedStop(task).catch(() => {})
    }
  }, [task, ids, device])
  return measured
}

/** How fast a model is that is here, which is measured when it was not. */
export function useSpeed(task: Task, id: ModelId) {
  const name = useAppStore((s) => s.modelsAbout?.[id]?.name)
  const isMeasuring = useSpeeds(task, [id], "") !== null
  const [times, setTimes] = useState<ModelTime[]>([])
  useEffect(() => void api.modelTimes().then(setTimes, () => {}), [isMeasuring])
  const time = timeOf(times, task, null, name)
  return { isMeasuring, ttft: firstAfter(time?.ttft_ms), speed: pace(time?.tokens_per_second) }
}
