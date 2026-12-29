import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { useAppStore } from "@/stores/app-store"
import { isPending, useAddingStore } from "@/stores/adding-store"
import { useUpdateStore } from "@/stores/update-store"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { UpdateIcon } from "@/lib/icons"
import { Rows } from "./rows"

/** As the systems write themselves. */
const PLATFORMS: Record<string, string> = { windows: "Windows", linux: "Linux", macos: "macOS" }
const SITE = "https://github.com/jwchae45/Underscore"

export function AboutSection() {
  const { t } = useTranslation()
  const info = useAppStore((s) => s.info)

  return (
    <>
      <Rows
        rows={[
          [t("settings.about.version"), info?.version ?? ""],
          [t("settings.about.platform"), info ? (PLATFORMS[info.platform] ?? info.platform) : ""],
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
