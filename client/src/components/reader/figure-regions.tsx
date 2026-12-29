import { useMemo } from "react"
import { useTranslation } from "react-i18next"
import { outputsOf } from "@/lib/extraction"
import { regionsOf } from "@/lib/figure-regions"
import { useReaderStore } from "@/stores/reader-store"
import { frame, inColumn, type Metrics } from "./viewer-geometry"

/** The regions of images, to choose the one that is to be adjusted. */
export function FigureRegions({ metrics, first, last, scale }: { metrics: Metrics; first: number; last: number; scale: number }) {
  const { t } = useTranslation()
  const read = useReaderStore((s) => outputsOf(s.paper).figures)
  const edits = useReaderStore((s) => s.figureEdits)
  const setFixing = useReaderStore((s) => s.setFixing)
  const regions = useMemo(() => regionsOf(read, edits), [read, edits])
  return regions
    .filter(({ page }) => page >= first && page <= last)
    .map(({ page, rect, original, edit }) => (
      <button
        key={edit?.id ?? `${page} ${rect.x} ${rect.y} ${rect.w} ${rect.h}`}
        type="button"
        data-overlay
        aria-label={t("figures.adjust")}
        title={t("figures.adjust")}
        onClick={() => setFixing({ page, original, edit, before: rect, region: rect })}
        className="absolute cursor-pointer bg-sky-500/10 outline-2 outline-sky-500 hover:bg-sky-500/25 focus-visible:bg-sky-500/25"
        style={frame({ ...rect, ...inColumn(metrics.pages[page - 1], rect) }, scale)}
      />
    ))
}
