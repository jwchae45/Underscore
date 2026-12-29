import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, Plus, Search } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import * as api from "@/lib/api"
import { creditLine } from "@/lib/format"
import type { FoundWork, WorkSearch as WorkSearchResult } from "@/lib/types"

type Results = { kind: "none" } | { kind: "asking" } | ({ kind: "found" } & WorkSearchResult) | { kind: "failed"; error: unknown }

const NOTHING = { title: "", author: "", venue: "", yearFrom: "", yearTo: "" }
const FIELDS = ["author", "venue"] as const
const YEARS = ["yearFrom", "yearTo"] as const

export function WorkSearch({ disabled, onAdd }: { disabled: boolean; onAdd: (works: FoundWork[]) => void }) {
  const { t } = useTranslation()
  const [asked, setAsked] = useState(NOTHING)
  const [results, setResults] = useState<Results>({ kind: "none" })
  /** They stay chosen while something else is searched for. */
  const [chosen, setChosen] = useState<FoundWork[]>([])
  const isChosen = (work: FoundWork) => chosen.some((one) => one.openalex_id === work.openalex_id)
  const isEmpty = Object.values(asked).every((value) => value.trim() === "")
  const set = (key: keyof typeof NOTHING) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setAsked((now) => ({ ...now, [key]: e.target.value }))

  async function search(e: React.FormEvent) {
    e.preventDefault()
    if (isEmpty || disabled) return
    setResults({ kind: "asking" })
    try {
      const found = await api.searchWorks({
        title: asked.title.trim() || null,
        author: asked.author.trim() || null,
        venue: asked.venue.trim() || null,
        year_from: Number(asked.yearFrom) || null,
        year_to: Number(asked.yearTo) || null,
      })
      setResults({ kind: "found", ...found })
    } catch (error) {
      setResults({ kind: "failed", error })
    }
  }

  function choose(work: FoundWork, isWanted: boolean) {
    const others = chosen.filter((one) => one.openalex_id !== work.openalex_id)
    setChosen(isWanted ? [...others, work] : others)
  }

  return (
    <div className="flex min-h-0 min-w-0 flex-col gap-4">
      <form onSubmit={(e) => void search(e)} className="flex flex-col gap-2">
        <div className="flex gap-2">
          <Input autoFocus value={asked.title} onChange={set("title")} placeholder={t("ingest.fields.title")} aria-label={t("ingest.fields.title")} />
          <Button type="submit" disabled={isEmpty || disabled || results.kind === "asking"}>
            {results.kind === "asking" ? <Loader2 className="animate-spin" /> : <Search />}
            {t("ingest.ways.search")}
          </Button>
        </div>
        <div className="grid grid-cols-[1fr_1fr_6rem_6rem] gap-2">
          {FIELDS.map((key) => (
            <Input key={key} value={asked[key]} onChange={set(key)} placeholder={t(`ingest.fields.${key}`)} aria-label={t(`ingest.fields.${key}`)} />
          ))}
          {YEARS.map((key) => (
            <Input
              key={key}
              value={asked[key]}
              onChange={set(key)}
              inputMode="numeric"
              placeholder={t(`ingest.fields.${key}`)}
              aria-label={t(`ingest.fields.${key}`)}
            />
          ))}
        </div>
      </form>
      {results.kind === "failed" && <Failure error={results.error} />}
      {results.kind === "found" && results.venues.length > 0 && (
        <p className="line-clamp-2 text-label text-muted-foreground">{t("ingest.venues", { names: results.venues.join(", ") })}</p>
      )}
      {results.kind === "found" && results.works.length === 0 && <p className="text-muted-foreground">{t("ingest.nothing")}</p>}
      {results.kind === "found" && results.works.length > 0 && (
        <ul className="thin-scroll max-h-[40vh] divide-y overflow-y-auto rounded-lg border">
          {results.works.map((work) => (
            <li key={work.openalex_id} className="flex items-start gap-3 py-3 pl-4 pr-3">
              <Checkbox
                label={t("ingest.choose", { title: work.title ?? work.openalex_id })}
                checked={isChosen(work)}
                disabled={disabled}
                onChange={(e) => choose(work, e.target.checked)}
              />
              <div className="min-w-0 flex-1">
                <p className="font-medium">{work.title ?? work.openalex_id}</p>
                <p className="mt-0.5 text-label text-muted-foreground">{creditLine(work.authors, work.year)}</p>
                <p className="mt-0.5 flex text-label text-muted-foreground">
                  {(work.venue_short ?? work.venue) && (
                    <>
                      <span className="truncate" title={work.venue ?? undefined}>
                        {work.venue_short ?? work.venue}
                      </span>
                      <span className="shrink-0 whitespace-pre">, </span>
                    </>
                  )}
                  <span className="shrink-0">
                    {t("ingest.citedBy", { count: work.cited_by_count })},{" "}
                    {t(work.is_held ? "ingest.held" : work.is_oa ? "ingest.open" : "ingest.closed")}
                  </span>
                </p>
              </div>
              <Button variant="outline" size="sm" disabled={disabled} onClick={() => onAdd([work])}>
                <Plus />
                {t("ingest.add")}
              </Button>
            </li>
          ))}
        </ul>
      )}
      {chosen.length > 0 && (
        <Button
          className="self-end"
          disabled={disabled}
          onClick={() => {
            onAdd(chosen)
            setChosen([])
          }}
        >
          <Plus />
          {t("ingest.addSeveral", { count: chosen.length })}
        </Button>
      )}
    </div>
  )
}
