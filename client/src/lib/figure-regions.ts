import type { Bounds, Figure, FigureEdit } from "./types"

/** A part of a page that looks the same when the paper is inverted. */
export interface FigureRegion {
  page: number
  rect: Bounds
  /** As it was read from the PDF, null when the user drew it. */
  original: Bounds | null
  edit: FigureEdit | null
}

export const isSame = (a: Bounds, b: Bounds) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h

/** The regions that were read, with what the user made of them. */
export function regionsOf(figures: Figure[], edits: FigureEdit[]): FigureRegion[] {
  const isEdited = ({ page, bounds }: Figure) =>
    edits.some((edit) => edit.page === page && edit.original !== null && isSame(edit.original, bounds))
  return [
    ...figures.filter((figure) => !isEdited(figure)).map(({ page, bounds }) => ({ page, rect: bounds, original: bounds, edit: null })),
    ...edits.flatMap((edit) => (edit.rect ? [{ page: edit.page, rect: edit.rect, original: edit.original, edit }] : [])),
  ]
}
