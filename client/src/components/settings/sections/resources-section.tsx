import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Checkbox } from "@/components/ui/checkbox"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { BackgroundState, Performance } from "@/lib/types"
import { inUnits, useResources } from "@/lib/use-resources"
import type { DraftProps } from "../settings-draft"

/** Nothing tells when the power is plugged in or out. */
const LOOK_EVERY_MS = 2000
const PERFORMANCES: Performance[] = ["saving_memory", "fast"]

const statusOf = ({ pages_left, is_saving_energy, is_saving_memory }: BackgroundState) => {
  if (pages_left === 0) return "resources.done"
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

  async function choose(performance: Performance) {
    setError(null)
    try {
      await api.performanceChoose(performance)
      await look()
    } catch (err) {
      setError(err)
    }
  }

  return (
    <>
      {resources && (
        <div role="radiogroup" aria-label={t("resources.performance")} className="divide-y rounded-md border text-body">
          {PERFORMANCES.map((performance) => (
            <label key={performance} className="flex cursor-pointer items-center gap-3 px-3 py-2.5">
              <input
                type="radio"
                name="performance"
                checked={resources.performance === performance}
                onChange={() => void choose(performance)}
                className="size-4.5 shrink-0 accent-foreground"
              />
              <span className="min-w-0 flex-1">
                <span className="block font-medium">{t(`resources.${performance}`)}</span>
                <span className="block text-label text-muted-foreground">{t(`resources.about.${performance}`)}</span>
              </span>
            </label>
          ))}
        </div>
      )}
      {error !== null && <Failure error={error} />}
      {resources?.memory && (
        <p className="text-body tabular-nums">
          {t("resources.memory", { now: inUnits(resources.memory.now), peak: inUnits(resources.memory.peak) })}
        </p>
      )}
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
        {state && (
          <p role="status" className="pt-2 text-label tabular-nums text-muted-foreground">
            {t(statusOf(state), { count: state.pages_left })}
          </p>
        )}
      </div>
    </>
  )
}
