import { useEffect, useId, useState } from "react"
import { useTranslation } from "react-i18next"
import { Checkbox } from "@/components/ui/checkbox"
import { Dropdown } from "@/components/ui/dropdown"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { Gpu, OcrChoice } from "@/lib/types"
import { cn } from "@/lib/utils"
import { SwitchRow } from "./switch-row"

const isSame = (a: Gpu | null, b: Gpu) => a?.index === b.index && a.name === b.name

interface Props {
  onError: (error: unknown) => void
  /** Told what scans are read on, empty for the processor. */
  onDevice?: (device: string) => void
  isCheckbox?: boolean
}

/** Off until the user turns it on, as another program may need the GPU. */
export function GpuField({ onError, onDevice, isCheckbox = false }: Props) {
  const { t } = useTranslation()
  const id = useId()
  const [choice, setChoice] = useState<OcrChoice | null>(null)
  const [gpus, setGpus] = useState<Gpu[]>([])

  useEffect(() => void api.ocrChoice().then(setChoice, onError), [onError])
  // One whose library does not load cannot be used either.
  useEffect(() => void api.ocrGpus().then(setGpus, () => {}), [])
  const gpu = choice?.gpu
  const device = choice && (gpu ? `${gpu.index} ${gpu.name}` : "")
  useEffect(() => {
    if (device !== null) onDevice?.(device)
  }, [device, onDevice])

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

  if (!choice) return null
  const isOn = choice.gpu !== null
  const field = {
    label: t("scans.gpu"),
    isOn,
    isDisabled: !isOn && gpus.length === 0,
    onChange: (on: boolean) => void choose(on ? gpus[0] : null),
    value:
      gpus.length > 1 ? (
        <Dropdown
          label={t("scans.gpu")}
          className="h-target min-w-0 max-w-80 justify-between"
          sections={[gpus.map((gpu) => ({ label: gpu.name, isChosen: isSame(choice.gpu, gpu), run: () => void choose(gpu) }))]}
        >
          {choice.gpu?.name ?? ""}
        </Dropdown>
      ) : (
        <span className="truncate text-muted-foreground">{choice.gpu?.name}</span>
      ),
  }
  if (!isCheckbox) return <SwitchRow {...field} />
  return (
    <div className="flex min-h-target items-center gap-2 text-body">
      <Checkbox
        id={id}
        label={field.label}
        checked={isOn}
        disabled={field.isDisabled}
        onChange={(e) => field.onChange(e.target.checked)}
        className={cn(field.isDisabled && "pointer-events-none opacity-50")}
      />
      <Label htmlFor={id} className={cn(field.isDisabled && "opacity-50")}>
        {field.label}
      </Label>
      {isOn && <div className="ml-auto flex min-w-0">{field.value}</div>}
    </div>
  )
}
