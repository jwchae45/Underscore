import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Checkbox } from "@/components/ui/checkbox"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { BackgroundState } from "@/lib/types"
import type { DraftProps } from "../settings-draft"

/** Nothing tells when the power is plugged in or out. */
const LOOK_EVERY_MS = 2000

export function EnergySection({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  const [state, setState] = useState<BackgroundState | null>(null)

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

  const pages = state?.pages_left ?? 0
  return (
    <div className="space-y-2">
      <div className="flex items-center gap-3">
        <Checkbox
          id="background-on-battery"
          label={t("energy.onBattery")}
          checked={draft.backgroundOnBattery}
          onChange={(e) => edit({ backgroundOnBattery: e.target.checked })}
        />
        <Label htmlFor="background-on-battery">{t("energy.onBattery")}</Label>
      </div>
      {state && (
        <p role="status" className="pt-2 text-label tabular-nums text-muted-foreground">
          {pages === 0 ? t("energy.done") : t(state.is_saving_energy ? "energy.resting" : "energy.reading", { count: pages })}
        </p>
      )}
    </div>
  )
}
