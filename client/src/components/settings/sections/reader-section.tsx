import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Dropdown } from "@/components/ui/dropdown"
import { Label } from "@/components/ui/label"
import { NumberField } from "@/components/ui/number-field"
import * as api from "@/lib/api"
import type { InstalledFont } from "@/lib/types"
import type { DraftProps } from "../settings-draft"
import { InvertField } from "./interface-fields"
import { PaletteField } from "./palette-field"
import { Part } from "./part"
import { SwitchRow } from "./switch-row"

/** What the core takes. */
const NOTE_FONT = { min: 6, max: 18 }

/** How papers and what is written on them look. */
export function ReaderSection({ draft, edit }: DraftProps) {
  const { t } = useTranslation()
  const [fonts, setFonts] = useState<InstalledFont[]>([])

  useEffect(() => {
    void api.exportFonts().then(setFonts)
  }, [])

  return (
    <>
      <div className="space-y-2">
        <InvertField draft={draft} edit={edit} />
        <SwitchRow label={t("settings.interface.mainOnLeft")} isOn={draft.mainOnLeft} onChange={(mainOnLeft) => edit({ mainOnLeft })} />
      </div>
      <Part title={t("settings.palette.title")}>
        <PaletteField draft={draft} edit={edit} isNamed={false} />
      </Part>
      <Part title={t("settings.parts.notes")}>
        <NumberField
          id="note-font-size"
          label={t("settings.interface.noteFontSize")}
          unit="pt"
          step={1}
          value={draft.noteFontPt}
          onStore={(noteFontPt) => edit({ noteFontPt })}
          buttons={{ ...NOTE_FONT, less: t("reader.zoomOut"), more: t("reader.zoomIn") }}
        />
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
