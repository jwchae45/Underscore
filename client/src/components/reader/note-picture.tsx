import { useEffect, useLayoutEffect, useRef, useState } from "react"
import { usePixelRatio } from "@/lib/device-pixels"
import type { NoteRegion } from "@/lib/note-regions"
import { putOn, showRegionPicture } from "@/lib/page-picture"
import { usePrinting, type Printing } from "@/lib/printing"
import { useReaderStore } from "@/stores/reader-store"
import { useRegionPicture } from "./region-picture"

/** Dots per point of a picture that is printed. */
const PRINTED_SCALE = 300 / 72

/** A part of the paper in the text of a note, as wide as the text at most. */
export function NotePicture(props: NoteRegion & { label: string }) {
  const printing = usePrinting()
  return printing ? <PrintedPicture {...props} printing={printing} /> : <ShownPicture {...props} />
}

function PrintedPicture({ page, region, label, printing }: NoteRegion & { label: string; printing: Printing }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const { current } = canvas
    if (!current) return
    const scale = (current.offsetWidth / region.w) * PRINTED_SCALE
    printing.await(showRegionPicture(printing.paperKey, page, region, scale, (image) => putOn(current, image)))
  }, [page, region, printing])
  return (
    <canvas
      ref={canvas}
      role="img"
      aria-label={label}
      width={0}
      height={0}
      className="block w-full rounded-[2px] bg-white"
      style={{ aspectRatio: `${region.w} / ${region.h}` }}
    />
  )
}

function ShownPicture({ page, region, label }: NoteRegion & { label: string }) {
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const place = useRef<HTMLSpanElement>(null)
  const [width, setWidth] = useState<number | null>(null)
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width))
    observer.observe(place.current!)
    return () => observer.disconnect()
  }, [])
  return (
    <span ref={place} role="img" aria-label={label} title={label} className="block w-full overflow-hidden rounded-[2px] bg-white" style={{ aspectRatio: `${region.w} / ${region.h}` }}>
      {paperKey && width !== null && width > 0 && <Drawn paperKey={paperKey} page={page} region={region} width={width} />}
    </span>
  )
}

function Drawn({ paperKey, page, region, width }: NoteRegion & { paperKey: string; width: number }) {
  // The note grows with the pages.
  const scale = useReaderStore((s) => s.scale)
  const renderScale = (width / region.w) * scale * usePixelRatio()
  const { ref } = useRegionPicture({ paperKey, page, region, renderScale, settleMs: 200 })
  return <canvas ref={ref} width={0} height={0} className="size-full" />
}
