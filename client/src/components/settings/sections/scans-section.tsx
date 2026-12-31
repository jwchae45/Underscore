import { useCallback, useEffect, useState, type ComponentProps } from "react"
import { useTranslation } from "react-i18next"
import { Replace } from "lucide-react"
import { Failure } from "@/components/failure"
import { Checkbox } from "@/components/ui/checkbox"
import { IconButton } from "@/components/ui/icon-button"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { Gpu, ModelChoice, OcrChoice, OcrModel, OcrModelView, Presence } from "@/lib/types"
import { cn } from "@/lib/utils"
import { ModelActions } from "./model-actions"
import { ModelPicker } from "./model-picker"
import { ReadyMark } from "./ready-mark"
import { useFetching } from "./use-fetching"
import { useAppStore } from "@/stores/app-store"

/**
 * Words read right on faint scans of twelve pages in English and six in Korean, in percent, and seconds for one page on a
 * laptop with an i7-1065G7. Null where the model does not know the letters.
 */
const MEASURED: Record<OcrModel, { network: string; english: number; korean: number | null; seconds: number }> = {
  tiny: { network: "PP-OCRv6 tiny", english: 98, korean: null, seconds: 3 },
  small: { network: "PP-OCRv6 small", english: 99, korean: null, seconds: 10 },
  korean: { network: "PP-OCRv5 Korean", english: 92, korean: 96, seconds: 13 },
}

const megabytes = (bytes: number) => `${Math.round(bytes / 1e6)} MB`

/** Which models read scanned pages. */
export function ScanModels() {
  const { t } = useTranslation()
  const models = useAppStore((s) => s.ocrModels)
  const refreshModels = useAppStore((s) => s.refreshOcrModels)
  const [choice, setChoice] = useState<OcrChoice | null>(null)
  const look = useCallback(async () => {
    await refreshModels()
    setChoice(await api.ocrChoice())
  }, [refreshModels])
  const { error, setError, run } = useFetching(look, models.some(({ state }) => state === "fetching"))

  return (
    <div className="space-y-3">
      <table className="w-full border-separate border-spacing-0 overflow-hidden rounded-md border text-body">
        <thead className="text-label text-muted-foreground">
          <tr className="[&>th]:border-b [&>th]:px-3 [&>th]:py-2 [&>th]:text-right [&>th]:font-normal">
            <th className="text-left!">{t("scans.model")}</th>
            <th>{t("scans.english")}</th>
            <th>{t("scans.korean")}</th>
            <th>{t("scans.perPage")}</th>
            <th>{t("scans.size")}</th>
            <th className="text-center!">{t("scans.default")}</th>
            <th className="w-px" />
          </tr>
        </thead>
        <tbody className="[&>tr:not(:last-child)>td]:border-b">
          {models.map((view) => (
            <ModelRow
              key={view.model}
              view={view}
              isChosen={choice?.model === view.model}
              onFetch={() => void run(() => api.ocrFetch(view.model))}
              onRemove={() => void run(() => api.ocrRemove(view.model))}
              onStop={() => void run(() => api.ocrStopFetching(view.model))}
              onChoose={() => choice && void run(() => api.ocrChoose({ ...choice, model: view.model }))}
            />
          ))}
        </tbody>
      </table>
      {choice && <GpuField chosen={choice.gpu} onChoose={(gpu) => void run(() => api.ocrChoose({ ...choice, gpu }))} onError={setError} />}
      {error !== null && <Failure error={error} className="text-body" />}
    </div>
  )
}

interface TaskProps {
  /** Says what it is good for, in place of its name. */
  isIntroduced?: boolean
}

export function FormulaModel({ isIntroduced = false }: TaskProps) {
  const { t } = useTranslation()
  const model = useAppStore((s) => s.formulaModel)
  const look = useAppStore((s) => s.refreshFormulaModel)
  const { error, run } = useFetching(look, model?.state === "fetching")
  return (
    <>
      {model && (
        <FetchedModel
          name={t("scans.formulas")}
          details={[isIntroduced ? t("setup.about.formulas") : "PP-DocLayoutV4, screen2tex-student-104m", t("scans.formulasLicense")]}
          model={model}
          onFetch={() => void run(api.formulaFetch)}
          onRemove={() => void run(api.formulaRemove)}
          onStop={() => void run(api.formulaStopFetching)}
        />
      )}
      {error !== null && <Failure error={error} className="text-body" />}
    </>
  )
}

export function MeaningModel({ isIntroduced = false }: TaskProps) {
  const { t } = useTranslation()
  const model = useAppStore((s) => s.meaningModel)
  const refresh = useAppStore((s) => s.refreshMeaningModel)
  const [own, setOwn] = useState<ModelChoice | null>(null)
  const look = useCallback(async () => {
    await refresh()
    setOwn(await api.modelChosen("meanings"))
  }, [refresh])
  const { isBusy, error, run } = useFetching(look, model?.state === "fetching")

  const picker = {
    chosen: own,
    isBusy,
    onChoose: (choice: ModelChoice) =>
      void run(async () => {
        await api.modelChoose("meanings", choice)
        await api.meaningFetch()
      }),
    onReset: () => void run(() => api.modelUnchoose("meanings")),
  }
  return (
    <>
      {model && (
        <FetchedModel
          name={t("scans.meaning")}
          details={isIntroduced ? [t("setup.about.meaning")] : own ? [own.repository, own.file] : ["EmbeddingGemma 2"]}
          picker={isIntroduced ? undefined : picker}
          model={model}
          onFetch={() => void run(api.meaningFetch)}
          onRemove={() => void run(api.meaningRemove)}
          onStop={() => void run(api.meaningStopFetching)}
        />
      )}
      {error !== null && <Failure error={error} className="text-body" />}
    </>
  )
}

export const TaskModels = (props: TaskProps) => (
  <div className="space-y-3">
    <FormulaModel {...props} />
    <MeaningModel {...props} />
  </div>
)

/** Off until the user turns it on, as another program may need the GPU. Not even their names are asked for before. */
function GpuField({ chosen, onChoose, onError }: { chosen: Gpu | null; onChoose: (gpu: Gpu | null) => void; onError: (error: unknown) => void }) {
  const { t } = useTranslation()
  const [isOn, setOn] = useState(chosen !== null)
  const [gpus, setGpus] = useState<Gpu[] | null>(null)

  useEffect(() => {
    if (!isOn) return
    let isCurrent = true
    api.ocrGpus().then((found) => {
      if (!isCurrent) return
      setGpus(found)
      // With one there is nothing to choose.
      if (found.length === 1 && !chosen) onChoose(found[0])
    }, onError)
    return () => {
      isCurrent = false
    }
  }, [isOn])

  function turn(on: boolean) {
    setOn(on)
    if (!on && chosen) onChoose(null)
  }

  return (
    <div className="space-y-1 pt-3">
      <div className="flex items-center gap-3">
        <Checkbox id="ocr-gpu" label={t("scans.gpu")} checked={isOn} onChange={(e) => turn(e.target.checked)} />
        <Label htmlFor="ocr-gpu">{t("scans.gpu")}</Label>
      </div>
      {isOn && gpus?.length === 0 && <p className="pl-7.5 text-body text-muted-foreground">{t("scans.noGpu")}</p>}
      {isOn &&
        gpus?.map((gpu) => (
          <label key={`${gpu.index} ${gpu.name}`} className="flex h-row-target w-fit cursor-pointer items-center gap-3 pl-7.5 text-body">
            <input
              type="radio"
              name="ocr-gpu"
              checked={chosen?.index === gpu.index && chosen.name === gpu.name}
              onChange={() => onChoose(gpu)}
              className="size-4.5 accent-foreground"
            />
            {gpu.name}
          </label>
        ))}
    </div>
  )
}

interface FetchedModelProps {
  /** What it does. */
  name: string
  details: string[]
  model: Presence
  onFetch: () => void
  onRemove: () => void
  onStop: () => void
  /** For a task that the user can take another model for. */
  picker?: ComponentProps<typeof ModelPicker>
}

/** A model there is only one of for its task. */
export function FetchedModel({ name, details, model: { state, bytes, bytes_here }, onFetch, onRemove, onStop, picker }: FetchedModelProps) {
  const { t } = useTranslation()
  const [isPicking, setPicking] = useState(false)
  return (
    <div className="rounded-md border text-body">
      <div className="flex items-center gap-3 px-3 py-2.5">
        <div className="min-w-0 flex-1">
          <p className="flex items-center gap-1.5 font-medium">
            {name}
            {state === "ready" && <ReadyMark label={t("translator.installed")} />}
          </p>
          {details.map((detail) => (
            <p key={detail} className="text-label text-muted-foreground">
              {detail}
            </p>
          ))}
        </div>
        <span className="tabular-nums">{state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)} %` : megabytes(bytes)}</span>
        {picker && (
          <IconButton size="row" label={t("models.other")} aria-pressed={isPicking} onClick={() => setPicking(!isPicking)}>
            <Replace />
          </IconButton>
        )}
        <ModelActions state={state} onFetch={onFetch} onStop={onStop} onRemove={onRemove} />
      </div>
      {picker && isPicking && <ModelPicker {...picker} />}
    </div>
  )
}

interface RowProps {
  view: OcrModelView
  isChosen: boolean
  onFetch: () => void
  onRemove: () => void
  onStop: () => void
  onChoose: () => void
}

function ModelRow({ view: { model, state, size, bytes, bytes_here }, isChosen, onFetch, onRemove, onStop, onChoose }: RowProps) {
  const { t } = useTranslation()
  const { network, english, korean, seconds } = MEASURED[model]
  const name = t(`scans.models.${model}`)
  const comesWithTheApp = bytes === 0
  return (
    <tr className="[&>td]:px-3 [&>td]:py-2.5 [&>td]:whitespace-nowrap [&>td]:text-right [&>td]:tabular-nums">
      <td className="text-left!">
        <div className="flex items-center gap-1.5 font-medium">
          {name}
          {state === "ready" && <ReadyMark label={t("translator.installed")} />}
        </div>
        <div className="text-label text-muted-foreground">{network}</div>
      </td>
      <td>{english} %</td>
      <td className={cn(korean === null && "text-muted-foreground")}>{korean === null ? t("scans.unknown") : `${korean} %`}</td>
      <td>{t("scans.seconds", { seconds })}</td>
      <td>
        {state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)} %` : megabytes(size)}
      </td>
      <td>
        <input
          type="radio"
          name="ocr-model"
          aria-label={`${t("scans.default")}: ${name}`}
          checked={isChosen}
          disabled={state !== "ready"}
          onChange={onChoose}
          className="mx-auto block size-4.5 accent-foreground"
        />
      </td>
      <td>{!comesWithTheApp && <div className="flex justify-end"><ModelActions state={state} onFetch={onFetch} onStop={onStop} onRemove={onRemove} /></div>}</td>
    </tr>
  )
}
