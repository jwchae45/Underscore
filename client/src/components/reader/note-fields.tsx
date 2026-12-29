import { useRef, useState, type KeyboardEvent, type SyntheticEvent } from "react"
import { useTranslation } from "react-i18next"
import { isImeComposing } from "@/lib/keyboard"
import { COLOR_IDS, type Palette } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useReader, useReaderStore, type NoteDraft, type ReaderStore } from "@/stores/reader-store"
import { InsertMenu, useInsertions, type Insertion } from "./insert-menu"

const INDENT = "    "

interface Props {
  draft: NoteDraft
  /** Which of the two editors the field belongs to. */
  editor: NoteDraft["editor"]
  className?: string
}

function onKeyDown(reader: ReaderStore, e: KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>) {
  if (isImeComposing(e)) return
  const { saveNoteDraft, cancelNoteDraft } = reader.getState()
  if (e.key === "Escape") cancelNoteDraft()
  if (e.key === "Enter" && e.shiftKey) {
    e.preventDefault()
    void saveNoteDraft()
  }
  if (e.key === "Tab" && !e.shiftKey && !e.ctrlKey && e.currentTarget instanceof HTMLTextAreaElement) {
    e.preventDefault()
    // The only way to insert text that leaves the field's own undo working.
    document.execCommand("insertText", false, INDENT)
  }
}

export function NoteTitleField({ draft, editor, className }: Props) {
  const { t } = useTranslation()
  const reader = useReader()
  const update = useReaderStore((s) => s.updateNoteDraft)
  return (
    <input
      value={draft.title}
      aria-label={t("notes.title")}
      onFocus={() => update({ editor })}
      onChange={(e) => update({ title: e.target.value })}
      onKeyDown={(e) => onKeyDown(reader, e)}
      className={className}
    />
  )
}

/** What is typed after a slash that begins a word, up to the caret. */
const commandAt = (text: string) => /(?:^|\s)\/([^\n/]*)$/.exec(text)?.[1] ?? null

export function NoteBodyField({ draft, editor, className }: Props) {
  const { t } = useTranslation()
  const reader = useReader()
  const update = useReaderStore((s) => s.updateNoteDraft)
  const field = useRef<HTMLTextAreaElement>(null)
  const [command, setCommand] = useState<string | null>(null)
  const [chosen, setChosen] = useState(0)
  const insertions = useInsertions(command)

  /** Typing moves the caret without a `select` event. */
  function look({ currentTarget: { value, selectionStart, selectionEnd } }: SyntheticEvent<HTMLTextAreaElement>) {
    const typed = selectionStart === selectionEnd ? commandAt(value.slice(0, selectionStart)) : null
    if (typed === command) return
    setCommand(typed)
    setChosen(0)
  }

  function insert({ text }: Insertion) {
    const { current } = field
    if (!current || command === null) return
    const caret = current.selectionStart
    current.focus()
    current.setSelectionRange(caret - command.length - 1, caret)
    document.execCommand("insertText", false, text)
    setCommand(null)
  }

  function onBodyKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (insertions.length === 0 || isImeComposing(e)) return onKeyDown(reader, e)
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) setChosen((chosen + step + insertions.length) % insertions.length)
    else if (e.key === "Enter" || (e.key === "Tab" && !e.ctrlKey)) insert(insertions[chosen])
    else if (e.key === "Escape") setCommand(null)
    else return onKeyDown(reader, e)
    e.preventDefault()
    e.stopPropagation()
  }

  return (
    <>
      <textarea
        ref={field}
        autoFocus={draft.editor === editor}
        value={draft.body}
        aria-label={t("notes.body")}
        placeholder={t("notes.bodyPlaceholder")}
        onFocus={() => update({ editor })}
        onBlur={() => setCommand(null)}
        onChange={(e) => {
          update({ body: e.target.value })
          look(e)
        }}
        onSelect={look}
        onKeyDown={onBodyKeyDown}
        className={cn("resize-none font-code", className)}
      />
      {insertions.length > 0 && <InsertMenu field={field} insertions={insertions} chosen={chosen} onChoose={insert} />}
    </>
  )
}

export function NoteColorField({ draft, palette }: { draft: NoteDraft; palette: Palette }) {
  const { t } = useTranslation()
  const update = useReaderStore((s) => s.updateNoteDraft)
  return COLOR_IDS.map((id, i) => (
    <button
      key={id}
      type="button"
      onClick={() => update({ colorId: id })}
      className={cn("size-[18px] rounded-full border border-black/10", draft.colorId === id && "ring-2 ring-foreground")}
      style={{ background: palette[id] }}
      aria-label={t("tools.color", { n: i + 1 })}
      aria-pressed={draft.colorId === id}
    />
  ))
}
