import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { ZoomInIcon, ZoomOutIcon } from "@/lib/icons"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Dropdown } from "@/components/ui/dropdown"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Segmented } from "@/components/ui/segmented"
import { setLanguage } from "@/i18n"
import { LOCALES } from "@/i18n/locales"
import * as api from "@/lib/api"
import { isImeComposing } from "@/lib/keyboard"
import { applyTheme, type AppTheme } from "@/lib/theme"
import type { InstalledFont } from "@/lib/types"
import { MAX_ZOOM_LEVEL, MIN_ZOOM_LEVEL, ZOOM_STEP, clampZoomLevel, roundZoomLevel } from "@/stores/zoom-store"
import type { DraftProps } from "../settings-draft"

const NOTE_FONT_SIZES = [6, 7, 8, 9, 10, 11, 12, 14, 16, 18]
const THEMES: AppTheme[] = ["light", "dark", "system"]

export function InterfaceSection({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  const [fonts, setFonts] = useState<InstalledFont[]>([])

  useEffect(() => {
    void api.exportFonts().then(setFonts)
  }, [])

  return (
    <>
      <LanguageField />
      <ThemeField draft={draft} edit={edit} />
      <ZoomField draft={draft} edit={edit} />
      <InvertField draft={draft} edit={edit} />
      <div className="flex items-center gap-3">
        <Checkbox
          id="main-on-left"
          label={t("settings.interface.mainOnLeft")}
          checked={draft.mainOnLeft}
          onChange={(e) => edit({ mainOnLeft: e.target.checked })}
        />
        <Label htmlFor="main-on-left">{t("settings.interface.mainOnLeft")}</Label>
      </div>
      <div className="space-y-2">
        <Label>{t("settings.interface.noteFontSize")}</Label>
        <Dropdown
          label={t("settings.interface.noteFontSize")}
          className="h-target w-32 justify-between"
          sections={[
            NOTE_FONT_SIZES.map((size) => ({
              label: `${size} pt`,
              isChosen: size === draft.noteFontPt,
              run: () => edit({ noteFontPt: size }),
            })),
          ]}
        >
          {draft.noteFontPt} pt
        </Dropdown>
      </div>
      <div className="space-y-2">
        <Label>{t("settings.interface.exportFont")}</Label>
        <Dropdown
          label={t("settings.interface.exportFont")}
          className="h-target w-full justify-between"
          sections={[
            [{ id: "", name: t("settings.interface.exportFontDefault") }, ...fonts].map((font) => ({
              label: font.name,
              isChosen: font.id === draft.exportFont,
              run: () => edit({ exportFont: font.id }),
            })),
          ]}
        >
          {fonts.find((font) => font.id === draft.exportFont)?.name ?? t("settings.interface.exportFontDefault")}
        </Dropdown>
      </div>
    </>
  )
}

export function LanguageField() {
  const { t, i18n } = useTranslation()
  return (
    <div className="space-y-2">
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

export function ThemeField({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  return (
    <div className="space-y-2">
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

export function ZoomField({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  return (
    <div className="space-y-2">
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
