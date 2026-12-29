import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Trash2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import type { Word } from "@/lib/types"
import { readKorean, writeKorean } from "@/lib/words"

interface Props {
  /** What to begin with, null for a new term. */
  word: Word | null
  onSave: (word: Word) => Promise<void>
  /** Absent when the term is not in the vocabulary. */
  onDelete?: () => Promise<void>
  onClose: () => void
}

export function WordDialog({ word, onSave, onDelete, onClose }: Props) {
  const { t } = useTranslation()
  const [english, setEnglish] = useState(word?.english ?? "")
  const [korean, setKorean] = useState(word ? readKorean(word).korean : "")
  const [stays, setStays] = useState(word ? readKorean(word).stays : false)
  const [error, setError] = useState<unknown>(null)
  const [isBusy, setIsBusy] = useState(false)
  const canSave = english.trim() !== "" && (stays || korean.trim() !== "") && !isBusy

  async function run(action: () => Promise<void>) {
    setIsBusy(true)
    setError(null)
    try {
      await action()
      onClose()
    } catch (err) {
      setError(err)
      setIsBusy(false)
    }
  }

  const save = () => run(() => onSave({ english: english.trim(), korean: writeKorean(english.trim(), korean.trim(), stays), is_starred: word?.is_starred ?? false }))

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t(word ? "vocabulary.edit" : "vocabulary.add")}</DialogTitle>
        </DialogHeader>
        <form
          id="word"
          className="grid gap-3"
          onSubmit={(e) => {
            e.preventDefault()
            if (canSave) void save()
          }}
        >
          <div className="grid gap-1.5">
            <Label htmlFor="word-english">{t("vocabulary.english")}</Label>
            <Input id="word-english" autoFocus value={english} onChange={(e) => setEnglish(e.target.value)} />
          </div>
          <div className="grid gap-1.5">
            <Label htmlFor="word-korean">{t(stays ? "vocabulary.sound" : "vocabulary.korean")}</Label>
            <Input id="word-korean" value={korean} onChange={(e) => setKorean(e.target.value)} />
          </div>
          <div className="flex items-center gap-2">
            <Checkbox id="word-stays" label={t("vocabulary.stays")} checked={stays} onChange={(e) => setStays(e.target.checked)} />
            <Label htmlFor="word-stays">{t("vocabulary.stays")}</Label>
          </div>
          {error !== null && <Failure error={error} />}
        </form>
        <DialogFooter>
          {onDelete && (
            <Button variant="destructive" disabled={isBusy} onClick={() => void run(onDelete)} className="sm:mr-auto">
              <Trash2 className="mr-1 size-icon" />
              {t("common.delete")}
            </Button>
          )}
          <Button variant="outline" disabled={isBusy} onClick={onClose}>{t("common.cancel")}</Button>
          <Button type="submit" form="word" disabled={!canSave}>{t("common.save")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
