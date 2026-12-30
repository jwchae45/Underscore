import { useTranslation } from "react-i18next"
import type { DraftProps } from "../settings-draft"
import { AboutSection } from "./about-section"
import { LanguageField, ThemeField, ZoomField } from "./interface-fields"
import { Part } from "./part"

export function GeneralSection(props: DraftProps) {
  const { t } = useTranslation()
  return (
    <>
      <div className="space-y-3">
        <LanguageField isBeside />
        <ThemeField {...props} isBeside />
        <ZoomField {...props} isBeside />
      </div>
      <Part title={t("settings.parts.about")}>
        <AboutSection />
      </Part>
    </>
  )
}
