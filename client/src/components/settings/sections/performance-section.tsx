import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Label } from "@/components/ui/label"
import { NumberField } from "@/components/ui/number-field"
import * as api from "@/lib/api"
import type { BackgroundState } from "@/lib/types"
import { useResources } from "@/lib/use-resources"
import type { DraftProps } from "../settings-draft"
import { GpuField } from "./gpu-field"
import { MemoryChart } from "./memory-chart"
import { SwitchRow } from "./switch-row"

/** Nothing tells when the power is plugged in or out. */
const LOOK_EVERY_MS = 2000
const GIGABYTE = 1024 ** 3
const inGigabytes = (bytes: number) => Math.round((bytes / GIGABYTE) * 10) / 10

const statusOf = ({ is_saving_energy, is_saving_memory }: BackgroundState) => {
  if (is_saving_energy) return "resources.resting"
  return is_saving_memory ? "resources.waiting" : "resources.reading"
}

/** What the app may take of this computer. */
export function PerformanceSection({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  const [state, setState] = useState<BackgroundState | null>(null)
  const { resources, look } = useResources()
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    let isCurrent = true
    const look = () => void api.backgroundState().then((now) => isCurrent && setState(now), () => {})
    look()
    const timer = setInterval(look, LOOK_EVERY_MS)
    return () => {
      isCurrent = false
      clearInterval(timer)
    }
  }, [])

  async function limit(bytes: number | null) {
    setError(null)
    try {
      await api.memoryLimit(bytes)
      await look()
    } catch (err) {
      setError(err)
    }
  }

  return (
    <>
      {resources && (
        <div className="flex min-h-target items-center gap-3">
          <Label htmlFor="memory-limit" className="flex-1">
            {t("resources.limit")}
          </Label>
          {resources.limit !== resources.default_limit && (
            <Button variant="ghost" size="sm" onClick={() => void limit(null)}>
              {t("resources.defaultLimit")}
            </Button>
          )}
          <NumberField
            id="memory-limit"
            label={t("resources.limit")}
            unit="GB"
            step={0.5}
            isNamed={false}
            value={inGigabytes(resources.limit)}
            onStore={(gigabytes) => void limit(Math.round(gigabytes * GIGABYTE))}
          />
        </div>
      )}
      {error !== null && <Failure error={error} />}
      <div className="space-y-2">
        <GpuField onError={setError} />
        <SwitchRow label={t("resources.onBattery")} isOn={draft.backgroundOnBattery} onChange={(backgroundOnBattery) => edit({ backgroundOnBattery })} />
        {state !== null && state.pages_left > 0 && (
          <p role="status" className="pt-2 text-label tabular-nums text-muted-foreground">
            {t(statusOf(state), { count: state.pages_left, what: state.kind && t(`resources.kinds.${state.kind}`) })}
          </p>
        )}
      </div>
      {resources?.memory && <MemoryChart {...resources.memory} />}
    </>
  )
}
