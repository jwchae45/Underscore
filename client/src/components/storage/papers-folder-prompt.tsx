import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { RefreshCw } from "lucide-react"
import { Failure } from "@/components/failure"
import { SetupFrame } from "@/components/setup/setup-frame"
import { Part } from "@/components/settings/sections/part"
import { SwitchRow } from "@/components/settings/sections/switch-row"
import { Button } from "@/components/ui/button"
import { useAppStore } from "@/stores/app-store"
import * as api from "@/lib/api"
import type { Location } from "@/lib/types"
import { FolderPicker } from "./folder-picker"

export function PapersFolderPrompt({ location }: { location: Exclude<Location, { state: "ready" }> }) {
  const { t } = useTranslation()
  const refreshLocation = useAppStore((s) => s.refreshLocation)
  const openSetup = useAppStore((s) => s.openSetup)
  const [error, setError] = useState<unknown>(null)
  const [busy, setBusy] = useState(false)
  const [suggested, setSuggested] = useState<string | null>(null)
  // Without one the user looks for a folder.
  useEffect(() => void api.suggestedFolder().then(setSuggested, () => {}), [])

  async function run(step: () => Promise<Location>) {
    setBusy(true)
    setError(null)
    try {
      await step()
      await refreshLocation()
    } catch (err) {
      setError(err)
    } finally {
      setBusy(false)
    }
  }

  async function useFolder(path: string) {
    await api.choosePapersFolder(path)
    openSetup("folder")
    await refreshLocation()
  }

  if (location.state === "needs_folder") {
    return (
      <SetupFrame step="folder">
        <div className="space-y-6">
          <Part title={t("storage.computer")}>
            <p className="text-body text-muted-foreground">{t("folder.description")}</p>
            <FolderPicker pickLabel={t(suggested ? "folder.pickAnother" : "folder.pick")} useLabel={t("folder.useThis")} suggested={suggested} onUse={useFolder} />
            {error !== null && <Failure error={error} className="text-body" />}
          </Part>
          {/* What is connected is kept in the library. */}
          <Part title={t("storage.notion")}>
            <SwitchRow label={t("storage.keepAll")} isOn={false} isDisabled onChange={() => {}} />
          </Part>
        </div>
      </SetupFrame>
    )
  }

  return (
    <div className="flex h-full items-center justify-center bg-background">
      <div className="flex w-full max-w-lg flex-col items-center gap-8 px-4">
        <div className="text-center">
          <h1 className="text-display">Underscore</h1>
        </div>

        {location.state === "move_interrupted" && (
          <div className="w-full space-y-4 rounded-lg border p-5">
            <div>
              <h2 className="text-body font-semibold">{t("folder.moveInterruptedTitle")}</h2>
              <p className="mt-1 text-body text-muted-foreground">{t("folder.moveInterrupted", { target: location.target })}</p>
              <p className="mt-1 text-label text-muted-foreground">{location.reason}</p>
            </div>
            <div className="flex gap-2">
              <Button onClick={() => void run(api.resumePapersMove)} disabled={busy}>
                <RefreshCw />
                {t("folder.resume")}
              </Button>
              {location.can_abandon && (
                <Button variant="outline" onClick={() => void run(api.abandonPapersMove)} disabled={busy}>
                  {t("folder.abandon")}
                </Button>
              )}
            </div>
          </div>
        )}

        {location.state === "fault" && (
          <div className="w-full space-y-4 rounded-lg border border-destructive/40 p-5">
            <div>
              <h2 className="text-body font-semibold text-destructive">{t("folder.faultTitle")}</h2>
              <p className="mt-1 text-body text-muted-foreground">{location.reason}</p>
            </div>
            <Button variant="outline" onClick={() => void run(api.reopenPapersFolder)} disabled={busy}>
              <RefreshCw />
              {t("common.retry")}
            </Button>
            <FolderPicker pickLabel={t("folder.pick")} useLabel={t("folder.useThis")} onUse={useFolder} />
          </div>
        )}

        {error !== null && <Failure error={error} className="text-body" />}
      </div>
    </div>
  )
}
