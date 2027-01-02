import { useTranslation } from "react-i18next"
import { FolderPicker } from "@/components/storage/folder-picker"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import { useAppStore } from "@/stores/app-store"

interface Props {
  onMoving: (isMoving: boolean) => void
  /** False where a title above says it already. */
  isNamed?: boolean
}

export function PapersFolderSection({ onMoving, isNamed = true }: Props) {
  const { t } = useTranslation()
  const location = useAppStore((s) => s.location)
  const refreshLocation = useAppStore((s) => s.refreshLocation)
  const closeProject = useAppStore((s) => s.closeProject)
  const closeSettings = useAppStore((s) => s.closeSettings)

  async function move(path: string) {
    onMoving(true)
    try {
      await api.choosePapersFolder(path)
      closeProject()
      closeSettings()
    } finally {
      onMoving(false)
      await refreshLocation()
    }
  }

  return (
    <>
      <div className="space-y-2">
        {isNamed && <Label>{t("settings.general.currentFolder")}</Label>}
        <p className="break-all rounded-lg border bg-muted/40 px-3 py-2 text-body">
          {location?.state === "ready" && location.papers_dir}
        </p>
      </div>
      <FolderPicker
        pickLabel={t("settings.general.chooseAnother")}
        useLabel={t("settings.general.moveHere")}
        onUse={move}
      />
    </>
  )
}
