import { useCallback, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { CircleAlert } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Label } from "@/components/ui/label"
import { NumberField } from "@/components/ui/number-field"
import * as api from "@/lib/api"
import type { McpCall, McpChoice } from "@/lib/types"
import { cn } from "@/lib/utils"

/** How many calls are read at once. */
const PAGE = 50
/** Nothing tells the app when another program calls a tool. */
const LOOK_EVERY_MS = 2000

/** Whether AI apps may use the library, and what they did with it. */
export function McpPanel() {
  const { t, i18n } = useTranslation()
  const [choice, setChoice] = useState<McpChoice | null>(null)
  const [calls, setCalls] = useState<McpCall[]>([])
  const [hasMore, setHasMore] = useState(false)
  const [error, setError] = useState<unknown>(null)

  /** The newest ones, in front of those that were read before. */
  const look = useCallback(async () => {
    const newest = await api.mcpCalls(null, PAGE)
    setCalls((shown) => {
      const last = newest[newest.length - 1]?.at
      return last === undefined ? [] : [...newest, ...shown.filter(({ at }) => at < last)]
    })
    return newest
  }, [])

  useEffect(() => {
    api.mcpChoice().then(setChoice, setError)
    look().then((newest) => setHasMore(newest.length === PAGE), setError)
    const timer = setInterval(() => void look().catch(() => {}), LOOK_EVERY_MS)
    return () => clearInterval(timer)
  }, [look])

  async function choose(patch: Partial<McpChoice>) {
    if (!choice) return
    const next = { ...choice, ...patch }
    setError(null)
    try {
      await api.mcpChoose(next)
      setChoice(next)
      await look()
    } catch (err) {
      setError(err)
    }
  }

  async function readMore() {
    const older = await api.mcpCalls(calls[calls.length - 1]?.at ?? null, PAGE)
    setCalls((shown) => [...shown, ...older])
    setHasMore(older.length === PAGE)
  }

  async function clear() {
    await api.mcpClear()
    setCalls([])
    setHasMore(false)
  }

  if (!choice) return error === null ? null : <Failure error={error} />
  const time = new Intl.DateTimeFormat(i18n.language, { dateStyle: "short", timeStyle: "medium" })
  return (
    <div className="space-y-5">
      <div className="flex items-center gap-3">
        <Checkbox id="mcp-on" label={t("mcp.isOn")} checked={choice.is_on} onChange={(e) => void choose({ is_on: e.target.checked })} />
        <Label htmlFor="mcp-on">{t("mcp.isOn")}</Label>
      </div>
      <NumberField id="mcp-days" label={t("mcp.days")} unit={t("mcp.dayUnit")} step={1} value={choice.log_days} onStore={(days) => void choose({ log_days: Math.round(days) })} />
      {error !== null && <Failure error={error} />}
      <section className="space-y-2">
        <div className="flex items-center justify-between">
          <h3 className="font-medium">{t("mcp.log")}</h3>
          <Button variant="outline" size="sm" disabled={calls.length === 0} onClick={() => void clear().catch(setError)}>
            {t("mcp.clear")}
          </Button>
        </div>
        {calls.length === 0 ? (
          <p className="text-muted-foreground">{t("mcp.none")}</p>
        ) : (
          <ul className="divide-y rounded-md border">
            {calls.map((call) => (
              <li key={`${call.at} ${call.tool}`}>
                <Call call={call} at={time.format(new Date(call.at))} />
              </li>
            ))}
          </ul>
        )}
        {hasMore && (
          <Button variant="outline" onClick={() => void readMore().catch(setError)}>
            {t("mcp.more")}
          </Button>
        )}
      </section>
    </div>
  )
}

function Call({ call: { app, tool, arguments: given, error, milliseconds }, at }: { call: McpCall; at: string }) {
  const { t } = useTranslation()
  return (
    <details className="text-label">
      <summary className="flex min-h-row-target cursor-pointer items-center gap-3 px-3 py-2 hover:bg-accent">
        <span className="shrink-0 tabular-nums text-muted-foreground">{at}</span>
        <span className={cn("min-w-0 flex-1 truncate font-code", error && "text-destructive")}>{tool}</span>
        {error && <CircleAlert className="size-icon shrink-0 text-destructive" />}
        <span className="shrink-0 truncate text-muted-foreground">{app ?? t("mcp.unknownApp")}</span>
        <span className="w-16 shrink-0 text-right tabular-nums text-muted-foreground">{milliseconds} ms</span>
      </summary>
      <div className="space-y-2 px-3 pb-3">
        {error && <p className="break-words text-destructive">{error}</p>}
        <pre className="thin-scroll max-h-60 select-text overflow-auto whitespace-pre-wrap break-words rounded-md bg-muted px-3 py-2 font-code">
          {JSON.stringify(given, null, 2)}
        </pre>
      </div>
    </details>
  )
}
