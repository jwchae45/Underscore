import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import * as api from "@/lib/api"
import { LANGUAGE_MODELS } from "@/lib/apis"
import type { Api, ApiSpent, ApiUse, OpenAlexBudget, OpenAlexStatus, SemanticScholarUse as Use } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { Rows } from "./rows"

/** Keeps the room of an answer that is on its way. */
const WAITING = "\u00a0"

const usd = (amount: number) => `$${amount.toFixed(2)}`

const renewedAt = ({ resets_in_seconds }: OpenAlexBudget, language: string) =>
  new Date(Date.now() + resets_in_seconds * 1000).toLocaleTimeString(language, { hour: "numeric", minute: "2-digit" })

/** What was asked today, and what is left of the free budget. */
export function OpenAlexUse() {
  const { t, i18n } = useTranslation()
  const keysStored = useAppStore((s) => s.keysStored)
  const [status, setStatus] = useState<OpenAlexStatus | null>(null)
  const [budget, setBudget] = useState<OpenAlexBudget | null | "asking">("asking")

  useEffect(() => {
    void api.openalexStatus().then(setStatus)
    // Without a key or a connection the rows about it stay away.
    api.openalexBudget().then(setBudget, () => setBudget(null))
  }, [keysStored])

  const rows: [string, string][] = []
  if (budget === "asking") rows.push([t("settings.openalex.left"), WAITING], [t("settings.openalex.renewed"), WAITING])
  else if (budget !== null) {
    rows.push(
      [t("settings.openalex.left"), t("settings.openalex.leftOf", { left: usd(budget.remaining_usd), daily: usd(budget.daily_usd) })],
      [t("settings.openalex.renewed"), renewedAt(budget, i18n.language)],
    )
  }
  rows.push(
    [t("settings.openalex.usd"), status ? usd(status.today.usd_spent) : WAITING],
    [t("settings.openalex.requests"), status ? status.today.requests.toLocaleString(i18n.language) : WAITING],
  )
  if (status && status.exhausted_for_seconds !== null) {
    rows.push([t("settings.openalex.exhausted"), t("settings.openalex.exhaustedFor", { minutes: Math.ceil(status.exhausted_for_seconds / 60) })])
  }
  return <Rows rows={rows} />
}

export function SemanticScholarUse() {
  const { t, i18n } = useTranslation()
  const keysStored = useAppStore((s) => s.keysStored)
  const [use, setUse] = useState<Use | null>(null)

  useEffect(() => {
    // Without a library there is nothing to count.
    api.semanticScholarUse().then(setUse, () => setUse(null))
  }, [keysStored])

  if (!use) return null
  return (
    <Rows
      rows={[
        [t("settings.openalex.requests"), use.requests_today.toLocaleString(i18n.language)],
        [t("settings.semanticScholar.papers"), use.papers_asked.toLocaleString(i18n.language)],
      ]}
    />
  )
}

/** What the service itself counted in its answers, and the text that was sent to one that only translates. */
export function ApiUses({ api: { id, kind } }: { api: Api }) {
  const { t, i18n } = useTranslation()
  const [use, setUse] = useState<ApiUse | null>(null)
  useEffect(() => void api.apiUsage(id).then(setUse, () => {}), [id])

  const hasTokens = LANGUAGE_MODELS.includes(kind)
  const number = (value: number | null | undefined) => value?.toLocaleString(i18n.language)
  const hasModels = new Set(use?.by_task.map(({ model }) => model)).size > 1
  const rows: [string, ApiSpent | undefined][] = [
    [t("apis.today"), use?.today],
    [t("apis.total"), use?.all],
  ]
  if (use && use.by_task.length > 1) {
    for (const one of use.by_task) rows.push([hasModels ? `${t(`models.kinds.${one.task}`)}, ${one.model}` : t(`models.kinds.${one.task}`), one])
  }
  return (
    <table className="w-full table-fixed border-separate border-spacing-0 rounded-md border bg-background text-body">
      <thead className="text-label text-muted-foreground">
        <tr className="[&>th]:border-b [&>th]:px-4 [&>th]:py-2 [&>th]:text-right [&>th]:font-normal">
          <th />
          <th>Requests</th>
          {hasTokens ? (
            <>
              <th>Input tokens</th>
              <th>Output tokens</th>
            </>
          ) : (
            <th>Characters</th>
          )}
        </tr>
      </thead>
      <tbody className="[&>tr:not(:last-child)>td]:border-b">
        {rows.map(([name, spent]) => (
          <tr key={name} className="[&>td]:px-4 [&>td]:py-2.5 [&>td]:text-right [&>td]:tabular-nums">
            <td className="truncate text-left! text-muted-foreground" title={name}>
              {name}
            </td>
            <td>{number(spent?.requests)}</td>
            {hasTokens ? (
              <>
                <td>{number(spent?.input_tokens)}</td>
                <td>{number(spent?.output_tokens)}</td>
              </>
            ) : (
              <td>{number(spent?.characters)}</td>
            )}
          </tr>
        ))}
      </tbody>
    </table>
  )
}
