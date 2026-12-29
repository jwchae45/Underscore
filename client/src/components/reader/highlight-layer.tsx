import { memo, useEffect, useId, useState } from "react"
import { useReaderStore } from "@/stores/reader-store"
import { hasLatex } from "@/lib/formulas"
import { HIGHLIGHT_ALPHA } from "@/lib/highlight-paint"
import * as api from "@/lib/api"
import type { Bounds, Highlight, HighlightShape, Palette, ScannedPage } from "@/lib/types"


interface Ink {
  color: string
  opacity: number
}

/**
 * On black paper a pale color turns grey. The same hue is deep there instead, and no lighter than white text can be read
 * on. A grey stays a grey.
 */
const inkOf = (color: string, invert: boolean): Ink =>
  invert ? { color: `oklch(from ${color} 0.5 min(0.13, c * 3) h)`, opacity: 1 } : { color, opacity: HIGHLIGHT_ALPHA }

const rectPath = ({ x, y, w, h }: Bounds) => `M${x} ${y}h${w}v${h}h${-w}z`

function pathOf(shape: HighlightShape): string {
  if (shape.kind === "area") return rectPath(shape.rect)
  if (shape.kind === "text") return shape.quads.map(rectPath).join("")
  return shape.path.map((p, i) => `${i === 0 ? "M" : "L"}${p.x} ${p.y}`).join("")
}

function Mark({ shape, ink: { color, opacity } }: { shape: HighlightShape; ink: Ink }) {
  // One path for all the lines, so that lines which overlap are not painted twice.
  if (shape.kind !== "freeform") return <path d={pathOf(shape)} style={{ fill: color, fillOpacity: opacity }} />
  const { weight, nib } = shape.pen
  return (
    <path
      d={pathOf(shape)}
      fill="none"
      style={{ stroke: color, strokeOpacity: opacity }}
      strokeWidth={weight}
      strokeLinecap={nib}
      strokeLinejoin={nib === "round" ? "round" : "miter"}
    />
  )
}

interface Page {
  w: number
  h: number
}

interface Props {
  page: Page
  highlights: Highlight[]
  palette: Palette
  /** The highlight that is being made. */
  draft: HighlightShape | null
  draftColor: string
  invert: boolean
}

export const HighlightLayer = memo(function HighlightLayer({
  page,
  highlights,
  palette,
  draft,
  draftColor,
  invert,
}: Props) {
  return (
    <svg
      className="pointer-events-none absolute inset-0 size-full"
      viewBox={`0 0 ${page.w} ${page.h}`}
      preserveAspectRatio="none"
      // Multiplying leaves nothing to see on black paper.
      style={{ mixBlendMode: invert ? "screen" : "multiply" }}
    >
      {highlights.map((h) => (
        <Mark key={h.id} shape={h} ink={inkOf(palette[h.color_id], invert)} />
      ))}
      {draft && <Mark shape={draft} ink={inkOf(draftColor, invert)} />}
    </svg>
  )
})

interface ContourProps {
  page: Page
  shape: HighlightShape & { kind: "freeform" }
  color: string
  /** In points. */
  width: number
}

/** A line around what a pen has painted. A line along its path would look like struck out text. */
function StrokeContour({ page, shape, color, width }: ContourProps) {
  const id = useId()
  const { weight, nib } = shape.pen
  const stroke = {
    d: pathOf(shape),
    fill: "none",
    strokeLinecap: nib,
    strokeLinejoin: nib === "round" ? ("round" as const) : ("miter" as const),
  }
  return (
    <>
      <mask id={id} maskUnits="userSpaceOnUse" x={0} y={0} width={page.w} height={page.h}>
        <rect width={page.w} height={page.h} fill="white" />
        <path {...stroke} stroke="black" strokeWidth={weight} />
      </mask>
      <path {...stroke} stroke={color} strokeWidth={weight + 2 * width} mask={`url(#${id})`} />
    </>
  )
}

interface OutlineProps {
  page: Page
  shape: HighlightShape
  /** Pixels per point. */
  scale: number
  invert: boolean
  /** Selected ones are dashed, those that are pointed at in the list are bold. */
  isPointed?: boolean
}

export function HighlightOutline({ page, shape, scale, invert, isPointed }: OutlineProps) {
  const color = invert ? "white" : "black"
  const width = isPointed ? 2 : 1
  return (
    <svg
      className="pointer-events-none absolute inset-0 size-full"
      viewBox={`0 0 ${page.w} ${page.h}`}
      preserveAspectRatio="none"
    >
      {shape.kind === "freeform" ? (
        <StrokeContour page={page} shape={shape} color={color} width={width / scale} />
      ) : (
        <path
          d={pathOf(shape)}
          fill="none"
          stroke={color}
          strokeDasharray={isPointed ? undefined : "3 2"}
          strokeWidth={width}
          vectorEffect="non-scaling-stroke"
        />
      )}
    </svg>
  )
}

export function SelectedText({ page, bands }: { page: Page; bands: Bounds[] }) {
  return (
    <svg
      className="pointer-events-none absolute inset-0 size-full"
      viewBox={`0 0 ${page.w} ${page.h}`}
      preserveAspectRatio="none"
    >
      <path d={bands.map(rectPath).join("")} fill="Highlight" fillOpacity={HIGHLIGHT_ALPHA} />
    </svg>
  )
}

interface FoundTextProps {
  paperKey: string
  /** The page when it has no letters of its own. It is searched again for every new object. */
  scan: ScannedPage | null
  page: Page & { page: number }
  text: string
  /** Which one on this page is the current one. */
  current: number | null
}

export function FoundText({ paperKey, scan, page, text, current }: FoundTextProps) {
  const [matches, setMatches] = useState<Bounds[][]>([])
  const kind = useReaderStore((s) => s.matches?.kind ?? "text")
  const passages = useReaderStore((s) => s.matches?.passages)
  const formulas = useReaderStore((s) => s.formulas.get(page.page))

  useEffect(() => {
    if (kind === "meaning") return setMatches((passages ?? []).filter((one) => one.page === page.page).map(({ bounds }) => bounds))
    if (kind === "latex") return setMatches((formulas ?? []).filter(({ latex }) => hasLatex(latex, text)).map(({ bounds }) => [bounds]))
    let isCurrent = true
    // What fails here fails in the search too, which shows it.
    void api.findOnPage(paperKey, text, page.page).then((found) => isCurrent && setMatches(found), () => {})
    return () => {
      isCurrent = false
    }
  }, [paperKey, scan, page.page, text, kind, passages, kind === "latex" && formulas])

  return (
    <svg
      className="pointer-events-none absolute inset-0 size-full"
      viewBox={`0 0 ${page.w} ${page.h}`}
      preserveAspectRatio="none"
    >
      {/* Whole passages would look like highlights, and the list shows where the others are. */}
      {kind !== "meaning" && <path d={matches.flat().map(rectPath).join("")} className="fill-amber-400" fillOpacity={HIGHLIGHT_ALPHA} />}
      <path
        d={(current === null ? [] : (matches[current] ?? [])).map(rectPath).join("")}
        className="fill-orange-500 stroke-orange-600"
        fillOpacity={HIGHLIGHT_ALPHA}
        strokeWidth={2}
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  )
}
