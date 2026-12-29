import { useCallback, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Check, CheckCircle2, ChevronDown, Copy } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import type { AiApp, AiApps } from "@/lib/types"

/** How long a copy is acknowledged. */
const ACKNOWLEDGED_MS = 1500

/** How an AI app comes to the MCP server: with a button when its settings are known, and with what is to be copied for the others. */
export function Connections() {
  const { t } = useTranslation()
  const [apps, setApps] = useState<AiApps | null>(null)
  const [changed, setChanged] = useState<AiApp[]>([])
  const [isBusy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  const look = useCallback(async () => setApps(await api.aiApps()), [])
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
          {apps.found.map(({ app, name, is_connected: isConnected }) => (
            <div key={app} className="flex items-center gap-3 px-3 py-2.5">
              <span className="min-w-0 flex-1">
                <span className="flex items-center gap-1.5 font-medium">
                  {name}
                  {isConnected && <CheckCircle2 role="img" aria-label={t("mcp.connected")} className="size-icon shrink-0 text-emerald-600 dark:text-emerald-400" />}
                </span>
                {changed.includes(app) && <span className="block text-label text-muted-foreground">{t("mcp.restartApp")}</span>}
              </span>
              <Button variant="outline" size="sm" disabled={isBusy} onClick={() => void connect(app, !isConnected)}>
                {t(isConnected ? "mcp.disconnect" : "mcp.connect")}
              </Button>
            </div>
          ))}
          <details open={apps.found.length === 0} className="group">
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
  const [isCopied, setCopied] = useState(false)
  useEffect(() => {
    if (!isCopied) return
    const timer = setTimeout(() => setCopied(false), ACKNOWLEDGED_MS)
    return () => clearTimeout(timer)
  }, [isCopied])
  return (
    <div>
      <div className="flex items-center">
        <span className="flex-1 text-label text-muted-foreground">{label}</span>
        <IconButton size="row" label={t("mcp.copy", { name: label })} onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}>
          {isCopied ? <Check /> : <Copy />}
        </IconButton>
      </div>
      <pre className="thin-scroll select-text overflow-x-auto rounded-md bg-muted px-3 py-2 font-code text-label">{text}</pre>
    </div>
  )
}
