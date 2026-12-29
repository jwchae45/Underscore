import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import * as api from "@/lib/api"
import type { KeyStatus } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { isPending, useAddingStore } from "@/stores/adding-store"
import { useUpdateStore } from "@/stores/update-store"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { UpdateIcon } from "@/lib/icons"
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
      <UpdateRow />
      <div className="space-y-2 text-label text-muted-foreground">
        <button
          type="button"
          onClick={() => void openUrl(SITE)}
          className="underline underline-offset-2 hover:text-foreground"
        >
          {SITE.replace("https://", "")}
        </button>
        <p>{t("settings.about.credits")}</p>
      </div>
    </>
  )
}

function UpdateRow() {
  const { t } = useTranslation()
  const { update, look, install } = useUpdateStore()
  const isAdding = useAddingStore((s) => s.adding.some(isPending))
  return (
    <div className="flex items-center gap-3">
      {update.kind === "ready" ? (
        <Button disabled={isAdding} onClick={() => void install()}>
          <UpdateIcon />
          {t("update.restart", { version: update.version })}
        </Button>
      ) : (
        <Button variant="outline" disabled={update.kind === "looking"} onClick={() => void look()}>
          <UpdateIcon className={update.kind === "looking" ? "animate-spin" : undefined} />
          {t("update.look")}
        </Button>
      )}
      {update.kind === "none" && <span className="text-muted-foreground">{t("update.none")}</span>}
      {update.kind === "failed" && <Failure error={update.error} />}
    </div>
  )
}
