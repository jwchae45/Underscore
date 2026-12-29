import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Pencil, Star } from "lucide-react"
import { IconButton } from "@/components/ui/icon-button"
import type { Word } from "@/lib/types"
import { cn } from "@/lib/utils"
import { readKorean } from "@/lib/words"
import { ownOf, useGlossaryStore } from "@/stores/glossary-store"
import { WordDialog } from "./word-dialog"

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
  return (
    <>
      <ul>
        {terms.map((term, i) => {
          const own = ownOf(term, words)
          const word = own ?? term
          const isStarred = own?.is_starred ?? false
          return (
            <li key={`${i} ${term.english}`} className={cn("flex items-start gap-1 py-1.5 text-body", className)}>
              <IconButton
                size="row"
                className="-ml-1.75 aria-pressed:bg-transparent"
                aria-pressed={isStarred}
                label={t(isStarred ? "glossary.unstar" : "glossary.star")}
                onClick={() => void run(() => put({ ...word, is_starred: !isStarred }, word))}
              >
                <Star className={isStarred ? "fill-current" : undefined} />
              </IconButton>
              <span className="w-2/5 shrink-0 select-text break-words py-1 font-medium">{word.english}</span>
              <span className="min-w-0 flex-1 select-text break-words py-1">{readKorean(word).korean || word.english}</span>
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
    </>
  )
}
