import { useTranslation } from "react-i18next"
import type { PageArea } from "@/lib/types"
import { useReaderStore } from "@/stores/reader-store"
import { frame, inColumn, type Metrics } from "./viewer-geometry"

interface Props {
  metrics: Metrics
  first: number
  last: number
  scale: number
  onAsk: (formula: PageArea) => void
}

/** The formulas that were found on the pages, to take the LaTeX of one. */
export function FormulaMarks({ metrics, first, last, scale, onAsk }: Props) {
  const { t } = useTranslation()
  const formulas = useReaderStore((s) => s.formulas)
  return [...formulas]
    .filter(([page]) => page >= first && page <= last)
    .flatMap(([page, found]) =>
      found.map(({ bounds }, i) => (
        <button
          key={`${page} ${i}`}
          type="button"
          data-overlay
          aria-label={t("formula.title")}
          onClick={() => onAsk({ page, area: bounds })}
          className="absolute cursor-pointer rounded-xs bg-violet-500/10 outline-1 outline-violet-500/70 hover:bg-violet-500/25 focus-visible:bg-violet-500/25"
          style={frame({ ...bounds, ...inColumn(metrics.pages[page - 1], bounds) }, scale)}
        />
      )),
    )
}
