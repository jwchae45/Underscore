import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import type { OpenAlexBudget, OpenAlexStatus } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import type { DraftProps } from "../settings-draft"
import { KeyField } from "./key-field"
import { Rows } from "./rows"

/** Keeps the room of an answer that is on its way. */
const WAITING = "\u00a0"

const usd = (amount: number) => `$${amount.toFixed(2)}`

const renewedAt = ({ resets_in_seconds }: OpenAlexBudget, language: string) =>
  new Date(Date.now() + resets_in_seconds * 1000).toLocaleTimeString(language, { hour: "numeric", minute: "2-digit" })

export function OpenAlexSection({ draft, edit }: DraftProps) {
  const { t, i18n } = useTranslation()
  const keyStored = useAppStore((s) => s.keyStored)
  const keysStored = useAppStore((s) => s.keysStored)
  const [status, setStatus] = useState<OpenAlexStatus | null>(null)
  const [budget, setBudget] = useState<OpenAlexBudget | null | "asking">("asking")

  useEffect(() => {
    void api.openalexStatus().then(setStatus)
    // Without a key or a connection the rows about it stay away.
    api.openalexBudget().then(setBudget, () => setBudget(null))
  }, [keysStored])

  return (
    <>
      <KeyField
        readStatus={api.openalexKeyStatus}
        store={async (key) => {
          await api.openalexSetKey(key)
          void keyStored()
        }}
        clear={api.openalexClearKey}
      />
      <Rows
        rows={[
            ...(budget !== null
              ? [
                  [
                    t("settings.openalex.left"),
                    budget === "asking"
                      ? WAITING
                      : t("settings.openalex.leftOf", { left: usd(budget.remaining_usd), daily: usd(budget.daily_usd) }),
                  ] as const,
                  [t("settings.openalex.renewed"), budget === "asking" ? WAITING : renewedAt(budget, i18n.language)] as const,
                ]
              : []),
            [t("settings.openalex.usd"), status ? usd(status.today.usd_spent) : WAITING],
            [t("settings.openalex.requests"), status ? status.today.requests.toLocaleString(i18n.language) : WAITING],
            ...(!status || status.exhausted_for_seconds === null
              ? []
              : [
                  [
                    t("settings.openalex.exhausted"),
                    t("settings.openalex.exhaustedFor", { minutes: Math.ceil(status.exhausted_for_seconds / 60) }),
                  ] as const,
                ]),
          ]}
      />
      <div className="space-y-2">
        <Label htmlFor="openalex-url">{t("settings.openalex.baseUrl")}</Label>
        <Input
          id="openalex-url"
          value={draft.openalexBaseUrl}
          onChange={(e) => edit({ openalexBaseUrl: e.target.value })}
        />
      </div>
    </>
  )
}
