import { useTranslation } from "react-i18next"
import { AlertTriangle, Loader2 } from "lucide-react"
import { useReaderStore } from "@/stores/reader-store"

/** Why a list that is read from the PDF has nothing yet, or never will. */
export function ExtractionNotice() {
  const { t } = useTranslation()
  const isReading = useReaderStore((s) => s.paper?.extraction === null)
  const error = useReaderStore((s) => s.paper?.extraction?.error)
  if (isReading) {
    return (
      <p className="flex items-center gap-2 px-4 py-2 text-body text-muted-foreground">
        <Loader2 className="size-icon shrink-0 animate-spin" />
        {t("extraction.reading")}
      </p>
    )
  }
  if (!error) return null
  return (
    <p className="flex items-start gap-2 px-4 py-2 text-body text-muted-foreground">
      <AlertTriangle className="size-icon shrink-0 text-amber-500" />
      <span>{t("extraction.failed", { error })}</span>
    </p>
  )
}
