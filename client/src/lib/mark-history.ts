import type { Capture, FigureEdit, Highlight, MarkChanges, StickyNote, TextBox } from "./types"

/** The marks on one paper, as they are stored. */
export interface Marks {
  highlights: Highlight[]
  notes: StickyNote[]
  captures: Capture[]
  figureEdits: FigureEdit[]
  textBoxes: TextBox[]
}

/** One change of the user: what leads back to the marks before it, and what leads to those after it. */
export interface Step {
  back: MarkChanges
  forth: MarkChanges
}

interface Mark {
  id: string
  updated_at?: string
}

/** Without the time, which also moves when a mark was set to what it was. */
const contentOf = (mark: Mark) => JSON.stringify({ ...mark, updated_at: null })

/** The marks that are new or other in `to`, and the ids of those that are gone. */
function lead<T extends Mark>(from: T[], to: T[]) {
  const before = new Map(from.map((mark) => [mark.id, contentOf(mark)]))
  const kept = new Set(to.map((mark) => mark.id))
  return {
    put: to.filter((mark) => before.get(mark.id) !== contentOf(mark)),
    deleted: from.filter((mark) => !kept.has(mark.id)).map((mark) => mark.id),
  }
}

function changes(from: Marks, to: Marks): MarkChanges {
  const highlights = lead(from.highlights, to.highlights)
  const notes = lead(from.notes, to.notes)
  const captures = lead(from.captures, to.captures)
  const figureEdits = lead(from.figureEdits, to.figureEdits)
  const textBoxes = lead(from.textBoxes, to.textBoxes)
  return {
    highlights: highlights.put,
    notes: notes.put,
    captures: captures.put,
    deleted_highlights: highlights.deleted,
    deleted_notes: notes.deleted,
    deleted_captures: captures.deleted,
    figure_edits: figureEdits.put,
    deleted_figure_edits: figureEdits.deleted,
    text_boxes: textBoxes.put,
    deleted_text_boxes: textBoxes.deleted,
  }
}

/** Null when nothing is different. */
export function stepBetween(before: Marks, after: Marks): Step | null {
  const forth = changes(before, after)
  return Object.values(forth).some((list) => list.length > 0) ? { back: changes(after, before), forth } : null
}
