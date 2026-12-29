import type { RefObject } from "react"
import { Tooltip } from "@base-ui/react/tooltip"
import { usePixelRatio } from "@/lib/device-pixels"
import { outputsOf } from "@/lib/extraction"
import type { Bounds, PageSize, DocumentLink } from "@/lib/types"
import { areaAt, useFloatAreas } from "@/lib/use-float-areas"
import { cn } from "@/lib/utils"
import { useReaderStore } from "@/stores/reader-store"
import { PaperInversion } from "./paper-inversion"
import { useRegionPicture } from "./region-picture"
import { GUTTER } from "./viewer-geometry"

const MAX_WIDTH_PX = 760
const MAX_SHARE_OF_WINDOW = 0.8
/**
 * How much of the page is shown from the place on, as a share of its width, where only the PDF tells: it stores where a
 * figure begins and not where it ends.
 */
const SHARE: Record<DocumentLink["kind"], number> = { figure: 0.6, table: 0.6, algorithm: 0.6, equation: 0.2 }

/** The part of the page that is shown for a figure, a table or an equation. */
export function shownFrom({ kind, target }: Pick<DocumentLink, "kind" | "target">, page: PageSize): Bounds {
  const h = Math.min(page.height, page.width * SHARE[kind])
  return { x: 0, y: Math.max(0, Math.min(target.y - GUTTER, page.height - h)), w: page.width, h }
}

interface Props {
  paperKey: string
  link: Pick<DocumentLink, "kind" | "target">
  /** The page that the link leads to. */
  page: PageSize
  scale: number
  invert: boolean
  anchor: RefObject<Element | null>
  side?: "bottom" | "left"
}

/** The figure, table or equation that a link or a row of a list leads to, next to it. */
export function LinkPreview(props: Props) {
  const { paperKey, link, page } = props
  const floats = useReaderStore((s) => outputsOf(s.paper).floats)
  const areas = useFloatAreas(paperKey, [link.target.page])
  return areas && <RegionPreview {...props} region={areaAt(link, floats, areas, page) ?? shownFrom(link, page)} />
}

function RegionPreview({ paperKey, link, region, scale, invert, anchor, side = "bottom" }: Props & { region: Bounds }) {
  const pixelRatio = usePixelRatio()
  const width = Math.min(region.w * scale, MAX_WIDTH_PX, (innerHeight * MAX_SHARE_OF_WINDOW * region.w) / region.h)

  const { ref, isDrawn } = useRegionPicture({
    paperKey,
    page: link.target.page,
    region,
    renderScale: (width / region.w) * pixelRatio,
  })

  return (
    <Tooltip.Root open>
      <Tooltip.Portal>
        <Tooltip.Positioner anchor={anchor} side={side} sideOffset={6} collisionPadding={8} className="pointer-events-none z-40">
          <Tooltip.Popup
            className={cn(invert ? "dark" : "light", "relative isolate overflow-hidden rounded-lg shadow-xl ring-1 ring-foreground/30", !isDrawn && "invisible")}
            style={{ width, aspectRatio: `${region.w} / ${region.h}`, background: "white" }}
          >
            <canvas ref={ref} width={0} height={0} className="size-full" />
            {invert && <PaperInversion paperKey={paperKey} page={link.target.page} view={region} />}
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}
