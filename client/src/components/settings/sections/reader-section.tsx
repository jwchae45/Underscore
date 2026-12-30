import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Checkbox } from "@/components/ui/checkbox"
import { Dropdown } from "@/components/ui/dropdown"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { InstalledFont } from "@/lib/types"
import type { DraftProps } from "../settings-draft"
import { InvertField } from "./interface-fields"
import { PaletteField } from "./palette-field"
import { Part } from "./part"

const NOTE_FONT_SIZES = [6, 7, 8, 9, 10, 11, 12, 14, 16, 18]

/** How papers and what is written on them look. */
export function ReaderSection({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  const [fonts, setFonts] = useState<InstalledFont[]>([])

  useEffect(() => {
    void api.exportFonts().then(setFonts)
  }, [])

  return (
    <>
      <Part title={t("settings.parts.view")}>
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
      </Part>
      <Part title={t("settings.palette.title")}>
        <PaletteField draft={draft} edit={edit} isNamed={false} />
      </Part>
      <Part title={t("settings.parts.notes")}>
        <div className="flex min-h-target items-center justify-between gap-4">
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
        <div className="flex min-h-target items-center justify-between gap-4">
          <Label>{t("settings.interface.exportFont")}</Label>
          <Dropdown
            label={t("settings.interface.exportFont")}
            className="h-target w-72 min-w-0 justify-between"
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
      </Part>
    </>
  )
}
