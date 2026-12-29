import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import * as api from "@/lib/api"
import type { SemanticScholarUse } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { KeyField } from "./key-field"
import { Rows } from "./rows"

export function SemanticScholarSection() {
  const { t, i18n } = useTranslation()
  const keyStored = useAppStore((s) => s.keyStored)
  const keysStored = useAppStore((s) => s.keysStored)
  const [use, setUse] = useState<SemanticScholarUse | null>(null)

  useEffect(() => {
    // Without a library there is nothing to count.
    api.semanticScholarUse().then(setUse, () => setUse(null))
  }, [keysStored])

  return (
    <>
      <KeyField
        readStatus={api.semanticScholarKeyStatus}
        store={async (key) => {
          await api.setSemanticScholarKey(key)
          void keyStored()
        }}
        clear={api.clearSemanticScholarKey}
      />
      {use && (
        <Rows
          rows={[
            [t("settings.openalex.requests"), use.requests_today.toLocaleString(i18n.language)],
            [t("settings.semanticScholar.papers"), use.papers_asked.toLocaleString(i18n.language)],
          ]}
        />
      )}
    </>
  )
}
