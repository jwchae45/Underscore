import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2 } from "lucide-react"
import { PaperTitle } from "@/components/paper-title"
import { Failure } from "@/components/failure"
import * as api from "@/lib/api"
import { shortKey } from "@/lib/format"
import type { Answers, LibraryMatches, Project } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"

/** One letter stands almost everywhere. */
const MIN_LETTERS = 2
const PAUSE_MS = 250
/** A question is more than a word, and takes longer to answer. */
const QUESTION_PAUSE_MS = 400
const MOST_PASSAGES = 20

export interface LibrarySearch {
  /** Null until something is searched for and has been answered. */
  found: LibraryMatches | null
  error: unknown
}

/** Looks for what was typed in the text of all papers of the library. */
export function useLibrarySearch(text: string): LibrarySearch {
  const [found, setFound] = useState<LibraryMatches | null>(null)
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    setError(null)
    if (text.length < MIN_LETTERS) return setFound(null)
    let isCurrent = true
    const search = async () => {
      try {
        const matches = await api.findInLibrary(text)
        if (isCurrent) setFound(matches)
      } catch (err) {
        if (isCurrent) setError(err)
      }
    }
    const timer = setTimeout(() => void search(), PAUSE_MS)
    return () => {
      isCurrent = false
      clearTimeout(timer)
    }
  }, [text])

  return { found, error }
}

interface FoundProps {
  text: string
  /** Those of the search that are to be shown, each with its project when it has one. */
  papers: (LibraryMatches["papers"][number] & { project: Project | null })[]
  search: LibrarySearch
}

/** The papers whose text has what was typed. */
export function FoundPapers({ text, papers, search: { found, error } }: FoundProps) {
  const { t } = useTranslation()
  const openFound = useAppStore((s) => s.openFound)
  const [openError, setOpenError] = useState<unknown>(null)
  const failure = error ?? openError

  if (failure !== null) return <Failure error={failure} />
  if (!found || (papers.length === 0 && found.unread === 0)) return null
  return (
    <section>
      <h2 className="mb-3 flex items-baseline text-title">
        {t("home.inText", { count: papers.length })}
        {found.unread > 0 && (
          <span className="ml-auto text-label font-normal text-muted-foreground">{t("home.unread", { count: found.unread })}</span>
        )}
      </h2>
      {papers.length > 0 && (
        <div className="rounded-xl border">
          {papers.map((paper) => (
            <div key={paper.paper_key} className="border-b px-5 py-3 last:border-b-0">
              <div className="flex items-baseline gap-3">
                <span className="min-w-0 flex-1 truncate font-medium"><PaperTitle text={paper.project?.name ?? paper.title ?? shortKey(paper.paper_key)} /></span>
                <span className="shrink-0 text-label tabular-nums text-muted-foreground">{t("home.places", { count: paper.count })}</span>
              </div>
              <div className="-mx-2 mt-1">
                {paper.first.map(({ before, match, after }, index) => (
                  <button
                    key={index}
                    type="button"
                    onClick={() => void openFound(paper.paper_key, { text, index }).catch(setOpenError)}
                    className="flex h-row-target w-full items-center rounded-md px-2 text-left text-label text-muted-foreground outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
                  >
                    {/* Cut at its beginning, so that the match is always seen. */}
                    <span className="flex max-w-[45%] shrink-0 justify-end overflow-hidden whitespace-pre">
                      <span>{before}</span>
                    </span>
                    <mark className="shrink-0 whitespace-pre rounded-[2px] bg-amber-400/40 text-foreground">{match}</mark>
                    <span className="min-w-0 truncate whitespace-pre">{after}</span>
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  )
}

/** The passages of all papers that are closest to a question in what they mean. */
export function ClosePassages({ question }: { question: string }) {
  const { t } = useTranslation()
  const openFound = useAppStore((s) => s.openFound)
  const [answers, setAnswers] = useState<Answers | null>(null)
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    let isCurrent = true
    const ask = async () => {
      try {
        const found = await api.meaningAsk(question, null, MOST_PASSAGES)
        if (!isCurrent) return
        setError(null)
        setAnswers(found)
      } catch (err) {
        if (isCurrent) setError(err)
      }
    }
    const timer = setTimeout(() => void ask(), QUESTION_PAUSE_MS)
    return () => {
      isCurrent = false
      clearTimeout(timer)
    }
  }, [question])

  if (error !== null) return <Failure error={error} />
  if (!answers) {
    return (
      <p role="status" className="flex items-center gap-2 text-body text-muted-foreground">
        <Loader2 className="size-icon animate-spin" />
        {t("home.asking")}
      </p>
    )
  }
  return (
    <section>
      <h2 className="mb-3 flex items-baseline text-title">
        {t(answers.passages.length > 0 ? "home.passages" : "home.noPassages")}
        {answers.unread > 0 && (
          <span className="ml-auto text-label font-normal text-muted-foreground">{t("home.unread", { count: answers.unread })}</span>
        )}
      </h2>
      {answers.passages.length > 0 && (
        <ol className="rounded-xl border">
          {answers.passages.map((passage, i) => (
            <li key={i} className="border-b last:border-b-0">
              <button
                type="button"
                onClick={() => void openFound(passage.paper_key, { text: question, index: 0, passage }).catch(setError)}
                className="block w-full px-5 py-3 text-left outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
              >
                <span className="flex items-baseline gap-3">
                  <span className="min-w-0 flex-1 truncate font-medium"><PaperTitle text={passage.title ?? shortKey(passage.paper_key)} /></span>
                  <span className="shrink-0 text-label tabular-nums text-muted-foreground">{t("find.onPage", { page: passage.page })}</span>
                </span>
                <span className="mt-1 line-clamp-3 text-label text-muted-foreground">{passage.text}</span>
              </button>
            </li>
          ))}
        </ol>
      )}
    </section>
  )
}
