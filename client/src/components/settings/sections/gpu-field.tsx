import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Dropdown } from "@/components/ui/dropdown"
import * as api from "@/lib/api"
import type { Gpu, OcrChoice } from "@/lib/types"
import { SwitchRow } from "./switch-row"

const isSame = (a: Gpu | null, b: Gpu) => a?.index === b.index && a.name === b.name

/** Off until the user turns it on, as another program may need the GPU. Not even their names are asked for before. */
export function GpuField({ onError }: { onError: (error: unknown) => void }) {
  const { t } = useTranslation()
  const [choice, setChoice] = useState<OcrChoice | null>(null)
  const [isOn, setOn] = useState(false)
  const [gpus, setGpus] = useState<Gpu[] | null>(null)

  useEffect(() => {
    api.ocrChoice().then((stored) => {
      setChoice(stored)
      setOn(stored.gpu !== null)
    }, onError)
  }, [onError])

  async function choose(gpu: Gpu | null) {
    try {
      // The model may have been changed on another screen of the settings.
      const next = { ...(await api.ocrChoice()), gpu }
      await api.ocrChoose(next)
      setChoice(next)
    } catch (error) {
      onError(error)
    }
  }

  useEffect(() => {
    if (!isOn || !choice || gpus) return
    api.ocrGpus().then((found) => {
      setGpus(found)
      // With one there is nothing to choose.
      if (found.length === 1 && !choice.gpu) void choose(found[0])
    }, onError)
  }, [isOn, choice, gpus, onError])

  function turn(on: boolean) {
    setOn(on)
    if (!on && choice?.gpu) void choose(null)
  }

  if (!choice) return null
  return (
    <SwitchRow
      label={t("scans.gpu")}
      isOn={isOn}
      onChange={turn}
      value={
        gpus && gpus.length > 1 ? (
          <Dropdown
            label={t("scans.gpu")}
            className="h-target min-w-0 max-w-80 justify-between"
            sections={[gpus.map((gpu) => ({ label: gpu.name, isChosen: isSame(choice.gpu, gpu), run: () => void choose(gpu) }))]}
          >
            {choice.gpu?.name ?? ""}
          </Dropdown>
        ) : (
          <span className="truncate text-muted-foreground">{gpus?.length === 0 ? t("scans.noGpu") : gpus?.[0].name}</span>
        )
      }
    />
  )
}
