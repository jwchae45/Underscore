import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import * as api from "@/lib/api"
import type { CorrectedWords, ScannedPage } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useReaderStore } from "@/stores/reader-store"
import { frame, inColumn, type Metrics, type PageBox } from "./viewer-geometry"

interface Props {
  metrics: Metrics
  first: number
  last: number
  scale: number
}

/** The words of scanned pages that the correction reads in another way, to choose between the two readings. */
export function CorrectionMarks({ metrics, first, last, scale }: Props) {
  const scanned = useReaderStore((s) => s.scanned)
  return scanned
    .filter(({ page }) => page >= first && page <= last)
    .map((page) => <PageMarks key={page.page} scanned={page} box={metrics.pages[page.page - 1]} scale={scale} />)
}

function PageMarks({ scanned, box, scale }: { scanned: ScannedPage; box: PageBox; scale: number }) {
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const correctScan = useReaderStore((s) => s.correctScan)
  const [places, setPlaces] = useState<CorrectedWords[]>([])

  // The object of a page is a new one whenever it was read or corrected.
  useEffect(() => {
    if (!paperKey || scanned.model === null) return
    let isCurrent = true
    void api.ocrCorrections(paperKey, scanned.page).then((found) => isCurrent && setPlaces(found ?? []), () => {})
    return () => {
      isCurrent = false
    }
  }, [paperKey, scanned])

  return places.map((place, i) => (
    <Mark
      key={i}
      place={place}
      style={frame({ ...place.bounds, ...inColumn(box, place.bounds) }, scale)}
      onChange={() => void correctScan({ page: scanned.page, area: place.bounds }, !place.applies)}
    />
  ))
}

function Mark({ place: { read, corrected, applies }, style, onChange }: { place: CorrectedWords; style: React.CSSProperties; onChange: () => void }) {
  const { t } = useTranslation()
  const readings = [
    { name: t("correction.corrected"), words: corrected, isUsed: applies },
    { name: t("correction.read"), words: read, isUsed: !applies },
  ]
  return (
    <button
      type="button"
      data-overlay
      aria-pressed={applies}
      aria-label={`${read} → ${corrected}`}
      onClick={onChange}
      style={style}
      className={cn(
        "group absolute cursor-pointer rounded-xs outline-2 hover:z-10 focus-visible:z-10",
        applies ? "bg-sky-500/15 outline-sky-500" : "bg-amber-500/15 outline-amber-500 outline-dashed",
      )}
    >
      <span className="pointer-events-none invisible absolute bottom-full left-1/2 mb-1.5 grid -translate-x-1/2 grid-cols-[auto_auto] gap-x-3 gap-y-0.5 whitespace-nowrap rounded-md border bg-popover px-3 py-2 text-left text-body text-popover-foreground shadow-lg group-hover:visible group-focus-visible:visible">
        {readings.map(({ name, words, isUsed }) => (
          <span key={name} className={cn("contents", !isUsed && "text-muted-foreground")}>
            <span>{name}</span>
            <span className={cn(isUsed && "font-semibold")}>{words}</span>
          </span>
        ))}
      </span>
    </button>
  )
}
