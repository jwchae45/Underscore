import { useCallback, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Checkbox } from "@/components/ui/checkbox"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { Gpu, OcrChoice, OcrModel, Presence } from "@/lib/types"
import { ModelActions } from "./model-actions"
import { ModelTable, ModelTableRow, sizeOf } from "./model-table"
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
      <ModelTable columns={[t("scans.english"), t("scans.korean"), t("scans.perPage")]} choice={t("scans.default")}>
        {models.map((view) => {
          const { model, state, size, bytes } = view
          const { network, english, korean, seconds } = MEASURED[model]
          const comesWithTheApp = bytes === 0
          return (
            <ModelTableRow
              key={model}
              name={t(`scans.models.${model}`)}
              details={[network]}
              ready={state === "ready" ? t("translator.installed") : undefined}
              cells={[`${english} %`, korean === null ? <span className="text-muted-foreground">{t("scans.unknown")}</span> : `${korean} %`, t("scans.seconds", { seconds })]}
              size={sizeOf(view, size)}
              choice={{
                group: "ocr-model",
                label: t("scans.default"),
                isChosen: choice?.model === model,
                isDisabled: state !== "ready",
                onChoose: () => choice && void run(() => api.ocrChoose({ ...choice, model })),
              }}
              actions={
                !comesWithTheApp && (
                  <ModelActions
                    state={state}
                    onFetch={() => void run(() => api.ocrFetch(model))}
                    onStop={() => void run(() => api.ocrStopFetching(model))}
                    onRemove={() => void run(() => api.ocrRemove(model))}
                  />
                )
              }
            />
          )
        })}
      </ModelTable>
      {choice && <GpuField chosen={choice.gpu} onChoose={(gpu) => void run(() => api.ocrChoose({ ...choice, gpu }))} onError={setError} />}
      {error !== null && <Failure error={error} className="text-body" />}
    </div>
  )
}

/** How the formula model is fetched, wherever it is shown. */
function useFormulaModel() {
  const model = useAppStore((s) => s.formulaModel)
  const look = useAppStore((s) => s.refreshFormulaModel)
  const { error, run } = useFetching(look, model?.state === "fetching")
  const actions = {
    onFetch: () => void run(api.formulaFetch),
    onStop: () => void run(api.formulaStopFetching),
    onRemove: () => void run(api.formulaRemove),
  }
  return { model, error, actions }
}

export function FormulaModels() {
  const { t } = useTranslation()
  const { model, error, actions } = useFormulaModel()
  return (
    <div className="space-y-3">
      <ModelTable>
        {model && (
          <ModelTableRow
            name="screen2tex-student-104m"
            details={["PP-DocLayoutV4", t("scans.formulasLicense")]}
            ready={model.state === "ready" ? t("translator.installed") : undefined}
            size={sizeOf(model)}
            actions={<ModelActions state={model.state} {...actions} />}
          />
        )}
      </ModelTable>
      {error !== null && <Failure error={error} className="text-body" />}
    </div>
  )
}

/** With what it is good for, for somebody who has not heard of it. */
export function FormulaModel() {
  const { t } = useTranslation()
  const { model, error, actions } = useFormulaModel()
  return (
    <>
      {model && <FetchedModel name={t("scans.formulas")} details={[t("setup.about.formulas"), t("scans.formulasLicense")]} model={model} {...actions} />}
      {error !== null && <Failure error={error} className="text-body" />}
    </>
  )
}

/** As the one of the formulas, for the search by meaning. */
export function MeaningModel() {
  const { t } = useTranslation()
  const model = useAppStore((s) => s.meaningModel)
  const look = useAppStore((s) => s.refreshMeaningModel)
  const { error, run } = useFetching(look, model?.state === "fetching")
  return (
    <>
      {model && (
        <FetchedModel
          name={t("scans.meaning")}
          details={[t("setup.about.meaning")]}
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
}

/** A model that is introduced where its task is met first. */
export function FetchedModel({ name, details, model, ...actions }: FetchedModelProps) {
  const { t } = useTranslation()
  return (
    <div className="flex items-center gap-3 rounded-md border px-3 py-2.5 text-body">
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-1.5 font-medium">
          {name}
          {model.state === "ready" && <ReadyMark label={t("translator.installed")} />}
        </p>
        {details.map((detail) => (
          <p key={detail} className="text-label text-muted-foreground">
            {detail}
          </p>
        ))}
      </div>
      <span className="tabular-nums">{sizeOf(model)}</span>
      <ModelActions state={model.state} {...actions} />
    </div>
  )
}
