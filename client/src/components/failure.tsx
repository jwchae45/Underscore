import { useTranslation } from "react-i18next"
import { errorCode, errorMessage } from "@/lib/api"
import { useAppStore, type SettingsSection } from "@/stores/app-store"
import { cn } from "@/lib/utils"

interface Props {
  error: unknown
  /** Where the key is entered that the error is about, if it is about one. */
  keySection?: SettingsSection
  className?: string
}

const ABOUT_A_KEY = ["credential", "no_key", "no_service_key", "key_rejected"]

export function Failure({ error, keySection = "openalex", className }: Props) {
  const { t } = useTranslation()
  const openSettings = useAppStore((s) => s.openSettings)
  const code = errorCode(error)
  return (
    <p className={cn("break-words text-destructive", className)}>
      {errorMessage(error)}
      {code !== null && ABOUT_A_KEY.includes(code) && (
        <button type="button" onClick={() => openSettings(keySection)} className="ml-1 underline underline-offset-2">
          {t("common.openSettings")}
        </button>
      )}
    </p>
  )
}
