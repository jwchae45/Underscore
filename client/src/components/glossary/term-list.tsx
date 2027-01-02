import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Pencil, Star } from "lucide-react"
import { IconButton } from "@/components/ui/icon-button"
import { useLongList } from "@/hooks/use-long-list"
import type { Word } from "@/lib/types"
import { cn } from "@/lib/utils"
import { staysEnglish, writtenAs } from "@/lib/words"
import { ownOf, useGlossaryStore } from "@/stores/glossary-store"
import { WordDialog } from "./word-dialog"

/** A term on one line, until it is measured. */
const USUAL_ROW_PX = 49

interface Props {
  terms: Word[]
  /** Of a row, for the room at its sides. */
  className: string
  /** Of the button at its end. */
  endClassName?: string
}

/** Terms to star and to change. One of the app that is changed becomes one of the user. */
export function TermList({ terms, className, endClassName }: Props) {
  const { t } = useTranslation()
  const words = useGlossaryStore((s) => s.vocabulary.words)
  const { run, put, remove } = useGlossaryStore()
  const [edited, setEdited] = useState<Word | null>(null)
  const [scroller, setScroller] = useState<HTMLElement | null>(null)
  const keyOf = (index: number) => `${index} ${terms[index].english}`
  const { list, indexes, measure, style } = useLongList<HTMLUListElement>({ scroller, count: terms.length, keyOf, usualRow: USUAL_ROW_PX })
  return (
    <div ref={(own) => setScroller(own?.closest<HTMLElement>(".overflow-y-auto") ?? null)}>
      <ul ref={list} style={style}>
        {indexes.map((index) => {
          const term = terms[index]
          const own = ownOf(term, words)
          const word = own ?? term
          const isStarred = own?.is_starred ?? false
          return (
            <li key={keyOf(index)} ref={measure} data-index={index} className={cn("flex items-start gap-1 py-1.5 text-body", className)}>
              <IconButton
                size="row"
                className="-ml-1.75 aria-pressed:bg-transparent"
                aria-pressed={isStarred}
                label={t(isStarred ? "glossary.unstar" : "glossary.star")}
                onClick={() => void run(() => put({ ...word, korean: writtenAs(word), is_starred: !isStarred }, word))}
              >
                <Star className={isStarred ? "fill-current" : undefined} />
              </IconButton>
              <span className="w-2/5 shrink-0 select-text break-words py-1 font-medium">{word.english}</span>
              <span className={cn("min-w-0 flex-1 select-text break-words py-1", staysEnglish(word) && "text-muted-foreground")}>{writtenAs(word)}</span>
              <IconButton size="row" className={endClassName} label={t("common.edit")} onClick={() => setEdited(word)}>
                <Pencil />
              </IconButton>
            </li>
          )
        })}
      </ul>
      {edited && (
        <WordDialog word={edited} onSave={(word) => put(word, edited)} onDelete={ownOf(edited, words) ? () => remove(edited) : undefined} onClose={() => setEdited(null)} />
      )}
    </div>
  )
}
