import { useTranslation } from "react-i18next"
import { Button } from "@/components/ui/button"
import { Label } from "@/components/ui/label"
import { COLOR_IDS } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import type { DraftProps } from "../settings-draft"

export function PaletteSection({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  const defaults = useAppStore((s) => s.info?.defaults)
  return (
    <>
      <div className="space-y-3">
        {COLOR_IDS.map((id, index) => (
          <div key={id} className="flex items-center gap-3">
            <Label htmlFor={`palette-${id}`} className="w-16">
              {t("tools.color", { n: index + 1 })}
            </Label>
            <input
              id={`palette-${id}`}
              type="color"
              value={draft.palette[id]}
              onChange={(e) => edit({ palette: { ...draft.palette, [id]: e.target.value.toUpperCase() } })}
              className="h-target w-14 cursor-pointer rounded border bg-transparent p-0.5"
            />
            <code className="text-label text-muted-foreground">{draft.palette[id]}</code>
          </div>
        ))}
      </div>
      <Button variant="outline" size="sm" onClick={() => defaults && edit({ palette: defaults.palette })}>
        {t("settings.palette.reset")}
      </Button>
    </>
  )
}
