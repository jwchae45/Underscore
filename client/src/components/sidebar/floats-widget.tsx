import { memo, useRef, useState, type PointerEvent, type RefObject } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, ScanSearch } from "lucide-react"
import { Failure } from "@/components/failure"
import { LinkPreview } from "@/components/reader/link-preview"
import { isPaperInverted } from "@/lib/paper-rendering"
import type { Float } from "@/lib/types"
import { findFloatsAgain, useFloats, useFloatSearch } from "@/lib/use-float-areas"
import { useAppStore, useSettings } from "@/stores/app-store"
import { useReaderStore } from "@/stores/reader-store"
import { IconButton } from "@/components/ui/icon-button"
import { ExtractionNotice } from "./extraction-notice"
import { rowUnder } from "./row-under"
import { useStartAtPage } from "./use-start-at-page"
import { EmptyWidget, ROW, WidgetFrame } from "./widget-frame"

/** The line as far as it goes, with a sign when the caption goes on in the next one. */
const begun = (start: string) => (/[.!?]$/.test(start) ? start : `${start.replace(/-$/, "")}…`)

/** Of its own, so that only the row under the pointer hears of the scale. */
function FloatPreview({ float: { kind, label, target }, anchor }: { float: Float; anchor: RefObject<Element | null> }) {
  const paper = useReaderStore((s) => s.paper)!
  const scale = useReaderStore((s) => s.scale)
  const invert = isPaperInverted(useSettings())
  return (
    <LinkPreview
      paperKey={paper.paper_key}
      link={{ kind, target, printed: label }}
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

/** Looks at the pictures of all pages, which the model does that also finds the formulas. */
function SearchAgain() {
  const { t } = useTranslation()
  const paper = useReaderStore((s) => s.paper)
  const canSearch = useAppStore((s) => s.formulaModel?.state === "ready")
  const openSettings = useAppStore((s) => s.openSettings)
  const search = useFloatSearch()
  if (!paper) return null
  if (search?.page != null) {
    return (
      <span role="status" className="flex items-center gap-2 text-label tabular-nums text-muted-foreground">
        <Loader2 className="size-icon animate-spin" />
        {search.page} / {paper.pages.length}
      </span>
    )
  }
  return (
    <IconButton
      label={t(canSearch ? "floats.again" : "floats.getModel")}
      onClick={() => (canSearch ? void findFloatsAgain(paper) : openSettings("models"))}
    >
      <ScanSearch />
    </IconButton>
  )
}

/** The figures and tables of the paper, in its order. */
export function FloatsWidget() {
  const { t } = useTranslation()
  const paper = useReaderStore((s) => s.paper)
  const floats = useFloats()
  const error = useFloatSearch()?.error ?? null
  // Many publishers do not name them in the PDF, and the model finds them page by page.
  const hasModel = useAppStore((s) => s.formulaModel?.state === "ready")
  const pagesRead = useReaderStore((s) => s.formulas.size)
  const hasReadingFailed = useReaderStore((s) => s.formulaError !== null)
  const isReading = hasModel && !hasReadingFailed && pagesRead < (paper?.pages.length ?? 0)
  const [pointed, setPointed] = useState<number | null>(null)
  const list = useStartAtPage(paper?.paper_key, floats.map(({ target }) => target.page))

  /** Beyond the last row the preview of that one stays. */
  function follow({ currentTarget: list, clientY }: PointerEvent<HTMLDivElement>) {
    const at = rowUnder(list, clientY, list.parentElement!.scrollTop)
    if (at !== null) setPointed(at)
  }

  return (
    <WidgetFrame widget="floats" actions={<SearchAgain />}>
      {error !== null && <Failure error={error} className="px-4 py-2" />}
      <ExtractionNotice />
      {paper?.extraction?.error === null && floats.length === 0 && (
        <EmptyWidget>{isReading ? t("formulas.searched", { done: pagesRead, all: paper.pages.length }) : t("floats.none")}</EmptyWidget>
      )}
      {floats.length > 0 && (
        <div ref={list} className="min-h-full" onPointerMove={follow} onPointerLeave={() => setPointed(null)}>
          {floats.map((float, i) => (
            <FloatRow key={`${float.target.page} ${float.label}`} float={float} isPointed={i === pointed} />
          ))}
        </div>
      )}
    </WidgetFrame>
  )
}
