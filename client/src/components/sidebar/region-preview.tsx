import { useLayoutEffect, useRef, useState } from "react"
import { PaperInversion } from "@/components/reader/paper-inversion"
import { useRegionPicture } from "@/components/reader/region-picture"
import { usePixelRatio } from "@/lib/device-pixels"
import { isPaperInverted } from "@/lib/paper-rendering"
import type { Bounds } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useSettings } from "@/stores/app-store"

const MAX_HEIGHT_PX = 320

interface Props {
  paperKey: string
  page: number
  region: Bounds
}

/** A part of a page, as wide as the list is. */
export function RegionPreview(props: Props) {
  const place = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState<number | null>(null)
  useLayoutEffect(() => setWidth(place.current!.clientWidth), [])
  return <div ref={place}>{width !== null && <RegionImage {...props} width={width} />}</div>
}

function RegionImage({ paperKey, page, region, width }: Props & { width: number }) {
  const invert = isPaperInverted(useSettings())
  const pixelRatio = usePixelRatio()
  const scale = Math.min(width / region.w, MAX_HEIGHT_PX / region.h)
  const { ref } = useRegionPicture({ paperKey, page, region, renderScale: scale * pixelRatio })
  return (
    <div
      className={cn(invert ? "dark" : "light", "relative isolate mx-auto overflow-hidden rounded-md ring-1 ring-foreground/20")}
      style={{ width: region.w * scale, height: region.h * scale, background: "white" }}
    >
      <canvas ref={ref} width={0} height={0} className="size-full" />
      {invert && <PaperInversion paperKey={paperKey} page={page} view={region} />}
    </div>
  )
}
