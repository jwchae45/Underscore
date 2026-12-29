import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { open, save } from "@tauri-apps/plugin-dialog"
import { FilePlus, FileSymlink, FileText, Loader2, Pencil, Star, Unlink } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Dropdown } from "@/components/ui/dropdown"
import { IconButton } from "@/components/ui/icon-button"
import { Input } from "@/components/ui/input"
import { Segmented } from "@/components/ui/segmented"
import * as api from "@/lib/api"
import { fileName } from "@/lib/pdf-files"
import type { Vocabulary, VocabularyConflict, Word } from "@/lib/types"
import { isSameWord, readKorean } from "@/lib/words"
import { useTranslationStore } from "@/stores/translation-store"
import { AddButton, EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"
import { WordConflictsDialog } from "./word-conflicts-dialog"
import { WordDialog } from "./word-dialog"

const TEXT_ONLY = [{ name: "Text", extensions: ["txt"] }]

/** The terms of the selected text, and the vocabulary of the user. */
export function TranslationWidget() {
  const { t } = useTranslation()
  const { isOn, isLoading, isWriting, terms, paperKey, error } = useTranslationStore()
  const [view, setView] = useState<"here" | "own" | "listed">("here")
  const [listed, setListed] = useState<Word[]>([])
  const [sought, setSought] = useState("")
  const [vocabulary, setVocabulary] = useState<Vocabulary>({ words: [], link: null })
  const [failure, setFailure] = useState<unknown>(null)
  const [edited, setEdited] = useState<{ word: Word | null } | null>(null)
  const [taken, setTaken] = useState<{ path: string; conflicts: VocabularyConflict[] } | null>(null)
  const { words, link } = vocabulary

  async function run(action: () => Promise<Vocabulary | void>) {
    setFailure(null)
    try {
      const changed = await action()
      if (changed) setVocabulary(changed)
    } catch (err) {
      setFailure(err)
    }
  }

  useEffect(() => {
    const read = () => void run(api.vocabulary)
    read()
    // Another program may have changed the file meanwhile.
    window.addEventListener("focus", read)
    return () => window.removeEventListener("focus", read)
  }, [])

  useEffect(() => {
    if (view === "listed" && listed.length === 0) void api.vocabularyListed().then(setListed, setFailure)
  }, [view, listed])

  const ownOf = (word: Word) => words.find((own) => isSameWord(own, word)) ?? words.find((own) => own.english === word.english) ?? null

  async function exportTo() {
    const path = await save({ defaultPath: "vocabulary.txt", filters: TEXT_ONLY })
    if (path) return api.vocabularyLink(path)
  }

  async function takeFrom(path: string | null) {
    if (!path) return
    const conflicts = await api.vocabularyConflicts(path)
    if (conflicts.length === 0) return api.vocabularyTake(path, [])
    setTaken({ path, conflicts })
  }

  const isSought = ({ english, korean }: Word) => `${english} ${korean}`.toLowerCase().includes(sought.trim().toLowerCase())
  const known = view === "listed" ? listed.filter(isSought) : terms.map(({ word }) => word)
  const shown = view === "own" ? words.map((word) => ({ word, own: word })) : known.map((word) => ({ word: ownOf(word) ?? word, own: ownOf(word) }))
  const name = link && fileName(link.path)

  return (
    <WidgetFrame
      widget="translation"
      actions={
        <>
          {(isLoading || isWriting) && <Loader2 className="mr-2 size-icon animate-spin text-muted-foreground" />}
          <Dropdown
            label={t("vocabulary.more")}
            isPlain
            hasNoArrow
            className="mx-0 text-muted-foreground [&_svg]:size-icon"
            sections={[
              [
                { label: t("vocabulary.export"), icon: FileSymlink, run: () => run(exportTo) },
                { label: t("vocabulary.take"), icon: FilePlus, run: () => run(async () => takeFrom(await open({ multiple: false, filters: TEXT_ONLY }))) },
              ],
              link ? [{ label: t("vocabulary.unlink"), icon: Unlink, run: () => run(api.vocabularyUnlink) }] : [],
            ]}
          >
            <FileText />
          </Dropdown>
        </>
      }
      add={<AddButton label={t("vocabulary.add")} onClick={() => setEdited({ word: null })} />}
      filter={
        <Segmented
          label={t("vocabulary.view")}
          value={view}
          onChange={setView}
          options={[
            { value: "here", label: t("vocabulary.here") },
            { value: "own", label: t("vocabulary.own") },
            { value: "listed", label: t("vocabulary.listed") },
          ]}
        />
      }
    >
      {view === "listed" && (
        <div className="px-4 pb-2">
          <Input type="search" value={sought} onChange={(e) => setSought(e.target.value)} aria-label={t("vocabulary.seek")} placeholder={t("vocabulary.seek")} />
        </div>
      )}
      {failure !== null && <Failure error={failure} className="px-4 py-2" />}
      {link && link.state !== "same" && (
        <div className="grid gap-2 px-4 py-2 text-body">
          <p className="break-words">{t(`vocabulary.${link.state}`, { name })}</p>
          <div className="flex flex-wrap gap-2">
            {link.state === "differs" && (
              <Button variant="outline" onClick={() => void run(() => takeFrom(link.path))}>{t("vocabulary.takeLinked")}</Button>
            )}
            <Button variant="outline" onClick={() => void run(() => api.vocabularyLink(link.path))}>
              {t(link.state === "differs" ? "vocabulary.writeLinked" : "vocabulary.writeAgain")}
            </Button>
          </div>
        </div>
      )}
      {view === "own" && link?.state === "same" && <p className="break-words px-4 py-2 text-label text-muted-foreground">{t("vocabulary.linked", { name })}</p>}
      {view === "own" && words.length === 0 && <EmptyWidget>{t("vocabulary.none")}</EmptyWidget>}
      {view === "here" && error === null && terms.length === 0 && !isWriting && (
        <EmptyWidget>{t(isLoading ? "translation.loading" : !isOn ? "translation.off" : paperKey ? "translation.noTerms" : "translation.select")}</EmptyWidget>
      )}
      <ul>
        {shown.map(({ word, own }, i) => (
          <li key={i} className={ROW}>
            <div className="flex items-start gap-1 py-1.5 text-body">
              <IconButton
                size="row"
                className="-ml-1.75 aria-pressed:bg-transparent"
                aria-pressed={own?.is_starred ?? false}
                label={t(own?.is_starred ? "vocabulary.unstar" : "vocabulary.star")}
                onClick={() => void run(() => api.vocabularyPut({ ...word, is_starred: !own?.is_starred }, own))}
              >
                <Star className={own?.is_starred ? "fill-current" : undefined} />
              </IconButton>
              <span className="w-2/5 shrink-0 select-text break-words py-1 font-medium">{word.english}</span>
              <span className="min-w-0 flex-1 select-text break-words py-1">{readKorean(word).korean || word.english}</span>
              <IconButton size="row" className={TO_EDGE} label={t("common.edit")} onClick={() => setEdited({ word })}>
                <Pencil />
              </IconButton>
            </div>
          </li>
        ))}
      </ul>
      {edited && (
        <WordDialog
          word={edited.word}
          onSave={async (word) => setVocabulary(await api.vocabularyPut(word, edited.word && ownOf(edited.word)))}
          onDelete={
            edited.word && ownOf(edited.word)
              ? async () => setVocabulary(await api.vocabularyRemove(ownOf(edited.word!)!))
              : undefined
          }
          onClose={() => setEdited(null)}
        />
      )}
      {taken && (
        <WordConflictsDialog
          conflicts={taken.conflicts}
          onDecide={async (decided) => setVocabulary(await api.vocabularyTake(taken.path, decided))}
          onClose={() => setTaken(null)}
        />
      )}
    </WidgetFrame>
  )
}
