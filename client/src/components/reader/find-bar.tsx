import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { ChevronDown, ChevronUp, Lightbulb, Search, Sigma, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { ModelButton } from "@/components/model-button"
import { MeaningModel } from "@/components/settings/sections/scans-section"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { hasLatex } from "@/lib/formulas"
import { isImeComposing } from "@/lib/keyboard"
import { shortcutOf } from "@/lib/shortcuts"
import type { Passage } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useAppStore } from "@/stores/app-store"
import { usePane, usePaneStore, useReader, useReaderStore, type Matches } from "@/stores/reader-store"
import { union } from "./viewer-geometry"

/** How long typing pauses before it is searched for. */
const PAUSE_MS = 150
/** A question is more than a word, and takes longer to answer. */
const QUESTION_PAUSE_MS = 400
/** How many passages are listed. */
const MOST_PASSAGES = 8

const isSame = (a: Passage, b: Passage) => a.page === b.page && a.text === b.text

const sum = (counts: number[]) => counts.reduce((all, count) => all + count, 0)

/** The page of a match and which of those on it it is, by its place among all. */
function placeOf(counts: number[], index: number) {
  let nth = index
  const page = counts.findIndex((count) => {
    if (nth < count) return true
    nth -= count
    return false
  })
  return page < 0 ? null : { page: page + 1, nth }
}

/** Finds text in the paper of its pane. Asked for again it goes back into its field. */
export function FindBar() {
  const { t } = useTranslation()
  const reader = useReader()
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const matches = useReaderStore((s) => s.matches)
  const setMatches = useReaderStore((s) => s.setMatches)
  const scanned = useReaderStore((s) => s.scanned)
  const scanError = useReaderStore((s) => s.scanError)
  const unread = scanned.filter((page) => page.model === null).length
  const isReading = unread > 0 && scanError === null
  const isFocused = usePaneStore((s) => s.focused) === usePane()
  // From the search of the whole library.
  const [asked] = useState(useAppStore.getState().toFind)
  const [isOpen, setIsOpen] = useState(asked !== null)
  const [typed, setTyped] = useState(asked?.text ?? "")
  const [error, setError] = useState<unknown>(null)
  const [kind, setKind] = useState<Matches["kind"]>(asked?.passage ? "meaning" : "text")
  const isLatex = kind === "latex"
  const isMeaning = kind === "meaning"
  const canAsk = useAppStore((s) => s.meaningModel?.state === "ready")
  /** Not all pages of the paper are read for their meaning yet. */
  const [isUnread, setUnread] = useState(false)
  const formulas = useReaderStore((s) => s.formulas)
  const formulaError = useReaderStore((s) => s.formulaError)
  const canReadFormulas = useAppStore((s) => s.formulaModel?.state === "ready")
  const pageCount = useReaderStore((s) => s.paper?.pages.length ?? 0)
  const pagesRead = [...formulas.values()].filter((found) => found.every(({ latex }) => latex !== null)).length
  const isReadingFormulas = canReadFormulas && formulaError === null && pagesRead < pageCount
  const field = useRef<HTMLInputElement>(null)
  const askToFind = useReaderStore((s) => s.askToFind)
  const findAsked = useReaderStore((s) => s.findAsked)
  const seen = useRef(findAsked)
  const lastJump = useRef(0)
  const counts = matches?.counts ?? []
  const total = sum(counts)
  const at = matches?.current
  const passages = matches?.passages ?? []
  const current = !at
    ? 0
    : isMeaning
      ? passages.indexOf(passages.filter(({ page }) => page === at.page)[at.nth])
      : sum(counts.slice(0, at.page - 1)) + at.nth

  useEffect(() => void useAppStore.getState().takeToFind(), [])

  useEffect(() => {
    if (!isFocused) return
    function onKeyDown(e: KeyboardEvent) {
      if (shortcutOf(e) !== "find") return
      if (e.target instanceof Element && e.target.closest("[role=dialog]")) return
      e.preventDefault()
      askToFind()
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [isFocused])

  useEffect(() => {
    if (findAsked === seen.current) return
    seen.current = findAsked
    setIsOpen(true)
    field.current?.select()
  }, [findAsked])

  useEffect(() => {
    // What fails here fails in the search too, which shows it.
    if (isOpen && paperKey) void api.findPrepare(paperKey).catch(() => {})
  }, [isOpen, paperKey])

  useEffect(() => {
    setError(null)
    if (!isOpen || !paperKey || !typed.trim()) return setMatches(null)
    let isCurrent = true
    const search = async () => {
      try {
        if (isMeaning) {
          const { passages, unread } = await api.meaningAsk(typed, paperKey, MOST_PASSAGES)
          if (!isCurrent) return
          setUnread(unread > 0)
          // The one that was chosen among those of all papers can be further back among those of this one.
          const wanted = typed === asked?.text ? asked.passage : undefined
          const all = !wanted || passages.some((one) => isSame(one, wanted)) ? passages : [wanted, ...passages]
          return showPassage(typed, all, wanted ? all.findIndex((one) => isSame(one, wanted)) : 0)
        }
        const found = await count(paperKey)
        if (!isCurrent) return
        const before = sum(found.slice(0, reader.getState().currentPage - 1))
        const ahead = before < sum(found) ? before : 0
        await show(typed, found, typed === asked?.text ? asked.index : ahead)
      } catch (err) {
        if (isCurrent) setError(err)
      }
    }
    const timer = setTimeout(() => void search(), isMeaning ? QUESTION_PAUSE_MS : PAUSE_MS)
    return () => {
      isCurrent = false
      lastJump.current++
      clearTimeout(timer)
    }
  }, [isOpen, paperKey, typed, kind])

  useEffect(() => {
    // Only a page that was read just now changes what is found.
    if (isMeaning || (isLatex ? formulas.size === 0 : scanned.length === unread) || !isOpen || !paperKey || !typed.trim()) return
    let isCurrent = true
    const searchAgain = async () => {
      const counts = await count(paperKey)
      if (!isCurrent) return
      setError(null)
      const { matches } = reader.getState()
      if (matches?.text === typed && matches.current) setMatches({ ...matches, counts })
      else await show(typed, counts, 0)
    }
    // What fails here failed in the search too, which shows it.
    void searchAgain().catch(() => {})
    return () => {
      isCurrent = false
    }
  }, [scanned, isLatex && formulas])

  const formulasOn = (page: number) => (reader.getState().formulas.get(page) ?? []).filter(({ latex }) => hasLatex(latex, typed))

  /** How often what is typed stands on each page. */
  async function count(paperKey: string): Promise<number[]> {
    if (!isLatex) return api.findInPaper(paperKey, typed)
    return Array.from({ length: pageCount }, (_, i) => formulasOn(i + 1).length)
  }

  async function show(text: string, counts: number[], index: number) {
    const place = placeOf(counts, index)
    setMatches({ text, counts, kind, passages: [], current: place })
    const jump = ++lastJump.current
    if (!paperKey || !place) return
    const bounds = isLatex ? [formulasOn(place.page)[place.nth].bounds] : (await api.findOnPage(paperKey, text, place.page))[place.nth]
    if (jump === lastJump.current && bounds) reader.getState().jumpTo({ page: place.page, ...union(bounds), align: "center", isStep: true })
  }

  function showPassage(text: string, passages: Passage[], index: number) {
    const passage: Passage | undefined = passages[index]
    const onPage = (page: number) => passages.filter((one) => one.page === page)
    const counts = Array.from({ length: pageCount }, (_, i) => onPage(i + 1).length)
    const current = passage ? { page: passage.page, nth: onPage(passage.page).indexOf(passage) } : null
    setMatches({ text, counts, kind: "meaning", passages, current })
    if (passage) reader.getState().jumpTo({ page: passage.page, ...union(passage.bounds), align: "center", isStep: true })
  }

  function step(by: number) {
    if (matches && isMeaning && total > 0) return showPassage(matches.text, passages, (current + by + total) % total)
    if (matches && total > 0) void show(matches.text, counts, (current + by + total) % total).catch(setError)
  }

  if (!isOpen) return null
  return (
    <div role="search" className="absolute right-6 top-3 z-20 w-[30rem] max-w-[calc(100%-3rem)] rounded-xl border bg-popover p-1.5 shadow-lg">
      <div className="flex items-center gap-1">
        <Search className="ml-2 size-icon shrink-0 text-muted-foreground" />
        <input
          ref={field}
          autoFocus
          value={typed}
          aria-label={t(`find.kinds.${kind}`)}
          placeholder={t(`find.kinds.${kind}`)}
          onChange={(e) => setTyped(e.target.value)}
          onKeyDown={(e) => {
            if (isImeComposing(e)) return
            if (e.key === "Enter") step(e.shiftKey ? -1 : 1)
            if (e.key === "Escape") {
              e.stopPropagation()
              setIsOpen(false)
            }
          }}
          className="h-row-target min-w-0 flex-1 bg-transparent px-1 text-body outline-none placeholder:text-muted-foreground"
        />
        {typed.trim() && (
          <span className="shrink-0 px-1 text-label tabular-nums text-muted-foreground">
            {total === 0 ? t("find.none") : `${current + 1} / ${total}`}
          </span>
        )}
        <ModelButton
          size="row"
          label={t("find.kinds.meaning")}
          isPressed={isMeaning}
          canUse={canAsk || isMeaning}
          onUse={() => setKind(isMeaning ? "text" : "meaning")}
          model={<MeaningModel isIntroduced />}
        >
          <Lightbulb />
        </ModelButton>
        {(formulas.size > 0 || isLatex) && (
          <IconButton size="row" label={t("find.inFormulas")} aria-pressed={isLatex} onClick={() => setKind(isLatex ? "text" : "latex")}>
            <Sigma />
          </IconButton>
        )}
        <IconButton size="row" label={t("find.previous")} disabled={total === 0} onClick={() => step(-1)}>
          <ChevronUp />
        </IconButton>
        <IconButton size="row" label={t("find.next")} disabled={total === 0} onClick={() => step(1)}>
          <ChevronDown />
        </IconButton>
        <IconButton size="row" label={t("find.close")} onClick={() => setIsOpen(false)}>
          <X />
        </IconButton>
      </div>
      {isMeaning && isUnread && <p className="px-2 pb-1 text-label text-muted-foreground">{t("find.unreadMeaning")}</p>}
      {isMeaning && passages.length > 0 && (
        <ol aria-label={t("find.passages")} className="thin-scroll max-h-[45vh] space-y-0.5 overflow-y-auto border-t pt-1.5">
          {passages.map((passage, i) => (
            <li key={`${passage.page} ${i}`}>
              <button
                type="button"
                aria-current={i === current}
                onClick={() => showPassage(matches!.text, passages, i)}
                className={cn("w-full rounded-md px-3 py-2 text-left hover:bg-accent", i === current && "bg-accent")}
              >
                <span className="line-clamp-3 text-label">{passage.text}</span>
                <span className="mt-0.5 block text-label tabular-nums text-muted-foreground">{t("find.onPage", { page: passage.page })}</span>
              </button>
            </li>
          ))}
        </ol>
      )}
      {isLatex && isReadingFormulas && (
        <p className="px-2 pb-1 text-label tabular-nums text-muted-foreground">{t("find.readingFormulas", { read: pagesRead, all: pageCount })}</p>
      )}
      {isLatex && formulaError !== null && <Failure error={formulaError} className="px-2 pb-1 text-label" />}
      {isReading && kind === "text" && (
        <p className="px-2 pb-1 text-label tabular-nums text-muted-foreground">
          {t("find.reading", { read: scanned.length - unread, all: scanned.length })}
        </p>
      )}
      {scanError !== null && kind === "text" && <Failure error={scanError} className="px-2 pb-1 text-label" />}
      {error !== null && !(isReading && api.errorCode(error) === "no_text") && <Failure error={error} className="px-2 pb-1 text-label" />}
    </div>
  )
}
