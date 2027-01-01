import { memo, useState } from "react"
import { Loader2 } from "lucide-react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Formula } from "@/components/formula"
import { FormulaModel } from "@/components/settings/sections/fetched-models"
import { NotePicture } from "@/components/reader/note-picture"
import { CopyButton } from "@/components/ui/copy-button"
import { useLongList } from "@/hooks/use-long-list"
import type { Formula as FoundFormula } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useAppStore } from "@/stores/app-store"
import { useReader, useReaderStore } from "@/stores/reader-store"
import { firstFrom } from "./use-start-at-page"
import { EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

/** One line of a formula with its page, until it is measured. */
const USUAL_ROW_PX = 110

/** Down each column, and the columns from the left. Formulas above each other are in one column. */
function inReadingOrder(formulas: FoundFormula[]): FoundFormula[] {
  const columns: { right: number; formulas: FoundFormula[] }[] = []
  for (const formula of [...formulas].sort((a, b) => a.bounds.x - b.bounds.x)) {
    const { x, w } = formula.bounds
    const column = columns[columns.length - 1]
    if (column && x < column.right) {
      column.formulas.push(formula)
      column.right = Math.max(column.right, x + w)
    } else {
      columns.push({ right: x + w, formulas: [formula] })
    }
  }
  return columns.flatMap((column) => column.formulas.sort((a, b) => a.bounds.y - b.bounds.y))
}

interface RowProps {
  index: number
  /** Takes the element of the row, whose height the list needs. */
  measure: (row: HTMLElement | null) => void
  page: number
  formula: FoundFormula
}

const FormulaRow = memo(function FormulaRow({ index, measure, page, formula: { bounds, latex } }: RowProps) {
  const { t } = useTranslation()
  const jumpTo = useReaderStore((s) => s.jumpTo)
  return (
    <div ref={measure} data-index={index} className={cn(ROW, "flex items-center gap-1")}>
      <button
        type="button"
        onClick={() => jumpTo({ page, y: bounds.y })}
        className="my-1 min-w-0 flex-1 rounded-md py-2 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="block text-label text-muted-foreground">{t("formulas.page", { page })}</span>
        {latex === null ? (
          <Loader2 className="my-1 size-icon animate-spin text-muted-foreground" aria-label={t("formula.reading")} />
        ) : (
          <Formula
            latex={latex}
            isDisplay
            className="thin-scroll block overflow-x-auto overflow-y-hidden"
            undrawn={
              <span className="block max-w-full" style={{ width: `${bounds.w}pt` }}>
                <NotePicture page={page} region={bounds} label={t("formula.printed")} />
              </span>
            }
          />
        )}
      </button>
      <CopyButton label={t("formula.copy")} text={latex} className={TO_EDGE} />
    </div>
  )
})

const keyOf = ({ page, formula: { bounds } }: { page: number; formula: FoundFormula }) => `${page} ${bounds.x} ${bounds.y}`

/** The formulas of the paper that stand on a line of their own, in its order. */
export function FormulasWidget() {
  const { t } = useTranslation()
  const pages = useReaderStore((s) => s.paper?.pages.length ?? 0)
  const formulas = useReaderStore((s) => s.formulas)
  const error = useReaderStore((s) => s.formulaError)
  const rows = [...formulas]
    .sort(([a], [b]) => a - b)
    .flatMap(([page, found]) => inReadingOrder(found.filter((formula) => formula.is_display)).map((formula) => ({ page, formula })))
  const isSearched = formulas.size >= pages
  const isModelMissing = useAppStore((s) => s.formulaModel !== null && s.formulaModel.state !== "ready") && formulas.size === 0
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const reader = useReader()
  const [scroller, setScroller] = useState<HTMLElement | null>(null)
  const { list, indexes, measure, style } = useLongList<HTMLDivElement>({
    scroller,
    count: rows.length,
    keyOf: (index) => keyOf(rows[index]),
    usualRow: USUAL_ROW_PX,
    start: { of: paperKey, index: firstFrom(rows.map(({ page }) => page), reader.getState().currentPage) },
  })
  return (
    <WidgetFrame widget="formulas" scroller={setScroller}>
      {error !== null && <Failure error={error} className="px-4 py-2" />}
      {isModelMissing && (
        <div className="px-4 py-2">
          <FormulaModel />
        </div>
      )}
      {pages > 0 && !isSearched && !isModelMissing && error === null && (
        <p role="status" className="px-4 py-2 text-body tabular-nums text-muted-foreground">{t("formulas.searched", { done: formulas.size, all: pages })}</p>
      )}
      {pages > 0 && isSearched && rows.length === 0 && <EmptyWidget>{t("formulas.none")}</EmptyWidget>}
      <div ref={list} style={style}>
        {indexes.map((index) => (
          <FormulaRow key={keyOf(rows[index])} index={index} measure={measure} {...rows[index]} />
        ))}
      </div>
    </WidgetFrame>
  )
}
