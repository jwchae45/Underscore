import { useTranslation } from "react-i18next"
import { Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { useTranslationStore } from "@/stores/translation-store"
import { EmptyWidget, ROW, WidgetFrame } from "./widget-frame"

/** What each word of the selected text means there. */
export function TranslationWidget() {
  const { t } = useTranslation()
  const { isOn, isLoading, isWriting, terms, paperKey, error } = useTranslationStore()
  return (
    <WidgetFrame widget="translation" actions={(isLoading || isWriting) && <Loader2 className="mr-2 size-icon animate-spin text-muted-foreground" />}>
      {error !== null && <Failure error={error} className="px-4 py-2" />}
      {error === null && terms.length === 0 && !isWriting && (
        <EmptyWidget>{t(isLoading ? "translation.loading" : !isOn ? "translation.off" : paperKey ? "translation.noTerms" : "translation.select")}</EmptyWidget>
      )}
      <dl className="select-text">
        {terms.map(({ at, english, korean }) => (
          <div key={at} className={ROW}>
            <div className="flex gap-4 py-2.5 text-body">
              <dt className="w-2/5 shrink-0 break-words font-medium">{english}</dt>
              <dd className="min-w-0 flex-1 break-words">{korean}</dd>
            </div>
          </div>
        ))}
      </dl>
    </WidgetFrame>
  )
}
