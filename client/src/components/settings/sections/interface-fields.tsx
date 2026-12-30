import { useState } from "react"
import { useTranslation } from "react-i18next"
import { ZoomInIcon, ZoomOutIcon } from "@/lib/icons"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Segmented } from "@/components/ui/segmented"
import { setLanguage } from "@/i18n"
import { LOCALES } from "@/i18n/locales"
import { isImeComposing } from "@/lib/keyboard"
import { applyTheme, type AppTheme } from "@/lib/theme"
import { MAX_ZOOM_LEVEL, MIN_ZOOM_LEVEL, ZOOM_STEP, clampZoomLevel, roundZoomLevel } from "@/stores/zoom-store"
import type { DraftProps } from "../settings-draft"

/** `isBeside` puts the name before a short control, as in a list of settings, and not above it. */
interface Placed {
  isBeside?: boolean
}
const placed = (isBeside = false) => (isBeside ? "flex min-h-target items-center justify-between gap-4" : "space-y-2")

const THEMES: AppTheme[] = ["light", "dark", "system"]

export function LanguageField({ isBeside }: Placed) {
  const { t, i18n } = useTranslation()
  return (
    <div className={placed(isBeside)}>
      <Label>{t("settings.interface.language")}</Label>
      <Segmented
        label={t("settings.interface.language")}
        className="w-fit [&>button]:px-4"
        options={LOCALES.map((locale) => ({ value: locale.code, label: locale.label }))}
        value={i18n.language}
        onChange={setLanguage}
      />
    </div>
  )
}

export function ThemeField({ draft, edit, isBeside }: DraftProps & Placed) {
  const { t } = useTranslation()
  return (
    <div className={placed(isBeside)}>
      <Label>{t("settings.interface.theme")}</Label>
      <Segmented
        label={t("settings.interface.theme")}
        className="w-fit [&>button]:px-4"
        options={THEMES.map((theme) => ({ value: theme, label: t(`settings.interface.themes.${theme}`) }))}
        value={draft.theme}
        onChange={(theme) => {
          applyTheme(theme)
          edit({ theme })
        }}
      />
    </div>
  )
}

export function ZoomField({ draft, edit, isBeside }: DraftProps & Placed) {
  const { t } = useTranslation()
  return (
    <div className={placed(isBeside)}>
      <Label htmlFor="interface-zoom">{t("settings.interface.zoom")}</Label>
      <ZoomInput level={draft.zoomLevel} onChange={(zoomLevel) => edit({ zoomLevel })} />
    </div>
  )
}

export function InvertField({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  return (
    <div className="flex items-center gap-3">
      <Checkbox
        id="paper-inverted"
        label={t("reader.invert")}
        checked={draft.paperInverted}
        onChange={(e) => edit({ paperInverted: e.target.checked })}
      />
      <Label htmlFor="paper-inverted">{t("reader.invert")}</Label>
    </div>
  )
}

/** Percents, with or without the sign, as the nearest level allowed. Null when they are no number above 0. */
function typedLevel(typed: string): number | null {
  const percents = Number(typed.trim().replace(/%$/, ""))
  return percents > 0 ? roundZoomLevel(clampZoomLevel(percents / 100)) : null
}

function ZoomInput({ level, onChange }: { level: number; onChange: (level: number) => void }) {
  const { t } = useTranslation()
  const [typed, setTyped] = useState<string | null>(null)

  function commit() {
    if (typed === null) return
    setTyped(null)
    const next = typedLevel(typed)
    if (next !== null && next !== level) onChange(next)
  }

  const stepBy = (change: number) => onChange(roundZoomLevel(clampZoomLevel(level + change)))

  return (
    <div className="flex items-center gap-2">
      <Button
        variant="outline"
        size="icon"
        onClick={() => stepBy(-ZOOM_STEP)}
        disabled={level <= MIN_ZOOM_LEVEL}
        title={t("reader.zoomOut")}
        aria-label={t("reader.zoomOut")}
      >
        <ZoomOutIcon />
      </Button>
      <Input
        id="interface-zoom"
        inputMode="numeric"
        value={typed ?? `${Math.round(level * 100)}%`}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !isImeComposing(e)) commit()
        }}
        className="w-20 text-center tabular-nums"
      />
      <Button
        variant="outline"
        size="icon"
        onClick={() => stepBy(ZOOM_STEP)}
        disabled={level >= MAX_ZOOM_LEVEL}
        title={t("reader.zoomIn")}
        aria-label={t("reader.zoomIn")}
      >
        <ZoomInIcon />
      </Button>
    </div>
  )
}
