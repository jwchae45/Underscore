import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, Plus, Search } from "lucide-react"
import { PaperTitle } from "@/components/paper-title"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { PaperField } from "./paper-field"
import { VenueField } from "./venue-field"
import * as api from "@/lib/api"
import { creditLine } from "@/lib/format"
import type { FoundWork, WorkSearch as WorkSearchResult } from "@/lib/types"
import type { Wanted } from "@/stores/adding-store"

type Results = { kind: "none" } | { kind: "asking" } | ({ kind: "found" } & WorkSearchResult) | { kind: "failed"; error: unknown }

const NOTHING = { author: "", venue: "", yearFrom: "", yearTo: "" }
const YEARS = ["yearFrom", "yearTo"] as const

/** Several lines are never one title. */
const areAddresses = async (lines: string[]) => lines.length > 1 || (lines.length === 1 && (await api.isAddress(lines[0])))

interface Props {
  disabled: boolean
  /** Without OpenAlex only addresses are of use. */
  canSearch: boolean
  onAdd: (wanted: Wanted[]) => void
  /** Something else is asked for than before. */
  onEdit: () => void
}

export function WorkSearch({ disabled, canSearch, onAdd, onEdit }: Props) {
  const { t } = useTranslation()
  const [text, setText] = useState("")
  const lines = [...new Set(text.split("\n").map((line) => line.trim()).filter(Boolean))]
  const [isAddress, setIsAddress] = useState(false)
  const [asked, setAsked] = useState(NOTHING)
  const [venueId, setVenueId] = useState<string | null>(null)
  const [results, setResults] = useState<Results>({ kind: "none" })
  /** They stay chosen while something else is searched for. */
  const [chosen, setChosen] = useState<FoundWork[]>([])
  const isChosen = (work: FoundWork) => chosen.some((one) => one.openalex_id === work.openalex_id)
  const isEmpty = lines.length === 0 && Object.values(asked).every((value) => value.trim() === "")
  const set = (key: keyof typeof NOTHING) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setAsked((now) => ({ ...now, [key]: e.target.value }))

  useEffect(() => {
    let isCurrent = true
    void areAddresses(lines).then((are) => isCurrent && setIsAddress(are))
    return () => {
      isCurrent = false
    }
  }, [text])

  async function send(e: React.FormEvent) {
    e.preventDefault()
    if (isEmpty || disabled) return
    // Asked again, as Enter can be faster than the answer for the last letter.
    if (!(await areAddresses(lines))) {
      return canSearch ? search() : setResults({ kind: "failed", error: { code: "no_key", message: "", values: {} } })
    }
    onAdd(lines.map((address) => ({ kind: "address", address })))
    if (lines.length > 1) setText("")
  }

  async function search() {
    setResults({ kind: "asking" })
    try {
      const found = await api.searchWorks({
        title: lines[0] ?? null,
        author: asked.author.trim() || null,
        venue: asked.venue.trim() || null,
        venue_id: venueId,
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
      <form onSubmit={(e) => void send(e)} className="flex flex-col gap-2">
        <div className="flex items-start gap-2">
          <PaperField
            autoFocus
            value={text}
            isTitle={canSearch && !isAddress && lines.length === 1}
            disabled={disabled}
            onChange={(next) => {
              setText(next)
              setResults((now) => (now.kind === "failed" ? { kind: "none" } : now))
              onEdit()
            }}
            onChoose={(work) => onAdd([{ kind: "work", work }])}
          />
          <Button type="submit" disabled={isEmpty || disabled || results.kind === "asking"}>
            {results.kind === "asking" ? <Loader2 className="animate-spin" /> : isAddress ? <Plus /> : <Search />}
            {!isAddress ? t("ingest.search") : lines.length > 1 ? t("ingest.addSeveral", { count: lines.length }) : t("ingest.add")}
          </Button>
        </div>
        <fieldset disabled={disabled || !canSearch || isAddress} className="grid grid-cols-[1fr_1fr_6rem_6rem] gap-2 disabled:opacity-50">
          <Input value={asked.author} onChange={set("author")} placeholder={t("ingest.fields.author")} aria-label={t("ingest.fields.author")} />
          <VenueField
            value={asked.venue}
            onChange={(venue, chosen) => {
              setAsked((now) => ({ ...now, venue }))
              setVenueId(chosen?.id ?? null)
            }}
          />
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
        </fieldset>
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
                <p className="font-medium"><PaperTitle text={work.title ?? work.openalex_id} /></p>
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
              <Button variant="outline" size="sm" disabled={disabled} onClick={() => onAdd([{ kind: "work", work }])}>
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
            onAdd(chosen.map((work) => ({ kind: "work", work })))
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
