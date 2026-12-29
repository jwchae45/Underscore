import { useTranslation } from "react-i18next"
import type { DraftProps } from "../settings-draft"
import { AboutSection } from "./about-section"
import { LanguageField, ThemeField, ZoomField } from "./interface-fields"
import { Part } from "./part"

export function GeneralSection(props: DraftProps) {
  const { t } = useTranslation()
  return (
    <>
      <LanguageField />
      <ThemeField {...props} />
      <ZoomField {...props} />
      <Part title={t("settings.parts.about")}>
        <AboutSection />
      </Part>
    </>
  )
}
