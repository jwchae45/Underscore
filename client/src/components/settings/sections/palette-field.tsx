import { useTranslation } from "react-i18next"
import { Button } from "@/components/ui/button"
import { Label } from "@/components/ui/label"
import { COLOR_IDS } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import type { DraftProps } from "../settings-draft"

/** `isNamed` is off where a heading says already what it is. */
export function PaletteField({ draft, edit, isNamed = true }: DraftProps & { isNamed?: boolean }) {
  const { t } = useTranslation()
  const defaults = useAppStore((s) => s.info?.defaults)
  return (
    <div className="space-y-2">
      {isNamed && <Label>{t("settings.palette.title")}</Label>}
      <div className="flex flex-wrap items-start gap-3">
        {COLOR_IDS.map((id, index) => (
          <label key={id} className="flex flex-col items-center gap-1">
            <input
              type="color"
              aria-label={t("tools.color", { n: index + 1 })}
              value={draft.palette[id]}
              onChange={(e) => edit({ palette: { ...draft.palette, [id]: e.target.value.toUpperCase() } })}
              className="h-target w-16 cursor-pointer rounded border bg-transparent p-0.5"
            />
            <code className="text-label text-muted-foreground">{draft.palette[id]}</code>
          </label>
        ))}
        <Button variant="outline" size="sm" className="ml-auto" onClick={() => defaults && edit({ palette: defaults.palette })}>
          {t("settings.palette.reset")}
        </Button>
      </div>
    </div>
  )
}
