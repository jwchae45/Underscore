import { useCallback, useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { CircleAlert, Undo2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Part } from "@/components/settings/sections/part"
import { Button } from "@/components/ui/button"
import { Dropdown } from "@/components/ui/dropdown"
import { IconButton } from "@/components/ui/icon-button"
import { Label } from "@/components/ui/label"
import { Switch } from "@/components/ui/switch"
import * as api from "@/lib/api"
import type { McpCall, McpChoice } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useAppDialog } from "@/stores/app-dialog-store"
import { Connections } from "./connections"
import { ToolPermissions } from "./tool-permissions"

/** How many calls are read at once. */
const PAGE = 50
/** Null is for ever. */
const LOG_DAYS: (number | null)[] = [1, 3, 7, 30, null]
/** Nothing tells the app when another program calls a tool. */
const LOOK_EVERY_MS = 2000

/** Whether AI apps may use the library, and what they did with it. */
export function McpPanel() {
  const { t, i18n } = useTranslation()
  const appDialog = useAppDialog()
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
    // Seen at once, so that a press right after this one adds to it.
    setChoice(next)
    try {
      await api.mcpChoose(next)
      await look()
    } catch (err) {
      setError(err)
      setChoice(await api.mcpChoice())
    }
  }

  async function readMore() {
    const older = await api.mcpCalls(calls[calls.length - 1]?.at ?? null, PAGE)
    setCalls((shown) => [...shown, ...older])
    setHasMore(older.length === PAGE)
  }

  async function clear() {
    const isSure = await appDialog.confirm({ title: t("mcp.clear"), message: t("mcp.clearMessage"), confirmLabel: t("common.delete"), variant: "destructive" })
    if (!isSure) return
    await api.mcpClear()
    setCalls([])
    setHasMore(false)
  }

  if (!choice) return error === null ? null : <Failure error={error} />
  const nameOfDays = (days: number | null) => (days === null ? t("mcp.forEver") : days === 0 ? t("mcp.noLog") : t("mcp.dayCount", { count: days }))
  const time = new Intl.DateTimeFormat(i18n.language, { dateStyle: "short", timeStyle: "medium" })
  return (
    <div className="space-y-6">
      <div className="flex items-center gap-3">
        <Label htmlFor="mcp-on" className="flex-1">
          {t("mcp.isOn")}
        </Label>
        <Switch id="mcp-on" label={t("mcp.isOn")} checked={choice.is_on} onChange={(is_on) => void choose({ is_on })} />
      </div>
      {error !== null && <Failure error={error} />}
      <Part title={t("mcp.connections")}>
        <Connections />
      </Part>
      <Part title={t("mcp.permissions")}>
        <ToolPermissions denied={choice.denied} isDisabled={!choice.is_on} onChange={(denied) => void choose({ denied })} />
      </Part>
      <Part
        title={t("mcp.log")}
        actions={
          <Button variant="outline" className="w-32" disabled={calls.length === 0} onClick={() => void clear().catch(setError)}>
            {t("mcp.clear")}
          </Button>
        }
      >
        <div className="flex min-h-target items-center gap-3">
          <span className="flex-1 font-medium">{t("mcp.days")}</span>
          <Dropdown
            label={t("mcp.days")}
            className="h-target w-32 justify-between"
            sections={[[...new Set([...LOG_DAYS, choice.log_days])].map((days) => ({ label: nameOfDays(days), isChosen: days === choice.log_days, run: () => choose({ log_days: days }) }))]}
          >
            {nameOfDays(choice.log_days)}
          </Dropdown>
        </div>
        {calls.length === 0 ? (
          <p className="text-muted-foreground">{t("mcp.none")}</p>
        ) : (
          <ul className="divide-y rounded-md border">
            {calls.map((call) => (
              <li key={`${call.at} ${call.tool}`}>
                <Call call={call} at={time.format(new Date(call.at))} onUndone={(at) => setCalls((shown) => shown.map((one) => (one.at === at ? { ...one, undo: "done" } : one)))} />
              </li>
            ))}
          </ul>
        )}
        {hasMore && (
          <Button variant="outline" onClick={() => void readMore().catch(setError)}>
            {t("mcp.more")}
          </Button>
        )}
      </Part>
    </div>
  )
}

interface CallProps {
  call: McpCall
  /** When it was, for people. */
  at: string
  onUndone: (at: string) => void
}

function Call({ call: { at: id, app, tool, arguments: given, error, milliseconds, undo }, at, onUndone }: CallProps) {
  const { t } = useTranslation()
  const [failure, setFailure] = useState<unknown>(null)
  const [isBusy, setBusy] = useState(false)

  async function takeBack() {
    setBusy(true)
    setFailure(null)
    try {
      await api.mcpUndo(id)
      onUndone(id)
      // The library changed as if by another program, which the app looks for when its window is used again.
      window.dispatchEvent(new Event("focus"))
    } catch (err) {
      setFailure(err)
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      <details className="text-label">
        <summary className="flex min-h-row-target cursor-pointer items-center gap-3 px-3 py-2 hover:bg-accent">
          <span className="shrink-0 tabular-nums text-muted-foreground">{at}</span>
          <span className={cn("min-w-0 flex-1 truncate font-code", error && "text-destructive")}>{tool}</span>
          {error && <CircleAlert className="size-icon shrink-0 text-destructive" />}
          {undo === "done" && <span className="shrink-0 rounded bg-muted px-1.5 text-muted-foreground">{t("mcp.undone")}</span>}
          <span className="shrink-0 truncate text-muted-foreground">{app ?? t("mcp.unknownApp")}</span>
          <span className="w-16 shrink-0 text-right tabular-nums text-muted-foreground">{milliseconds} ms</span>
          <span className="flex size-row-target shrink-0 justify-center">
            {undo === "possible" && (
              <IconButton
                size="row"
                label={t("mcp.undo")}
                disabled={isBusy}
                onClick={(e) => {
                  // The line itself opens at a click.
                  e.preventDefault()
                  void takeBack()
                }}
              >
                <Undo2 />
              </IconButton>
            )}
          </span>
        </summary>
        <div className="space-y-2 px-3 pb-3">
          {error && <p className="break-words text-destructive">{error}</p>}
          <pre className="thin-scroll max-h-60 select-text overflow-auto whitespace-pre-wrap break-words rounded-md bg-muted px-3 py-2 font-code">
            {JSON.stringify(given, null, 2)}
          </pre>
        </div>
      </details>
      {failure !== null && <Failure error={failure} className="px-3 pb-2 text-label" />}
    </>
  )
}
