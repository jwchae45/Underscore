import { useEffect } from "react"
import { useTranslation } from "react-i18next"
import { useAppStore } from "@/stores/app-store"
import { ModelTable } from "./model-table"
import { OwnModels } from "./own-models"
import { Part } from "./part"
import { FormulaModels, ScanModels } from "./scans-section"
import { TranslationModels } from "./translation-models"

/** What reads, searches and translates papers: the models on this computer, and services for translating. */
export function ModelsSection() {
  const { t } = useTranslation()
  const part = useAppStore((s) => s.settingsPart)
  useEffect(() => {
    if (part) document.getElementById(part)?.scrollIntoView({ block: "start" })
  }, [part])
  return (
    <>
      <Part id="translation" title={t("models.kinds.translation")}>
        <TranslationModels />
      </Part>
      <Part id="meanings" title={t("models.kinds.meanings")}>
        <ModelTable choice={t("models.use")}>
          <OwnModels purpose="meanings" />
        </ModelTable>
      </Part>
      <Part id="formulas" title={t("models.kinds.formulas")}>
        <FormulaModels />
      </Part>
      <Part id="scans" title={t("models.kinds.scans")}>
        <ScanModels />
      </Part>
    </>
  )
}
