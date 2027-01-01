import { memo, useRef, useState, type CSSProperties, type FocusEvent, type PointerEvent } from "react"
import { useTranslation } from "react-i18next"
import { EyeOff } from "lucide-react"
import { isTextInput } from "@/lib/keyboard"
import { noteMenu } from "@/lib/mark-menus"
import { openMenu } from "@/stores/context-menu-store"
import { MarkdownContent } from "@/components/markdown"
import * as api from "@/lib/api"
import { NOTE_BAR, NOTE_BODY, NOTE_CARD, NOTE_TITLE } from "@/lib/note-look"
import type { Bounds, Palette, Point, StickyNote } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useSettings } from "@/stores/app-store"
import { useReader, useReaderStore } from "@/stores/reader-store"
import { NoteBodyField, NoteColorField, NoteTitleField } from "./note-fields"

const NOTE_MIN_W = 90
const NOTE_MIN_H = 60

interface CardProps {
  palette: Palette
  scale: number
  toDocument: (x: number, y: number) => Point
}

interface LayerProps extends CardProps {
  /** The visible ones, and a hidden one while it is pointed at in the list. */
  notes: StickyNote[]
  pointedId: string | null
}

export function StickyNoteLayer({ notes, pointedId, ...props }: LayerProps) {
  return notes.map((note) => <NoteCard key={note.id} note={note} isPointed={note.id === pointedId} {...props} />)
}

/** Laid out in points and scaled with the page, so that its text is as large as in an exported file. */
const NoteCard = memo(function NoteCard({ note, isPointed, palette, scale, toDocument }: CardProps & { note: StickyNote; isPointed: boolean }) {
  const { t } = useTranslation()
  const reader = useReader()
  const draft = useReaderStore((s) => (s.noteDraft?.id === note.id ? s.noteDraft : null))
  const order = useReaderStore((s) => s.raisedNotes.indexOf(note.id) + 1)
  const raisedCount = useReaderStore((s) => s.raisedNotes.length)
  const raise = useReaderStore((s) => s.raiseNote)
  const reloadMarks = useReaderStore((s) => s.reloadMarks)
  const editNote = useReaderStore((s) => s.editNote)
  const saveDraft = useReaderStore((s) => s.saveNoteDraft)
  const { note_font_pt: noteFontPt } = useSettings()
  const [held, setHeld] = useState<Bounds | null>(null)
  const grip = useRef<{ from: Point; to: Bounds | null } | null>(null)

  const { x, y, w, h } = held ?? note
  const isEditing = draft?.editor === "card"
  const title = draft?.title ?? note.title
  const body = draft?.body ?? note.body

  const grab = (kind: "move" | "resize") => ({
    onPointerDown: (e: PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0 || e.target !== e.currentTarget) return
      e.currentTarget.setPointerCapture(e.pointerId)
      grip.current = { from: toDocument(e.clientX, e.clientY), to: null }
    },
    onPointerMove: (e: PointerEvent<HTMLDivElement>) => {
      if (!grip.current) return
      const at = toDocument(e.clientX, e.clientY)
      const dx = at.x - grip.current.from.x
      const dy = at.y - grip.current.from.y
      const to =
        kind === "move"
          ? { x: note.x + dx, y: note.y + dy, w: note.w, h: note.h }
          : { x: note.x, y: note.y, w: Math.max(NOTE_MIN_W, note.w + dx), h: Math.max(NOTE_MIN_H, note.h + dy) }
      grip.current.to = to
      setHeld(to)
    },
    onLostPointerCapture: () => {
      const to = grip.current?.to
      grip.current = null
      if (to) void store(kind, to)
    },
  })

  async function store(kind: "move" | "resize", { x, y, w, h }: Bounds) {
    try {
      await (kind === "move" ? api.moveNote(note.id, { x, y }) : api.resizeNote(note.id, w, h))
      await reloadMarks()
    } finally {
      setHeld(null)
    }
  }

  /** A note that is typed in is stored when the focus goes elsewhere, like the memo of a highlight. */
  function onBlur(e: FocusEvent<HTMLDivElement>) {
    if (!isEditing || e.currentTarget.contains(e.relatedTarget)) return
    // To another window, a menu for the text, or the other editor of the same draft.
    const isKept = !document.hasFocus() || e.relatedTarget?.closest("[role=menu], [data-note-form]")
    if (!isKept) void saveDraft()
  }

  async function hide() {
    if (isEditing) await saveDraft()
    await api.setNoteVisible(note.id, false)
    await reloadMarks()
  }

  return (
    <div
      data-overlay
      data-note={note.id}
      className={cn(
        NOTE_CARD,
        "absolute shadow-lg",
        isPointed && "outline-2 outline-black dark:outline-white",
        !note.visible && "pointer-events-none opacity-50",
      )}
      style={
        {
          left: x * scale,
          top: y * scale,
          width: w,
          height: h,
          fontSize: noteFontPt,
          transform: `scale(${scale})`,
          // Above every note that was raised.
          zIndex: isPointed ? raisedCount + 1 : order,
          background: "var(--note-color)",
          "--note-color": palette[draft?.colorId ?? note.color_id],
        } as CSSProperties
      }
      onBlur={onBlur}
      onPointerDown={() => raise(note.id)}
      onDoubleClick={() => !isEditing && editNote(note, "card")}
      onContextMenu={(e) => !isTextInput(e.target) && openMenu(e, noteMenu(reader, note, "card", t))}
    >
      <div
        className={cn(NOTE_BAR, "cursor-grab active:cursor-grabbing")}
        {...grab("move")}
      >
        {draft && isEditing ? (
          <NoteTitleField
            draft={draft}
            editor="card"
            className="min-w-0 flex-1 select-text rounded-[2px] bg-background px-[0.3em] font-semibold outline-none"
          />
        ) : (
          <span className={cn(NOTE_TITLE, "pointer-events-none")}>{title}</span>
        )}
        <button
          type="button"
          onClick={() => void hide()}
          onDoubleClick={(e) => e.stopPropagation()}
          title={t("notes.hide")}
          aria-label={t("notes.hide")}
          className="flex size-[20px] shrink-0 items-center justify-center rounded-[4px] opacity-70 hover:bg-black/10 hover:opacity-100"
        >
          <EyeOff className="size-[14px]" />
        </button>
      </div>
      {draft && isEditing ? (
        <>
          <NoteBodyField
            draft={draft}
            editor="card"
            className="thin-scroll min-h-0 flex-1 select-text bg-background px-[8px] py-[6px] outline-none"
          />
          <div className="flex shrink-0 items-center gap-[6px] px-[8px] py-[5px]">
            <NoteColorField draft={draft} palette={palette} />
          </div>
        </>
      ) : (
        <div className={cn(NOTE_BODY, "thin-scroll cursor-text select-text overflow-auto")}>
          {body.trim() ? (
            <MarkdownContent content={body} />
          ) : (
            <span className="text-muted-foreground">{t("notes.empty")}</span>
          )}
        </div>
      )}
      <div
        className="absolute bottom-0 right-0 size-(--scrollbar-size) cursor-nwse-resize bg-black/40"
        {...grab("resize")}
      />
    </div>
  )
})
