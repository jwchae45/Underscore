import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import * as api from "@/lib/api"
import type { KeyStatus } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { Rows } from "./rows"

const SITE = "https://github.com/jwchae45/Underscore"

export function AboutSection() {
  const { t } = useTranslation()
  const info = useAppStore((s) => s.info)
  const location = useAppStore((s) => s.location)
  const [openalex, setOpenalex] = useState<KeyStatus | null>(null)
  const [semanticScholar, setSemanticScholar] = useState<KeyStatus | null>(null)

  useEffect(() => {
    void api.openalexKeyStatus().then(setOpenalex)
    void api.semanticScholarKeyStatus().then(setSemanticScholar)
  }, [])

  function keyState(status: KeyStatus | null): string {
    if (!status) return ""
    if (status.fault) return t("keys.fault")
    return t(status.configured ? "keys.stored" : "keys.missing")
  }

  return (
    <>
      <Rows
        rows={[
          [t("settings.about.version"), info?.version ?? ""],
          [t("settings.about.platform"), info?.platform ?? ""],
          [t("settings.categories.general"), location?.state === "ready" ? location.papers_dir : ""],
          ["OpenAlex", keyState(openalex)],
          ["Semantic Scholar", keyState(semanticScholar)],
        ]}
      />
      <div className="space-y-2 text-label text-muted-foreground">
        <button
          type="button"
          onClick={() => void openUrl(SITE)}
          className="underline underline-offset-2 hover:text-foreground"
        >
          {new URL(SITE).host}
        </button>
        <p>{t("settings.about.credits")}</p>
      </div>
    </>
  )
}
