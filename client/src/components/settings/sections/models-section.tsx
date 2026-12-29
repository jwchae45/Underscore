import { useTranslation } from "react-i18next"
import { Button } from "@/components/ui/button"
import { useAppStore } from "@/stores/app-store"
import type { DraftProps } from "../settings-draft"
import { Part } from "./part"
import { ResourcesSection } from "./resources-section"
import { ScansSection } from "./scans-section"

/** The models on this computer, and what they may take of it. */
export function ModelsSection(props: DraftProps) {
  const { t } = useTranslation()
  const openSettings = useAppStore((s) => s.openSettings)
  return (
    <>
      <ScansSection />
      <div className="flex items-center gap-3 rounded-md border py-1.5 pl-3 pr-1.5 text-body">
        <span className="flex-1 font-medium">{t("settings.models.translation")}</span>
        <Button variant="ghost" size="sm" onClick={() => openSettings("translation")}>
          {t("settings.models.toTranslation")}
        </Button>
      </div>
      <Part title={t("settings.parts.resources")}>
        <ResourcesSection {...props} />
      </Part>
    </>
  )
}
