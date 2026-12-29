import { useEffect, useMemo, useState, type CSSProperties } from "react"
import { Formula } from "@/components/formula"
import { MarkdownContent } from "@/components/markdown"
import * as api from "@/lib/api"
import { FORMULA_BOX, NOTE_BAR, NOTE_BODY, NOTE_CARD, NOTE_TITLE, TEXT_BOX } from "@/lib/note-look"
import { PrintingContext } from "@/lib/printing"
import type { Settings, StickyNote, TextBox } from "@/lib/types"
import { cn } from "@/lib/utils"
import { BASE_FONT_SIZE_PX } from "@/stores/zoom-store"

const PX_PER_PT = 96 / 72
/** A sheet that is as high as what stands on it can be followed by an empty one. */
const SPARE_PX = 2

interface Notes {
  notes: StickyNote[]
  boxes: TextBox[]
  settings: Settings
}

const fail = (error: unknown) => void api.notesDrawn(null, api.errorMessage(error))

/** Every note of a paper on a sheet of its own, for a window that prints them. */
export function PrintedNotes({ paperKey }: { paperKey: string }) {
  const [read, setRead] = useState<Notes | null>(null)
  useEffect(() => {
    document.documentElement.style.fontSize = `${BASE_FONT_SIZE_PX}px`
    Promise.all([api.notes(paperKey), api.textBoxes(paperKey), api.settingsGet()]).then(([notes, boxes, settings]) => setRead({ notes, boxes, settings }), fail)
  }, [paperKey])
  return read && <Sheets paperKey={paperKey} {...read} />
}

function Sheets({ paperKey, notes, boxes: all, settings }: Notes & { paperKey: string }) {
  /** Texts that are longer than their box, as an AI app can make them. The core writes them to their end, which it cannot do with a formula. */
  const [tooLong, setTooLong] = useState<string[]>([])
  const boxes = useMemo(() => all.filter(({ id }) => !tooLong.includes(id)), [all, tooLong])
  const awaited = useMemo<Promise<unknown>[]>(() => [], [])
  const printing = useMemo(() => ({ paperKey, await: (drawn: Promise<unknown>) => void awaited.push(drawn) }), [paperKey, awaited])
  const width = Math.ceil(Math.max(1, ...notes.map(({ w }) => w), ...boxes.map(({ rect }) => rect.w)) * PX_PER_PT)
  const height = Math.ceil(Math.max(1, ...notes.map(({ h }) => h), ...boxes.map(({ rect }) => rect.h)) * PX_PER_PT) + SPARE_PX

  // The effects of the notes ran before this one.
  useEffect(() => {
    async function tell() {
      await Promise.all(awaited)
      await Promise.all([...document.images].map((image) => image.decode().catch(() => {})))
      // Only what is laid out asks for its fonts.
      void document.body.offsetHeight
      await document.fonts.ready
      const long = boxes.filter(({ id, rect, is_formula }) => !is_formula && (document.getElementById(id)?.offsetHeight ?? 0) > Math.ceil(rect.h)).map(({ id }) => id)
      if (long.length > 0) return setTooLong([...tooLong, ...long])
      await api.notesDrawn({ ids: [...notes, ...boxes].map(({ id }) => id), width, height }, null)
    }
    tell().catch(fail)
  }, [awaited, notes, boxes, width, height])

  return (
    <PrintingContext value={printing}>
      <style>{`
        @page { size: ${width}px ${height}px; margin: 0 }
        /* The dark scheme would paint the paper behind the notes dark. */
        :root { color-scheme: light !important }
        html, body, #root { height: auto; overflow: visible; background: none }
        * { print-color-adjust: exact }
      `}</style>
      {notes.map((note) => (
        <section key={note.id} className="overflow-hidden not-last:break-after-page" style={{ width, height: height - SPARE_PX }}>
          <div
            className={NOTE_CARD}
            style={
              {
                width: note.w,
                height: note.h,
                fontSize: settings.note_font_pt,
                transform: `scale(${PX_PER_PT})`,
                background: "var(--note-color)",
                "--note-color": settings.palette[note.color_id],
              } as CSSProperties
            }
          >
            <div className={NOTE_BAR}>
              <span className={NOTE_TITLE}>{note.title}</span>
            </div>
            <div className={cn(NOTE_BODY, "overflow-hidden")}>
              <MarkdownContent content={note.body} />
            </div>
          </div>
        </section>
      ))}
      {boxes.map(({ id, rect, text, is_formula, size_pt, color }) => (
        <section key={id} className="overflow-hidden not-last:break-after-page" style={{ width, height: height - SPARE_PX }}>
          <div id={id} className={is_formula ? FORMULA_BOX : TEXT_BOX} style={{ width: is_formula ? undefined : rect.w, fontSize: size_pt, transform: `scale(${PX_PER_PT})`, color: color ?? "black" }}>
            {is_formula ? <Formula latex={text} isDisplay /> : text}
          </div>
        </section>
      ))}
    </PrintingContext>
  )
}
