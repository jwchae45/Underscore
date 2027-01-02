import { useTranslation } from "react-i18next"
import { Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import * as api from "@/lib/api"
import { megabytes } from "@/lib/format"
import type { ModelPurpose, Presence } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { ModelActions } from "./model-actions"
import { ReadyMark } from "./ready-mark"
import { useFetching } from "./use-fetching"
import { useSpeed } from "./use-speeds"

/** Whether its speed is measured and shown once it is here. */
export interface Measures {
  isMeasured?: boolean
}

export function FormulaModel({ isMeasured }: Measures) {
  const { t } = useTranslation()
  const model = useAppStore((s) => s.formulaModel)
  const look = useAppStore((s) => s.refreshFormulaModel)
  const isOnline = useAppStore((s) => s.taskChoices.formulas !== null)
  const { error, run } = useFetching(look, model?.state === "fetching")
  return (
    <>
      {model && (
        <FetchedModel
          name={t("scans.formulas")}
          about={t("setup.about.formulas")}
          model={model}
          measures={isMeasured && "formulas"}
          onFetch={() => void run(isOnline ? api.formulaPlacesFetch : api.formulaFetch)}
          onRemove={() => void run(api.formulaRemove)}
          onStop={() => void run(api.formulaStopFetching)}
        />
      )}
      {error !== null && <Failure error={error} className="text-body" />}
    </>
  )
}

export function MeaningModel({ isMeasured }: Measures) {
  const { t } = useTranslation()
  const model = useAppStore((s) => s.meaningModel)
  const look = useAppStore((s) => s.refreshMeaningModel)
  const { error, run } = useFetching(look, model?.state === "fetching")
  return (
    <>
      {model && (
        <FetchedModel
          name={t("scans.meaning")}
          about={t("setup.about.meaning")}
          model={model}
          measures={isMeasured && "meanings"}
          onFetch={() => void run(api.meaningFetch)}
          onRemove={() => void run(api.meaningRemove)}
          onStop={() => void run(api.meaningStopFetching)}
        />
      )}
      {error !== null && <Failure error={error} className="text-body" />}
    </>
  )
}

interface Props {
  /** What it does. */
  name: string
  about: string
  model: Presence
  /** The task whose speed is measured and shown once it is here. */
  measures?: ModelPurpose | false
  onFetch: () => void
  onRemove: () => void
  onStop: () => void
}

/** A model that is introduced where its task is met first. */
export function FetchedModel({ name, about, model: { state, bytes, bytes_here }, measures, ...actions }: Props) {
  const { t } = useTranslation()
  return (
    <div className="flex items-center gap-3 rounded-md border px-3 py-2.5 text-body">
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-1.5 font-medium">
          {name}
          {state === "ready" && <ReadyMark label={t("translator.installed")} />}
        </p>
        <p className="text-label text-muted-foreground">{about}</p>
      </div>
      {measures && state === "ready" && <Speed task={measures} />}
      <span className="tabular-nums">{state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)}%` : megabytes(bytes)}</span>
      <ModelActions state={state} {...actions} />
    </div>
  )
}

function Speed({ task }: { task: ModelPurpose }) {
  const { isMeasuring, ttft, speed } = useSpeed(task, task)
  if (isMeasuring) return <Loader2 className="size-4 animate-spin" />
  return (
    <>
      {ttft && <span className="tabular-nums">TTFT {ttft}</span>}
      {speed && <span className="tabular-nums">{speed} tok/s</span>}
    </>
  )
}
