/** Marks the part of a row that unfolds below the rest of it. */
export const FOLD = { "data-fold": "" }

const height = (element: Element | null) => element?.getBoundingClientRect().height ?? 0

/**
 * The row that would be under a point of the screen if every row was folded and the list was scrolled to `scrollTop`, so
 * that the way to the next row is as long as a folded one. Null above and below the rows, which are the children of `list`.
 */
export function rowUnder(list: Element, y: number, scrollTop: number): number | null {
  let end = list.getBoundingClientRect().top + list.parentElement!.scrollTop - scrollTop
  if (y < end) return null
  const at = [...list.children].findIndex((row) => {
    end += height(row) - height(row.querySelector("[data-fold]"))
    return y < end
  })
  return at < 0 ? null : at
}
