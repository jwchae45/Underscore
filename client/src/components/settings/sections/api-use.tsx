import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import * as api from "@/lib/api"
import type { OpenAlexBudget, OpenAlexStatus, SemanticScholarUse as Use } from "@/lib/types"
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
