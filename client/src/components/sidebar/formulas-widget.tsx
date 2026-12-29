import { memo } from "react"
import { Copy, Loader2 } from "lucide-react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Formula } from "@/components/formula"
import { IconButton } from "@/components/ui/icon-button"
import type { Formula as FoundFormula } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useReaderStore } from "@/stores/reader-store"
import { useStartAtPage } from "./use-start-at-page"
import { EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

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

const FormulaRow = memo(function FormulaRow({ page, formula: { bounds, latex } }: { page: number; formula: FoundFormula }) {
  const { t } = useTranslation()
  const jumpTo = useReaderStore((s) => s.jumpTo)
  return (
    <div className={cn(ROW, "flex items-center gap-1")}>
      <button
        type="button"
        onClick={() => jumpTo({ page, y: bounds.y })}
        className="my-1 min-w-0 flex-1 rounded-md py-2 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="block text-label text-muted-foreground">{t("formulas.page", { page })}</span>
        {latex === null ? (
          <Loader2 className="my-1 size-icon animate-spin text-muted-foreground" aria-label={t("formula.reading")} />
        ) : (
          <Formula latex={latex} isDisplay className="thin-scroll block overflow-x-auto overflow-y-hidden" />
        )}
      </button>
      <IconButton size="row" label={t("formula.copy")} disabled={!latex} onClick={() => void navigator.clipboard.writeText(latex!)} className={TO_EDGE}>
        <Copy />
      </IconButton>
    </div>
  )
})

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
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const list = useStartAtPage(paperKey, rows.map(({ page }) => page))
  return (
    <WidgetFrame widget="formulas">
      {error !== null && <Failure error={error} className="px-4 py-2" />}
      {pages > 0 && !isSearched && error === null && (
        <p role="status" className="px-4 py-2 text-body tabular-nums text-muted-foreground">{t("formulas.searched", { done: formulas.size, all: pages })}</p>
      )}
      {pages > 0 && isSearched && rows.length === 0 && <EmptyWidget>{t("formulas.none")}</EmptyWidget>}
      <div ref={list}>
        {rows.map(({ page, formula }) => (
          <FormulaRow key={`${page} ${formula.bounds.x} ${formula.bounds.y}`} page={page} formula={formula} />
        ))}
      </div>
    </WidgetFrame>
  )
}
