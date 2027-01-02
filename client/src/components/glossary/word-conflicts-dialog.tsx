import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import type { VocabularyConflict, Word } from "@/lib/types"
import { writtenAs } from "@/lib/words"

type Choice = "mine" | "theirs" | "both" | "write"
const CHOICES: Choice[] = ["mine", "theirs", "both", "write"]

interface Props {
  conflicts: VocabularyConflict[]
  onDecide: (words: Word[]) => Promise<void>
  onClose: () => void
}

const koreanOf = (words: Word[]) => words.map(writtenAs).join(", ")

/** Asks for each term that two vocabularies translate differently what to keep. */
export function WordConflictsDialog({ conflicts, onDecide, onClose }: Props) {
  const { t } = useTranslation()
  const [choices, setChoices] = useState<(Choice | null)[]>(conflicts.map(() => null))
  const [texts, setTexts] = useState(conflicts.map(() => ""))
  const [error, setError] = useState<unknown>(null)
  const [isBusy, setIsBusy] = useState(false)
  const isDecided = choices.every((choice, i) => choice !== null && (choice !== "write" || texts[i].trim() !== ""))

  const change = <V,>(values: V[], at: number, value: V) => values.map((old, i) => (i === at ? value : old))

  function kept({ own, other }: VocabularyConflict, i: number): Word[] {
    const is_starred = [...own, ...other].some((word) => word.is_starred)
    const words = {
      mine: own,
      theirs: other,
      both: [...own, ...other],
      write: [{ english: own[0].english, korean: texts[i].trim(), is_starred }],
    }[choices[i]!]
    return words.map((word) => ({ ...word, is_starred }))
  }

  async function apply() {
    setIsBusy(true)
    setError(null)
    try {
      await onDecide(conflicts.flatMap(kept))
      onClose()
    } catch (err) {
      setError(err)
      setIsBusy(false)
    }
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("glossary.conflicts")}</DialogTitle>
          <DialogDescription>{t("glossary.conflictsHint")}</DialogDescription>
        </DialogHeader>
        <div className="thin-scroll -mx-1 grid max-h-[60vh] gap-5 overflow-y-auto px-1">
          {conflicts.map((conflict, i) => (
            <fieldset key={i} className="grid gap-1">
              <legend className="mb-1 text-body font-medium">{conflict.own[0].english}</legend>
              {CHOICES.map((choice) => (
                <label key={choice} className="flex min-h-row-target items-center gap-2.5 rounded-md px-2 text-body hover:bg-accent">
                  <input
                    type="radio"
                    name={`conflict-${i}`}
                    checked={choices[i] === choice}
                    onChange={() => setChoices(change(choices, i, choice))}
                    className="size-4 shrink-0 accent-foreground"
                  />
                  <span className="w-32 shrink-0 text-muted-foreground">{t(`glossary.${choice}`)}</span>
                  {choice === "mine" && <span className="min-w-0 break-words">{koreanOf(conflict.own)}</span>}
                  {choice === "theirs" && <span className="min-w-0 break-words">{koreanOf(conflict.other)}</span>}
                  {choice === "write" && (
                    <Input
                      aria-label={t("glossary.korean")}
                      value={texts[i]}
                      onFocus={() => setChoices(change(choices, i, choice))}
                      onChange={(e) => setTexts(change(texts, i, e.target.value))}
                    />
                  )}
                </label>
              ))}
            </fieldset>
          ))}
        </div>
        {error !== null && <Failure error={error} />}
        <DialogFooter>
          <Button variant="outline" disabled={isBusy} onClick={onClose}>{t("common.cancel")}</Button>
          <Button disabled={!isDecided || isBusy} onClick={() => void apply()}>{t("glossary.apply")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
