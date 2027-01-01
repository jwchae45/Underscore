import { useCallback, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { CheckCircle2, ChevronDown } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { CopyButton } from "@/components/ui/copy-button"
import * as api from "@/lib/api"
import type { AiApp, AiApps } from "@/lib/types"
import { cn } from "@/lib/utils"

const usedFirst = (apps: AiApps["known"]) => [...apps].sort((a, b) => Number(b.is_connected) - Number(a.is_connected) || Number(b.is_here) - Number(a.is_here))

/** How an AI app comes to the MCP server: with a button when its settings are known, and with what is to be copied for the others. */
export function Connections() {
  const { t } = useTranslation()
  const [apps, setApps] = useState<AiApps | null>(null)
  const [changed, setChanged] = useState<AiApp[]>([])
  const [isBusy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  const look = useCallback(async () => {
    const found = await api.aiApps()
    // A row stays under the pointer that connected it, until the settings are opened again.
    setApps((before) => ({ ...found, known: before ? before.known.map((one) => found.known.find(({ app }) => app === one.app) ?? one) : usedFirst(found.known) }))
  }, [])
  useEffect(() => void look().catch(setError), [look])

  async function connect(app: AiApp, isConnected: boolean) {
    setBusy(true)
    setError(null)
    try {
      await api.aiAppConnect(app, isConnected)
      await look()
      setChanged((before) => [...before, app])
    } catch (err) {
      setError(err)
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      {error !== null && <Failure error={error} />}
      {apps && (
        <div className="divide-y rounded-md border text-body">
          {apps.known.map(({ app, name, is_here: isHere, is_connected: isConnected }) => (
            <div key={app} className="flex items-center gap-3 px-3 py-2.5">
              <span className={cn("min-w-0 flex-1", !isHere && "opacity-50")}>
                <span className="flex items-center gap-1.5 font-medium">
                  {name}
                  {isConnected && <CheckCircle2 role="img" aria-label={t("mcp.connected")} className="size-icon shrink-0 text-emerald-600 dark:text-emerald-400" />}
                </span>
                {changed.includes(app) && <span className="block text-label text-muted-foreground">{t("mcp.restartApp")}</span>}
              </span>
              <Button variant="outline" size="sm" disabled={isBusy || !isHere} onClick={() => void connect(app, !isConnected)}>
                {t(isConnected ? "mcp.disconnect" : "mcp.connect")}
              </Button>
            </div>
          ))}
          <details open={!apps.known.some((one) => one.is_here)} className="group">
            <summary className="flex min-h-target cursor-pointer list-none items-center gap-3 rounded-md px-3 py-2.5 font-medium outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring">
              <span className="flex-1">{t("mcp.otherApps")}</span>
              <span className="flex size-row-target items-center justify-center">
                <ChevronDown className="size-icon transition-transform group-open:rotate-180" />
              </span>
            </summary>
            <div className="space-y-3 px-3 pb-2.5">
              <Copied label={t("mcp.program")} text={apps.program} />
              <Copied label={t("mcp.settings")} text={apps.settings} />
            </div>
          </details>
        </div>
      )}
    </>
  )
}

function Copied({ label, text }: { label: string; text: string }) {
  const { t } = useTranslation()
  return (
    <div>
      <div className="flex items-center">
        <span className="flex-1 text-label text-muted-foreground">{label}</span>
        <CopyButton label={t("mcp.copy", { name: label })} text={text} />
      </div>
      <pre className="thin-scroll select-text overflow-x-auto rounded-md bg-muted px-3 py-2 font-code text-label">{text}</pre>
    </div>
  )
}
