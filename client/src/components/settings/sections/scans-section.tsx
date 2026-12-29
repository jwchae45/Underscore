import { useCallback, useEffect, useState, type ComponentProps } from "react"
import { useTranslation } from "react-i18next"
import { Replace, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { Checkbox } from "@/components/ui/checkbox"
import { IconButton } from "@/components/ui/icon-button"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { Gpu, ModelChoice, ModelPurpose, OcrChoice, OcrModel, OcrModelView, Presence } from "@/lib/types"
import { cn } from "@/lib/utils"
import { ModelPicker } from "./model-picker"
import { useAppStore } from "@/stores/app-store"

/** How often a model that is fetched is asked how far it is. */
const PROGRESS_MS = 300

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

/** Which models read scanned pages. What is checked is fetched at once, and what is not is not on the computer. */
export function ScansSection() {
  const { t } = useTranslation()
  const models = useAppStore((s) => s.ocrModels)
  const refreshOcrModels = useAppStore((s) => s.refreshOcrModels)
  const formulaModel = useAppStore((s) => s.formulaModel)
  const refreshFormulaModel = useAppStore((s) => s.refreshFormulaModel)
  const meaningModel = useAppStore((s) => s.meaningModel)
  const refreshMeaningModel = useAppStore((s) => s.refreshMeaningModel)
  const translationModel = useAppStore((s) => s.translationModel)
  const refreshTranslationModel = useAppStore((s) => s.refreshTranslationModel)
  const [choice, setChoice] = useState<OcrChoice | null>(null)
  const [own, setOwn] = useState<Record<ModelPurpose, ModelChoice | null>>({ meanings: null, translation: null })
  const [error, setError] = useState<unknown>(null)
  /** A fetching shows up in the models only a moment after it was asked for. */
  const [isWorking, setWorking] = useState(false)
  const isFetching = isWorking || [...models, formulaModel, meaningModel, translationModel].some((model) => model?.state === "fetching")

  const refresh = useCallback(async () => {
    await Promise.all([refreshOcrModels(), refreshFormulaModel(), refreshMeaningModel(), refreshTranslationModel()])
  }, [refreshOcrModels, refreshFormulaModel, refreshMeaningModel, refreshTranslationModel])

  async function reload() {
    await refresh()
    const [choice, meanings, translation] = await Promise.all([api.ocrChoice(), api.modelChosen("meanings"), api.modelChosen("translation")])
    setChoice(choice)
    setOwn({ meanings, translation })
  }

  useEffect(() => void reload().catch(setError), [])
  useEffect(() => {
    if (!isFetching) return
    const timer = setInterval(() => void refresh().catch(setError), PROGRESS_MS)
    return () => clearInterval(timer)
  }, [isFetching, refresh])

  async function attempt(action: () => Promise<void>) {
    setError(null)
    setWorking(true)
    try {
      await action()
    } catch (err) {
      setError(err)
    } finally {
      setWorking(false)
      await reload().catch(setError)
    }
  }

  const FETCH = { meanings: api.meaningFetch, translation: api.translationFetch }
  /** The model of the user's choice for one purpose, or that of the app. */
  const picker = (purpose: ModelPurpose) => ({
    chosen: own[purpose],
    isBusy: isFetching,
    onChoose: (choice: ModelChoice) =>
      void attempt(async () => {
        await api.modelChoose(purpose, choice)
        await FETCH[purpose]()
      }),
    onReset: () => void attempt(() => api.modelUnchoose(purpose)),
  })

  const choose = (model: OcrModel) => choice && void attempt(() => api.ocrChoose({ ...choice, model }))

  return (
    <div className="space-y-3">
      <table className="w-full border-separate border-spacing-0 overflow-hidden rounded-md border text-body">
        <thead className="text-label text-muted-foreground">
          <tr className="[&>th]:border-b [&>th]:px-3 [&>th]:py-2 [&>th]:text-right [&>th]:font-normal">
            <th className="w-px" />
            <th className="text-left!">{t("scans.model")}</th>
            <th>{t("scans.english")}</th>
            <th>{t("scans.korean")}</th>
            <th>{t("scans.perPage")}</th>
            <th>{t("scans.size")}</th>
            <th className="text-center!">{t("scans.default")}</th>
          </tr>
        </thead>
        <tbody className="[&>tr:not(:last-child)>td]:border-b">
          {models.map((view) => (
            <ModelRow
              key={view.model}
              view={view}
              isChosen={choice?.model === view.model}
              onCheck={(on) => void attempt(() => (on ? api.ocrFetch(view.model) : api.ocrRemove(view.model)))}
              onStop={() => void attempt(() => api.ocrStopFetching(view.model))}
              onChoose={() => choose(view.model)}
            />
          ))}
        </tbody>
      </table>
      {choice && <GpuField chosen={choice.gpu} onChoose={(gpu) => void attempt(() => api.ocrChoose({ ...choice, gpu }))} onError={setError} />}
      {formulaModel && (
        <FetchedModel
          id="formula-model"
          name={t("scans.formulas")}
          details={["PP-DocLayoutV4, screen2tex-student-104m", t("scans.formulasLicense")]}
          model={formulaModel}
          onCheck={(on) => void attempt(on ? api.formulaFetch : api.formulaRemove)}
          onStop={() => void attempt(api.formulaStopFetching)}
        />
      )}
      {meaningModel && (
        <FetchedModel
          id="meaning-model"
          name={t("scans.meaning")}
          details={own.meanings ? [own.meanings.repository, own.meanings.file] : ["EmbeddingGemma 2"]}
          picker={picker("meanings")}
          model={meaningModel}
          onCheck={(on) => void attempt(on ? api.meaningFetch : api.meaningRemove)}
          onStop={() => void attempt(api.meaningStopFetching)}
        />
      )}
      {translationModel && (
        <FetchedModel
          id="translation-model"
          name={t("scans.translation")}
          details={own.translation ? [own.translation.repository, own.translation.file] : ["Tencent Hy-MT3-1.8B"]}
          picker={picker("translation")}
          model={translationModel}
          onCheck={(on) => void attempt(on ? api.translationFetch : api.translationRemove)}
          onStop={() => void attempt(api.translationStopFetching)}
        />
      )}
      {error !== null && <Failure error={error} className="text-body" />}
    </div>
  )
}

/** Off until the user turns it on, as another program may need the GPU. Not even their names are asked for before. */
function GpuField({ chosen, onChoose, onError }: { chosen: Gpu | null; onChoose: (gpu: Gpu | null) => void; onError: (error: unknown) => void }) {
  const { t } = useTranslation()
  const [isOn, setOn] = useState(chosen !== null)
  const [gpus, setGpus] = useState<Gpu[] | null>(null)

  useEffect(() => {
    if (!isOn) return
    let isCurrent = true
    api.ocrGpus().then((found) => isCurrent && setGpus(found), onError)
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
  id: string
  /** What it does. */
  name: string
  details: string[]
  model: Presence
  onCheck: (on: boolean) => void
  onStop: () => void
  /** For a task that the user can take another model for. */
  picker?: ComponentProps<typeof ModelPicker>
}

/** A model there is only one of for its task. */
function FetchedModel({ id, name, details, model: { state, bytes, bytes_here }, onCheck, onStop, picker }: FetchedModelProps) {
  const { t } = useTranslation()
  const [isPicking, setPicking] = useState(false)
  return (
    <div className="rounded-md border text-body">
      <div className="flex items-center gap-3 px-3 py-2.5">
        <Checkbox
          id={id}
          label={name}
          checked={state === "ready"}
          isPartial={state === "fetching"}
          disabled={state === "fetching"}
          onChange={(e) => onCheck(e.target.checked)}
        />
        <Label htmlFor={id} className="block min-w-0 flex-1">
          <span className="block font-medium">{name}</span>
          {details.map((detail) => (
            <span key={detail} className="block text-label font-normal text-muted-foreground">
              {detail}
            </span>
          ))}
        </Label>
        <span className="tabular-nums">{state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)} %` : megabytes(bytes)}</span>
        {state === "fetching" && (
          <IconButton size="row" label={t("scans.stop")} onClick={onStop}>
            <X />
          </IconButton>
        )}
        {picker && (
          <IconButton size="row" label={t("models.other")} aria-pressed={isPicking} onClick={() => setPicking(!isPicking)}>
            <Replace />
          </IconButton>
        )}
      </div>
      {picker && isPicking && <ModelPicker {...picker} />}
    </div>
  )
}

interface RowProps {
  view: OcrModelView
  isChosen: boolean
  onCheck: (on: boolean) => void
  onStop: () => void
  onChoose: () => void
}

function ModelRow({ view: { model, state, bytes, bytes_here }, isChosen, onCheck, onStop, onChoose }: RowProps) {
  const { t } = useTranslation()
  const { network, english, korean, seconds } = MEASURED[model]
  const name = t(`scans.models.${model}`)
  const comesWithTheApp = bytes === 0
  return (
    <tr className="[&>td]:px-3 [&>td]:py-2.5 [&>td]:text-right [&>td]:tabular-nums">
      <td>
        <Checkbox
          label={name}
          checked={state === "ready"}
          isPartial={state === "fetching"}
          disabled={comesWithTheApp || state === "fetching"}
          onChange={(e) => onCheck(e.target.checked)}
        />
      </td>
      <td className="text-left!">
        <div className="font-medium">{name}</div>
        <div className="text-label text-muted-foreground">{network}</div>
      </td>
      <td>{english} %</td>
      <td className={cn(korean === null && "text-muted-foreground")}>{korean === null ? t("scans.unknown") : `${korean} %`}</td>
      <td>{t("scans.seconds", { seconds })}</td>
      <td>
        {state === "fetching" ? (
          <span className="flex items-center justify-end gap-1">
            {Math.floor((100 * bytes_here) / bytes)} %
            <IconButton size="row" label={t("scans.stop")} onClick={onStop}>
              <X />
            </IconButton>
          </span>
        ) : comesWithTheApp ? (
          t("scans.included")
        ) : (
          megabytes(bytes)
        )}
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
    </tr>
  )
}
