import { useEffect, useState, type ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import * as api from "@/lib/api"
import { LANGUAGE_MODELS } from "@/lib/apis"
import { megabytes } from "@/lib/format"
import type { ModelAbout, ModelId, ModelPurpose, ModelTime, OcrModel, Task } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { ApiForm } from "./api-form"
import { KeptField } from "./kept-field"
import { FETCH, useLocalModels, type LocalModel } from "./local-models"
import { ModelActions } from "./model-actions"
import { ModelPicker } from "./model-picker"
import { AddButton, AddRow, TaskRow, TaskTable } from "./task-table"

/** Words read right on faint scans of twelve pages in English and six in Korean, in percent. Null where the model does not know the letters. */
const SCAN_ACCURACY: Record<OcrModel, { english: number; korean: number | null }> = {
  tiny: { english: 98, korean: null },
  small: { english: 99, korean: null },
  korean: { english: 92, korean: 96 },
}

const percent = (value: number | null) => value !== null && `${value}%`
const seconds = (ms: number | null | undefined) => ms != null && `${(ms / 1000).toFixed(ms < 1000 ? 2 : ms < 10_000 ? 1 : 0)} s`

interface Numbers {
  names: string[]
  of: (time: ModelTime | undefined, local?: { id: ModelId; about?: ModelAbout }) => ReactNode[]
}

const NUMBERS: Record<Task, Numbers> = {
  translation: { names: ["TTFT"], of: (time) => [seconds(time?.ttft_ms)] },
  formulas: { names: ["Latency"], of: (time) => [seconds(time?.latency_ms)] },
  meanings: { names: ["Dim", "Latency"], of: (time, local) => [local?.about?.dimensions, seconds(time?.latency_ms)] },
  scans: {
    names: ["English", "Korean", "Latency"],
    of: (time, local) => {
      const accuracy = local && SCAN_ACCURACY[local.id as OcrModel]
      return [accuracy && percent(accuracy.english), accuracy && percent(accuracy.korean), seconds(time?.latency_ms)]
    },
  },
}

const isPurpose = (task: Task): task is ModelPurpose => task === "translation" || task === "meanings"

interface Props {
  task: Task
  /** Before the app is set up, when there are no keys yet. */
  isLocalOnly?: boolean
}

/** What can do a task, on this computer or through an API, and which of them does it. */
export function TaskModels({ task, isLocalOnly = false }: Props) {
  const { t } = useTranslation()
  const { models, isBusy, error, run } = useLocalModels(task)
  const choice = useAppStore((s) => s.taskChoices[task])
  const apis = useAppStore((s) => s.apis)
  const about = useAppStore((s) => s.modelsAbout)
  const [times, setTimes] = useState<ModelTime[]>([])
  const [adding, setAdding] = useState<"model" | "api" | null>(null)
  useEffect(() => void api.modelTimes().then(setTimes, () => {}), [])

  const { names, of } = NUMBERS[task]
  const timeOf = (apiId: string | null, name: string | null | undefined) => times.find((time) => time.task === task && time.api_id === apiId && time.model === name)
  const add = (what: "model" | "api") => setAdding(adding === what ? null : what)

  const rowOf = ({ id, isUsed, presence, size, use, fetch, stop, remove }: LocalModel) => {
    const model = about?.[id]
    const { state, bytes, bytes_here } = presence
    return (
      <TaskRow
        key={id}
        group={`task-${task}`}
        name={model?.name ?? ""}
        license={model?.license}
        isReady={state === "ready"}
        isChosen={choice === null && isUsed}
        isDisabled={state !== "ready" || isBusy}
        onChoose={() =>
          void run(async () => {
            await use()
            await api.taskChoose(task, null)
          })
        }
        numbers={of(timeOf(null, model?.name), { id, about: model })}
        size={state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)}%` : megabytes(size)}
        actions={remove && <ModelActions state={state} isDisabled={isBusy} onFetch={() => void run(fetch)} onStop={() => void run(stop)} onRemove={() => void run(remove)} />}
      />
    )
  }

  return (
    <div className="space-y-2">
      <TaskTable numbers={names}>
        {models?.map(rowOf)}
        {!isLocalOnly &&
          apis
            .filter(({ tasks }) => tasks.includes(task))
            .map(({ id, kind, name, model }) => (
              <TaskRow
                key={id}
                group={`task-${task}`}
                name={model ?? name}
                isReady
                isChosen={choice === id}
                isDisabled={isBusy}
                onChoose={() => void run(() => api.taskChoose(task, id))}
                numbers={of(timeOf(id, model ?? name))}
              >
                {task === "translation" && choice === id && LANGUAGE_MODELS.includes(kind) && <PromptField />}
              </TaskRow>
            ))}
        {!isLocalOnly && models && (
          <AddRow
            isAdding={adding !== null}
            actions={
              <>
                {isPurpose(task) && <AddButton label={t("translator.addModel")} isOpen={adding === "model"} onClick={() => add("model")} />}
                <AddButton label={t("apis.add")} isOpen={adding === "api"} onClick={() => add("api")} />
              </>
            }
          >
            {adding === "model" && isPurpose(task) && (
              <ModelPicker
                isBusy={isBusy}
                onChoose={(model) =>
                  void run(async () => {
                    await api.modelChoose(task, model)
                    setAdding(null)
                    await FETCH[task]()
                  })
                }
              />
            )}
            {adding === "api" && <ApiForm task={task} onEnd={() => setAdding(null)} />}
          </AddRow>
        )}
      </TaskTable>
      {error !== null && <Failure error={error} className="text-body" />}
    </div>
  )
}

/** What a language model is asked with, the same for all of them. */
function PromptField() {
  const { t } = useTranslation()
  const [text, setText] = useState("")
  useEffect(() => void api.translationInstruction().then(setText), [])
  return <KeptField id="translation-prompt" label={t("translator.instruction")} value={text} hasDefault isLong onKeep={async (typed) => setText(await api.setTranslationInstruction(typed))} />
}
