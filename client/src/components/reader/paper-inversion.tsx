import { memo, useId, useMemo } from "react"
import { isSame, regionsOf } from "@/lib/figure-regions"
import { outputsOf } from "@/lib/extraction"
import type { Bounds } from "@/lib/types"
import { useReaderStore } from "@/stores/reader-store"

interface Props {
  paperKey: string
  page: number
  /** The part of the page that is shown. */
  view: Bounds
}

/** The regions of a page that look the same in both modes, the one that is adjusted as it is now. */
function useFigures(paperKey: string, page: number): Bounds[] {
  const isOpen = useReaderStore((s) => s.paper?.paper_key === paperKey)
  const read = useReaderStore((s) => outputsOf(isOpen ? s.paper : null).figures)
  const edits = useReaderStore((s) => s.figureEdits)
  const fixing = useReaderStore((s) => (isOpen && s.fixing?.page === page ? s.fixing : null))
  const regions = useMemo(() => regionsOf(read, isOpen ? edits : []).filter((region) => region.page === page), [read, edits, isOpen, page])
  return useMemo(() => {
    const others = regions.filter(({ rect }) => !fixing?.before || !isSame(rect, fixing.before))
    return [...others.map(({ rect }) => rect), ...(fixing ? [fixing.region] : [])]
  }, [regions, fixing])
}

/**
 * Turns the colors of the raster below it around, except inside the figures. The raster is the same in both modes, so
 * nothing is drawn again when the mode changes.
 */
export const PaperInversion = memo(function PaperInversion({ paperKey, page, view }: Props) {
  const id = useId()
  const figures = useFigures(paperKey, page)
  const box = { x: view.x, y: view.y, width: view.w, height: view.h }
  return (
    <svg
      className="pointer-events-none absolute inset-0 size-full"
      viewBox={`${view.x} ${view.y} ${view.w} ${view.h}`}
      preserveAspectRatio="none"
      // The difference to white is the opposite color.
      style={{ mixBlendMode: "difference" }}
    >
      {figures.length > 0 && (
        <mask id={id} maskUnits="userSpaceOnUse" {...box}>
          <rect {...box} fill="white" />
          {figures.map(({ x, y, w, h }, i) => (
            <rect key={i} x={x} y={y} width={w} height={h} fill="black" />
          ))}
        </mask>
      )}
      <rect {...box} fill="white" mask={figures.length > 0 ? `url(#${id})` : undefined} />
    </svg>
  )
})
