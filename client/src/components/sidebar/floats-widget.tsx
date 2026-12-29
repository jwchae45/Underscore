import { memo, useRef, useState, type PointerEvent, type RefObject } from "react"
import { useTranslation } from "react-i18next"
import { LinkPreview } from "@/components/reader/link-preview"
import { outputsOf } from "@/lib/extraction"
import { isPaperInverted } from "@/lib/paper-rendering"
import type { Float } from "@/lib/types"
import { useSettings } from "@/stores/app-store"
import { useReaderStore } from "@/stores/reader-store"
import { ExtractionNotice } from "./extraction-notice"
import { rowUnder } from "./row-under"
import { EmptyWidget, ROW, WidgetFrame } from "./widget-frame"

/** The line as far as it goes, with a sign when the caption goes on in the next one. */
const begun = (start: string) => (/[.!?]$/.test(start) ? start : `${start.replace(/-$/, "")}…`)

/** Of its own, so that only the row under the pointer hears of the scale. */
function FloatPreview({ float: { kind, target }, anchor }: { float: Float; anchor: RefObject<Element | null> }) {
  const paper = useReaderStore((s) => s.paper)!
  const scale = useReaderStore((s) => s.scale)
  const invert = isPaperInverted(useSettings())
  return (
    <LinkPreview
      paperKey={paper.paper_key}
      link={{ kind, target }}
      page={paper.pages[target.page - 1]}
      scale={scale}
      invert={invert}
      anchor={anchor}
      side="left"
    />
  )
}

const FloatRow = memo(function FloatRow({ float, isPointed }: { float: Float; isPointed: boolean }) {
  const { label, start, target } = float
  const jumpTo = useReaderStore((s) => s.jumpTo)
  const row = useRef<HTMLDivElement>(null)
  return (
    <div ref={row} className={ROW}>
      <button
        type="button"
        onClick={() => jumpTo(target)}
        className="my-1 block w-full rounded-md py-2 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="block font-medium">{label}</span>
        {start && <span className="mt-0.5 line-clamp-2 text-label text-muted-foreground">{begun(start)}</span>}
      </button>
      {isPointed && <FloatPreview float={float} anchor={row} />}
    </div>
  )
})

/** The figures and tables of the paper, in its order. */
export function FloatsWidget() {
  const { t } = useTranslation()
  const paper = useReaderStore((s) => s.paper)
  const { floats } = outputsOf(paper)
  const [pointed, setPointed] = useState<number | null>(null)

  /** Beyond the last row the preview of that one stays. */
  function follow({ currentTarget: list, clientY }: PointerEvent<HTMLDivElement>) {
    const at = rowUnder(list, clientY, list.parentElement!.scrollTop)
    if (at !== null) setPointed(at)
  }

  return (
    <WidgetFrame widget="floats">
      <ExtractionNotice />
      {paper?.extraction?.error === null && floats.length === 0 && <EmptyWidget>{t("floats.none")}</EmptyWidget>}
      {floats.length > 0 && (
        <div className="min-h-full" onPointerMove={follow} onPointerLeave={() => setPointed(null)}>
          {floats.map((float, i) => (
            <FloatRow key={`${float.target.page} ${float.label}`} float={float} isPointed={i === pointed} />
          ))}
        </div>
      )}
    </WidgetFrame>
  )
}
