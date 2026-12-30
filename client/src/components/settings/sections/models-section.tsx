import { useTranslation } from "react-i18next"
import { Button } from "@/components/ui/button"
import { useAppStore } from "@/stores/app-store"
import { Part } from "./part"
import { ScanModels, TaskModels } from "./scans-section"

/** The models on this computer. */
export function ModelsSection() {
  const { t } = useTranslation()
  const openSettings = useAppStore((s) => s.openSettings)
  return (
    <>
      <Part title={t("settings.parts.scans")}>
        <ScanModels />
      </Part>
      <Part title={t("settings.parts.otherModels")}>
        <div className="space-y-3">
          <TaskModels />
          <div className="flex items-center gap-3 rounded-md border py-1.5 pl-3 pr-1.5 text-body">
            <span className="flex-1 font-medium">{t("settings.models.translation")}</span>
            <Button variant="ghost" size="sm" onClick={() => openSettings("translation")}>
              {t("settings.models.toTranslation")}
            </Button>
          </div>
        </div>
      </Part>
    </>
  )
}
