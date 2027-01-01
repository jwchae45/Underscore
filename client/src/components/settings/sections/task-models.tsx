import { useEffect, useState, type ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { Pencil } from "lucide-react"
import { Failure } from "@/components/failure"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { LANGUAGE_MODELS } from "@/lib/apis"
import { megabytes } from "@/lib/format"
import { licenseName } from "@/lib/license"
import type { ApiKind, ModelId, ModelTime, Presence, Task } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { ApiForm } from "./api-form"
import { KeptField } from "./kept-field"
import { ADD, useLocalModels, type LocalModel } from "./local-models"
import { ModelActions } from "./model-actions"
import { ModelPicker } from "./model-picker"
import { AddButton, AddRow, TaskRow, TaskTable } from "./task-table"

/** Words read right on faint scans of twelve pages in English and six in Korean, in percent. Null where the model does not know the letters. */
const SCAN_ACCURACY: Partial<Record<ModelId, { english: number; korean: number | null }>> = {
  tiny: { english: 98, korean: null },
  small: { english: 99, korean: null },
  korean: { english: 92, korean: 96 },
}

const percent = (value: number | null) => value !== null && `${value}%`
const seconds = (ms: number | null | undefined) => ms != null && `${(ms / 1000).toFixed(ms < 1000 ? 2 : ms < 10_000 ? 1 : 0)} s`

interface Numbers {
  names: string[]
  /** `id` is that of a model on this computer. */
  of: (time: ModelTime | undefined, dimensions?: number | null, id?: ModelId) => ReactNode[]
}

const NUMBERS: Record<Task, Numbers> = {
  translation: { names: ["TTFT"], of: (time) => [seconds(time?.ttft_ms)] },
  formulas: { names: ["Latency"], of: (time) => [seconds(time?.latency_ms)] },
  meanings: { names: ["Dim", "Latency"], of: (time, dimensions) => [dimensions, seconds(time?.latency_ms)] },
  scans: {
    names: ["English", "Korean", "Latency"],
    of: (time, _, id) => {
      const accuracy = id && SCAN_ACCURACY[id]
      return [accuracy && percent(accuracy.english), accuracy && percent(accuracy.korean), seconds(time?.latency_ms)]
    },
  },
}

const sizeOf = ({ state, bytes, bytes_here }: Presence, size = bytes) => (state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)}%` : megabytes(size))

interface Props {
  task: Task
  /** Before the app is set up, when there are no keys yet. */
  isLocalOnly?: boolean
}

/** What can do a task, on this computer or through an API, and which of them does it. */
export function TaskModels({ task, isLocalOnly = false }: Props) {
  const { t } = useTranslation()
  const { models, places, isBusy, error, run } = useLocalModels(task)
  const choice = useAppStore((s) => s.taskChoices[task])
  const apis = useAppStore((s) => s.apis)
  const about = useAppStore((s) => s.modelsAbout)
  const askLicenses = useAppStore((s) => s.askLicenses)
  const [times, setTimes] = useState<ModelTime[]>([])
  const [adding, setAdding] = useState<"model" | "api" | null>(null)
  const [isPromptOpen, setPromptOpen] = useState(false)
  useEffect(() => void api.modelTimes().then(setTimes, () => {}), [])

  /** An API reads formulas, and a model on this computer finds them. */
  const missing = task === "formulas" && places && places.state !== "ready" ? places : null
  const { names, of } = NUMBERS[task]
  const timeOf = (apiId: string | null, name: string | null | undefined) => times.find((time) => time.task === task && time.api_id === apiId && time.model === name)
  const addModel = ADD[task]
  const able = apis.filter(({ tasks }) => tasks.includes(task))
  const hasPrompt = (id: string, kind: ApiKind) => task === "translation" && choice === id && LANGUAGE_MODELS.includes(kind)
  const add = (what: "model" | "api") => setAdding(adding === what ? null : what)

  const rowOf = ({ id, isUsed, presence, size, use, fetch, stop, remove }: LocalModel) => {
    const model = about?.[id]
    const { state } = presence
    return (
      <TaskRow
        key={id}
        group={`task-${task}`}
        name={model?.name ?? ""}
        detail={model?.license && licenseName(model.license)}
        isReady={state === "ready"}
        isChosen={choice === null && isUsed}
        isDisabled={state !== "ready" || isBusy}
        onChoose={() =>
          void run(async () => {
            await use()
            await api.taskChoose(task, null)
          })
        }
        numbers={of(timeOf(null, model?.name), model?.dimensions, id)}
        size={sizeOf(presence, size)}
        actions={remove && <ModelActions state={state} isDisabled={isBusy} onFetch={() => void run(fetch)} onStop={() => void run(stop)} onRemove={() => void run(remove)} />}
      />
    )
  }

  return (
    <div className="space-y-2">
      <TaskTable numbers={names}>
        {models?.map(rowOf)}
        {!isLocalOnly &&
          able
            .map(({ id, kind, name, model, dimensions }) => (
              <TaskRow
                key={id}
                group={`task-${task}`}
                name={model ?? name}
                // Two servers can have the same model.
                detail={able.some((other) => other.id !== id && other.model === model && model) ? name : null}
                isReady={!missing}
                isChosen={choice === id}
                isDisabled={isBusy || missing !== null}
                onChoose={() => void run(() => api.taskChoose(task, id))}
                numbers={of(timeOf(id, model ?? name), dimensions)}
                size={missing && sizeOf(missing)}
                actions={
                  hasPrompt(id, kind) ? (
                    <IconButton size="row" label={t("translator.instruction")} aria-expanded={isPromptOpen} onClick={() => setPromptOpen(!isPromptOpen)}>
                      <Pencil />
                    </IconButton>
                  ) : missing && (
                    <ModelActions state={missing.state} isDisabled={isBusy} onFetch={() => void run(api.formulaPlacesFetch)} onStop={() => void run(api.formulaStopFetching)} onRemove={() => {}} />
                  )
                }
              >
                {hasPrompt(id, kind) && isPromptOpen && <PromptField />}
              </TaskRow>
            ))}
        {!isLocalOnly && models && (
          <AddRow
            isAdding={adding !== null}
            actions={
              <>
                {addModel && <AddButton label={t("translator.addModel")} isOpen={adding === "model"} onClick={() => add("model")} />}
                <AddButton label={t("apis.add")} isOpen={adding === "api"} onClick={() => add("api")} />
              </>
            }
          >
            {adding === "model" && addModel && (
              <ModelPicker
                isBusy={isBusy}
                onChoose={(model) => {
                  setAdding(null)
                  void run(async () => {
                    await addModel(model)
                    void askLicenses().catch(() => {})
                  })
                }}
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
