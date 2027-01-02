import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, NotebookText, Star } from "lucide-react"
import { Failure } from "@/components/failure"
import { GlossaryDialog } from "@/components/glossary/glossary-dialog"
import { TermList } from "@/components/glossary/term-list"
import { IconButton } from "@/components/ui/icon-button"
import { Input } from "@/components/ui/input"
import { Segmented } from "@/components/ui/segmented"
import * as api from "@/lib/api"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import type { Word } from "@/lib/types"
import { allTerms, isSought, ownOf, useGlossaryStore } from "@/stores/glossary-store"
import { useReaderStore } from "@/stores/reader-store"
import { useTranslationStore } from "@/stores/translation-store"
import { EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

/** The terms of the page that is read, or all of them. */
export function TranslationWidget() {
  const { t } = useTranslation()
  const { isLoading, isWriting } = useTranslationStore()
  const { vocabulary, listed, error, read, setOpen } = useGlossaryStore()
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const page = useReaderStore((s) => s.currentPage)
  const [view, setView] = useState<"page" | "all">("page")
  const [onPage, setOnPage] = useState<Word[] | null>(null)
  const [isStarredFirst, setStarredFirst] = useState(() => loadPrefs().starredFirst)
  const [sought, setSought] = useState("")
  const [failure, setFailure] = useState<unknown>(null)

  useEffect(() => {
    void read()
    // Another program may have changed the file meanwhile.
    window.addEventListener("focus", read)
    return () => window.removeEventListener("focus", read)
  }, [read])

  useEffect(() => {
    if (!paperKey || view !== "page") return
    let isCurrent = true
    api.pageTerms(paperKey, page).then(
      (terms) => {
        if (!isCurrent) return
        setOnPage(terms.map(({ word }) => word))
        setFailure(null)
      },
      (err) => isCurrent && setFailure(err),
    )
    return () => {
      isCurrent = false
    }
    // A term that is added may stand on the page.
  }, [paperKey, page, view, vocabulary])

  function toggleStarred() {
    savePrefs({ starredFirst: !isStarredFirst })
    setStarredFirst(!isStarredFirst)
  }

  const isStarred = (word: Word) => ownOf(word, vocabulary.words)?.is_starred ?? false
  const terms = view === "page" ? (onPage ?? []) : allTerms(vocabulary, listed).filter((word) => isSought(word, sought))
  // The others keep their order.
  const shown = isStarredFirst ? [...terms.filter(isStarred), ...terms.filter((word) => !isStarred(word))] : terms
  const failed = error ?? (view === "page" ? failure : null)

  return (
    <WidgetFrame
      widget="translation"
      actions={
        <>
          {(isLoading || isWriting) && <Loader2 className="mr-2 size-icon animate-spin text-muted-foreground" />}
          <IconButton hasNoTooltip label={t("glossary.starredFirst")} aria-pressed={isStarredFirst} onClick={toggleStarred}>
            <Star className={isStarredFirst ? "fill-current" : undefined} />
          </IconButton>
          <IconButton label={t("glossary.open")} onClick={() => setOpen(true)}>
            <NotebookText />
          </IconButton>
        </>
      }
      filter={
        <Segmented
          label={t("glossary.view")}
          value={view}
          onChange={setView}
          options={[
            { value: "page", label: t("glossary.page") },
            { value: "all", label: t("glossary.all") },
          ]}
        />
      }
    >
      {view === "all" && (
        <div className="px-4 pb-2">
          <Input type="search" value={sought} onChange={(e) => setSought(e.target.value)} aria-label={t("glossary.seek")} placeholder={t("glossary.seek")} />
        </div>
      )}
      {failed !== null && <Failure error={failed} className="px-4 py-2" />}
      {failed === null && shown.length === 0 && (view === "all" || onPage !== null) && <EmptyWidget>{t(view === "page" ? "glossary.noneOnPage" : "glossary.none")}</EmptyWidget>}
      <TermList terms={shown} className={ROW} endClassName={TO_EDGE} />
      <GlossaryDialog />
    </WidgetFrame>
  )
}
