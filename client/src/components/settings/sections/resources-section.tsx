import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Label } from "@/components/ui/label"
import { NumberField } from "@/components/ui/number-field"
import * as api from "@/lib/api"
import type { BackgroundState } from "@/lib/types"
import { useResources } from "@/lib/use-resources"
import type { DraftProps } from "../settings-draft"
import { MemoryChart } from "./memory-chart"

/** Nothing tells when the power is plugged in or out. */
const LOOK_EVERY_MS = 2000
const GIGABYTE = 1024 ** 3
const inGigabytes = (bytes: number) => Math.round((bytes / GIGABYTE) * 10) / 10

const statusOf = ({ is_saving_energy, is_saving_memory }: BackgroundState) => {
  if (is_saving_energy) return "resources.resting"
  return is_saving_memory ? "resources.waiting" : "resources.reading"
}

export function ResourcesSection({ draft, edit }: DraftProps) {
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
        <div className="space-y-1">
          <NumberField
            id="memory-limit"
            label={t("resources.limit")}
            unit="GB"
            step={0.5}
            value={inGigabytes(resources.limit)}
            onStore={(gigabytes) => void limit(Math.round(gigabytes * GIGABYTE))}
          />
          <p className="text-label text-muted-foreground">{t("resources.aboutLimit")}</p>
          {resources.limit !== resources.default_limit && (
            <Button variant="outline" size="sm" onClick={() => void limit(null)}>
              {t("resources.defaultLimit", { limit: inGigabytes(resources.default_limit) })}
            </Button>
          )}
        </div>
      )}
      {error !== null && <Failure error={error} />}
      {resources?.memory && <MemoryChart {...resources.memory} />}
      <div className="space-y-2">
        <div className="flex items-center gap-3">
          <Checkbox
            id="background-on-battery"
            label={t("resources.onBattery")}
            checked={draft.backgroundOnBattery}
            onChange={(e) => edit({ backgroundOnBattery: e.target.checked })}
          />
          <Label htmlFor="background-on-battery">{t("resources.onBattery")}</Label>
        </div>
        {state !== null && state.pages_left > 0 && (
          <p role="status" className="pt-2 text-label tabular-nums text-muted-foreground">
            {t(statusOf(state), { count: state.pages_left, what: state.kind && t(`resources.kinds.${state.kind}`) })}
          </p>
        )}
      </div>
    </>
  )
}
