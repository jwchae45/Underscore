import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, Pencil, Plus, Trash2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { LANGUAGE_MODELS, newApi } from "@/lib/apis"
import { megabytes } from "@/lib/format"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import type { Api, ApiKind, ModelId, ModelTime, Presence, Task } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { KeptField } from "./kept-field"
import { ADD, useLocalModels, type LocalModel } from "./local-models"
import { ModelActions } from "./model-actions"
import { ModelPicker } from "./model-picker"
import { AddButton, AddMenu, AddRow, MeasureButton, TaskRow, TaskTable } from "./task-table"
import { firstAfter, pace, timeOf, useSpeeds } from "./use-speeds"

/** Words read right on faint scans of twelve pages in English and six in Korean, in percent. Null where the model does not know the letters. */
const SCAN_ACCURACY: Partial<Record<ModelId, { english: number; korean: number | null }>> = {
  tiny: { english: 98, korean: null },
  small: { english: 99, korean: null },
  korean: { english: 92, korean: 96 },
}

const percent = (value: number | null | undefined) => value != null && `${value}%`

const sizeOf = ({ state, bytes, bytes_here }: Presence, size = bytes) => (state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)}%` : megabytes(size))

/** Nothing tells when the last use of a model is counted. */
const LOOK_EVERY_MS = 5000

interface Props {
  task: Task
  /** Before the app is set up, when there are no keys yet. */
  isLocalOnly?: boolean
  /** What its models run on, when they are to be measured without being asked. */
  device?: string | null
}

/** What can do a task, on this computer or through an API, and which of them does it. */
export function TaskModels({ task, isLocalOnly = false, device = null }: Props) {
  const { t } = useTranslation()
  const { models, places, isBusy: isChanging, error, setError, run } = useLocalModels(task)
  const choice = useAppStore((s) => s.taskChoices[task])
  const apis = useAppStore((s) => s.apis)
  const about = useAppStore((s) => s.modelsAbout)
  const askLicenses = useAppStore((s) => s.askLicenses)
  const [times, setTimes] = useState<ModelTime[]>([])
  const [isMeasuring, setMeasuring] = useState(false)
  const [asked, setAsked] = useState<ModelId | null>(null)
  const ready = (models ?? []).filter(({ presence }) => presence.state === "ready").map(({ id }) => id)
  const unasked = useSpeeds(task, ready, device)
  const measured = asked ?? unasked
  const isBusy = isChanging || isMeasuring
  const [adding, setAdding] = useState(false)
  const openSettings = useAppStore((s) => s.openSettings)
  const [listed, setListed] = useState(() => loadPrefs().taskApis[task] ?? [])
  const [isPromptOpen, setPromptOpen] = useState(false)
  useEffect(() => {
    const look = () => void api.modelTimes().then(setTimes, () => {})
    look()
    const timer = setInterval(look, LOOK_EVERY_MS)
    return () => clearInterval(timer)
  }, [measured, device])
  useEffect(() => () => void api.speedStop(task), [task])

  async function measure() {
    setError(null)
    setMeasuring(true)
    await api.speedMeasure(task, null, setAsked).catch(setError)
    setAsked(null)
    setMeasuring(false)
  }

  /** An API reads formulas, and a model on this computer finds them. */
  const missing = task === "formulas" && places && places.state !== "ready" ? places : null
  const names = task === "scans" ? ["English", "Korean", "TTFT", "tok/s"] : ["TTFT", "tok/s"]
  const numbersOf = (apiId: string | null, name: string | null | undefined, id?: ModelId) => {
    const accuracy = id && SCAN_ACCURACY[id]
    const time = timeOf(times, task, apiId, name)
    const ttft = firstAfter(time?.ttft_ms)
    const speed = id && id === measured ? <Loader2 className="ml-auto size-4 animate-spin" /> : pace(time?.tokens_per_second)
    return task === "scans" ? [percent(accuracy?.english), percent(accuracy?.korean), ttft, speed] : [ttft, speed]
  }
  const addModel = ADD[task]
  const able = apis.filter(({ tasks }) => tasks.includes(task))
  const hasPrompt = (id: string, kind: ApiKind) => task === "translation" && choice === id && LANGUAGE_MODELS.includes(kind)
  const isListed = ({ id }: Api) => id === choice || listed.includes(id)
  const offered = apis.filter((one) => !isListed(one) && (one.tasks.includes(task) || LANGUAGE_MODELS.includes(one.kind)))

  function list(ids: string[]) {
    setListed(ids)
    savePrefs({ taskApis: { ...loadPrefs().taskApis, [task]: ids } })
  }
  /** The one that did it until now stays in the table. */
  const keep = (...ids: string[]) => list([...new Set([...listed, ...(choice ? [choice] : []), ...ids])])

  function addApi(id: string) {
    keep(id)
    if (!missing) void run(() => api.taskChoose(task, id))
  }

  function takeOff(id: string) {
    list(listed.filter((one) => one !== id))
    if (choice === id) void run(() => api.taskChoose(task, null))
  }

  const rowOf = ({ id, isUsed, presence, size, use, fetch, stop, remove }: LocalModel) => {
    const model = about?.[id]
    const { state } = presence
    return (
      <TaskRow
        key={id}
        group={`task-${task}`}
        name={model?.name ?? ""}
        detail={model?.license}
        isReady={state === "ready"}
        isChosen={choice === null && isUsed}
        isDisabled={state !== "ready" || isBusy}
        onChoose={() => {
          keep()
          void run(async () => {
            await use()
            await api.taskChoose(task, null)
          })
        }}
        numbers={numbersOf(null, model?.name, id)}
        size={sizeOf(presence, size)}
        actions={remove && <ModelActions state={state} isDisabled={isBusy || id === measured} onFetch={() => void run(fetch)} onStop={() => void run(stop)} onRemove={() => void run(remove)} />}
      />
    )
  }

  return (
    <div className="space-y-2">
      <TaskTable numbers={names}>
        {models?.map(rowOf)}
        {!isLocalOnly &&
          able
            .filter(isListed)
            .map(({ id, kind, name, model }) => (
              <TaskRow
                key={id}
                group={`task-${task}`}
                name={model ?? name}
                // Two servers can have the same model.
                detail={able.some((other) => other.id !== id && other.model === model && model) ? name : null}
                isReady={!missing}
                isChosen={choice === id}
                isDisabled={isBusy || missing !== null}
                onChoose={() => addApi(id)}
                numbers={numbersOf(id, model ?? name)}
                size={missing && sizeOf(missing)}
                actions={
                  <>
                    {hasPrompt(id, kind) && (
                      <IconButton size="row" label={t("translator.instruction")} aria-expanded={isPromptOpen} onClick={() => setPromptOpen(!isPromptOpen)}>
                        <Pencil />
                      </IconButton>
                    )}
                    {missing && (
                      <ModelActions state={missing.state} isDisabled={isBusy} onFetch={() => void run(api.formulaPlacesFetch)} onStop={() => void run(api.formulaStopFetching)} onRemove={() => {}} />
                    )}
                    <IconButton size="row" isDestructive label={t("apis.takeOff")} disabled={isBusy} onClick={() => takeOff(id)}>
                      <Trash2 />
                    </IconButton>
                  </>
                }
              >
                {hasPrompt(id, kind) && isPromptOpen && <PromptField />}
              </TaskRow>
            ))}
        {!isLocalOnly && models && (
          <AddRow
            numbers={names}
            isAdding={adding}
            actions={
              <>
                <AddButton label={t("translator.addModel")} isOpen={adding} onClick={() => setAdding(!adding)} />
                <AddMenu
                  label={t("apis.add")}
                  sections={[
                    offered.map(({ id, name, model, tasks }) => {
                      const isAble = tasks.includes(task)
                      const lacks = t(task === "meanings" ? "apis.noEmbedding" : "apis.noChat")
                      return { label: model ?? name, detail: !isAble ? lacks : model ? name : undefined, isDisabled: !isAble, run: () => addApi(id) }
                    }),
                    [{ label: t("apis.addNew"), icon: Plus, run: () => openSettings("apis", newApi()) }],
                  ]}
                />
                <MeasureButton
                  isMeasuring={isMeasuring}
                  isDisabled={!isMeasuring && (isBusy || ready.length === 0)}
                  onClick={() => void (isMeasuring ? api.speedStop(task) : measure())}
                />
              </>
            }
          >
            {adding && (
              <ModelPicker
                // Any model with lines of letters may read scans, which is seen when it is added.
                purpose={task === "scans" ? null : task}
                isBusy={isBusy}
                onEnd={() => setAdding(false)}
                onChoose={(model) => {
                  setAdding(false)
                  void run(async () => {
                    await addModel(model)
                    void askLicenses().catch(() => {})
                  })
                }}
              />
            )}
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
  const [error, setError] = useState<unknown>(null)
  const read = () => api.translationInstruction().then(setText)
  useEffect(() => void read().catch(setError), [])

  async function keep(typed: string) {
    setError(null)
    await api.setTranslationInstruction(typed).then(read).catch(setError)
  }
  return (
    <>
      <KeptField id="translation-prompt" label={t("translator.instruction")} value={text} hasDefault isLong onKeep={keep} />
      {error !== null && <Failure error={error} className="pt-2" />}
    </>
  )
}
