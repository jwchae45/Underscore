import { useTranslation } from "react-i18next"
import { Button } from "@/components/ui/button"
import { useAppStore } from "@/stores/app-store"

export function DeveloperSection() {
  const { t } = useTranslation()
  const closeSettings = useAppStore((s) => s.closeSettings)
  const openSetup = useAppStore((s) => s.openSetup)
  return (
    <Button
      variant="outline"
      onClick={() => {
        closeSettings()
        openSetup("folder")
      }}
    >
      {t("settings.developer.showSetup")}
    </Button>
  )
}
