import * as api from "@/lib/api"
import { useAppStore } from "@/stores/app-store"
import { KeyField } from "./key-field"

export function SemanticScholarSection() {
  const keyStored = useAppStore((s) => s.keyStored)
  return (
    <KeyField
      readStatus={api.semanticScholarKeyStatus}
      store={async (key) => {
        await api.setSemanticScholarKey(key)
        void keyStored()
      }}
      clear={api.clearSemanticScholarKey}
    />
  )
}
