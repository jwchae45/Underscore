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
  paper_key: string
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

/** `after` without what others than the user have changed, by the ids of the marks or the papers that the user has. */
function byUser(before: Marks, after: Marks, changed: Set<string>): Marks {
  const isOwn = (mark: Mark) => changed.has(mark.id) || changed.has(mark.paper_key)
  const of = <T extends Mark>(from: T[], to: T[]) => [...from.filter((mark) => !isOwn(mark)), ...to.filter(isOwn)]
  return {
    highlights: of(before.highlights, after.highlights),
    notes: of(before.notes, after.notes),
    captures: of(before.captures, after.captures),
    figureEdits: of(before.figureEdits, after.figureEdits),
    textBoxes: of(before.textBoxes, after.textBoxes),
  }
}

/** What the user has changed. Null when nothing is different. */
export function stepBetween(before: Marks, now: Marks, changed: Set<string>): Step | null {
  const after = byUser(before, now, changed)
  const forth = changes(before, after)
  return Object.values(forth).some((list) => list.length > 0) ? { back: changes(after, before), forth } : null
}
