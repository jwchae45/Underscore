import { useTranslation } from "react-i18next"
import { errorCode, errorMessage } from "@/lib/api"
import { newApi } from "@/lib/apis"
import type { ApiKind } from "@/lib/types"
import { useAppStore, type SettingsSection } from "@/stores/app-store"
import { cn } from "@/lib/utils"

interface Props {
  error: unknown
  /** Where the key is entered that the error is about, if it is about one. */
  keySection?: SettingsSection
  /** The service whose key it is, where the error does not say it. */
  provider?: ApiKind
  className?: string
}

const ABOUT_A_KEY = ["credential", "no_key", "no_service_key", "key_rejected"]

export function Failure({ error, keySection = "apis", provider, className }: Props) {
  const { t } = useTranslation()
  const openSettings = useAppStore((s) => s.openSettings)
  const code = errorCode(error)
  const keyOf = code === "no_key" ? "openalex" : provider
  return (
    <p className={cn("break-words text-destructive", className)}>
      {errorMessage(error)}
      {code !== null && ABOUT_A_KEY.includes(code) && (
        <button type="button" onClick={() => openSettings(keySection, keyOf === undefined ? undefined : newApi(keyOf))} className="ml-1 underline underline-offset-2">
          {t("common.openSettings")}
        </button>
      )}
    </p>
  )
}
