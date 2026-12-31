import { memo } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, ScanSearch } from "lucide-react"
import { Failure } from "@/components/failure"
import { shownFrom } from "@/components/reader/link-preview"
import type { Float } from "@/lib/types"
import { areaAt, findFloatsAgain, useFloatAreas, useFloats, useFloatSearch } from "@/lib/use-float-areas"
import { useAppStore } from "@/stores/app-store"
import { useReaderStore } from "@/stores/reader-store"
import { IconButton } from "@/components/ui/icon-button"
import { ExtractionNotice } from "./extraction-notice"
import { Fold } from "./fold"
import { RegionPreview } from "./region-preview"
import { useStartAtPage } from "./use-start-at-page"
import { useUnfolding, type FoldState } from "./use-unfolding"
import { EmptyWidget, ROW, WidgetFrame } from "./widget-frame"

const keyOf = ({ label, target }: Float) => `${target.page} ${label}`

/** The line as far as it goes, with a sign when the caption goes on in the next one. */
const begun = (start: string) => (/[.!?]$/.test(start) ? start : `${start.replace(/-$/, "")}…`)

/** Of its own, so that only the row that is open asks for the areas of its page. */
function FloatPreview({ float: { kind, label, target } }: { float: Float }) {
  const paper = useReaderStore((s) => s.paper)!
  const floats = useFloats()
  const areas = useFloatAreas(paper.paper_key, [target.page])
  const page = paper.pages[target.page - 1]
  const link = { kind, target, printed: label }
  return areas && <RegionPreview paperKey={paper.paper_key} page={target.page} region={areaAt(link, floats, areas, page) ?? shownFrom(link, page)} />
}

const FloatRow = memo(function FloatRow({ float, fold }: { float: Float; fold: FoldState }) {
  const { label, start, target } = float
  const jumpTo = useReaderStore((s) => s.jumpTo)
  return (
    <div className={ROW}>
      <button
        type="button"
        onClick={() => jumpTo(target)}
        className="my-1 block w-full rounded-md py-2 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="block font-medium">{label}</span>
        {start && <span className="mt-0.5 line-clamp-2 text-label text-muted-foreground">{begun(start)}</span>}
      </button>
      <Fold state={fold}>
        <div className="px-px pb-3 pt-px">
          <FloatPreview float={float} />
        </div>
      </Fold>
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
      onClick={() => (canSearch ? void findFloatsAgain(paper) : openSettings("models", "formulas"))}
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
  const list = useStartAtPage(paper?.paper_key, floats.map(({ target }) => target.page))
  const { listProps, stateOf } = useUnfolding(floats.map(keyOf), undefined, list)

  return (
    <WidgetFrame widget="floats" actions={<SearchAgain />}>
      {error !== null && <Failure error={error} className="px-4 py-2" />}
      <ExtractionNotice />
      {paper?.extraction?.error === null && floats.length === 0 && (
        <EmptyWidget>{isReading ? t("formulas.searched", { done: pagesRead, all: paper.pages.length }) : t("floats.none")}</EmptyWidget>
      )}
      {floats.length > 0 && (
        <div {...listProps} className="min-h-full">
          {floats.map((float) => (
            <FloatRow key={keyOf(float)} float={float} fold={stateOf(keyOf(float))} />
          ))}
        </div>
      )}
    </WidgetFrame>
  )
}
