import { memo, useEffect, useMemo, useState } from "react"
import * as api from "@/lib/api"
import type { Highlight, HighlightShape, Palette, ScannedPage } from "@/lib/types"
import { FoundText, HighlightLayer, HighlightOutline, SelectedText } from "./highlight-layer"
import type { PageQueue } from "./page-queue"
import { pageText, printedOn, type PageText, type TextRange } from "./page-text"
import { PaperInversion } from "./paper-inversion"
import { PagePicture } from "./page-picture"
import { TextLayer } from "./text-layer"
import type { PageBox } from "./viewer-geometry"

const TEXT_RANK = 1

interface Props {
  paperKey: string
  box: PageBox
  scale: number
  /** Device pixels per point to draw the page with. */
  renderScale: number
  invert: boolean
  queue: PageQueue
  /** Another one reads the page again. */
  attempt: number
  onRetry: () => void
  /** A page without letters of its own. Its text is read again for every new object. */
  scan: ScannedPage | null
  /** Where the page puts its text while it is mounted. */
  texts: Map<number, PageText>
  palette: Palette
  highlights: Highlight[]
  selectedHighlight: Highlight | null
  /** The one that is pointed at in the list. */
  pointedHighlight: Highlight | null
  /** The text that is searched for, when it stands here, and which place here is the current one. */
  searched: string | null
  currentMatch: number | null
  draft: HighlightShape | null
  draftColor: string
  selection: TextRange | null
  /** Whether selected text becomes a highlight. */
  isMarking: boolean
}

function usePageText({ paperKey, box: { page }, queue, texts, scan, attempt }: Props) {
  const [text, setText] = useState<PageText | null>(null)
  useEffect(() => {
    const takeBack = queue.add(page, TEXT_RANK, () => api.pdfTextLines(paperKey, page), (lines) => {
      const read = pageText(lines)
      texts.set(page, read)
      setText(read)
    })
    return () => {
      takeBack()
      texts.delete(page)
    }
  }, [paperKey, page, queue, texts, scan, attempt])
  return text
}

/** What a page shows. It fills the box that stands for the page. */
export const PdfPage = memo(function PdfPage(props: Props) {
  const { box, scale, invert, palette, highlights, selectedHighlight, pointedHighlight, searched, currentMatch, draft, draftColor, selection, isMarking } = props
  const view = useMemo(() => ({ x: 0, y: 0, w: box.w, h: box.h }), [box.w, box.h])
  const text = usePageText(props)
  const bands = useMemo(
    () => (text && selection ? printedOn(box.page, text, selection).map(({ bounds }) => bounds) : []),
    [box.page, text, selection],
  )
  const marked: HighlightShape | null = isMarking && bands.length > 0 ? { kind: "text", quads: bands } : null

  return (
    <>
      <PagePicture paperKey={props.paperKey} page={box.page} renderScale={props.renderScale} queue={props.queue} attempt={props.attempt} onRetry={props.onRetry} />
      {invert && <PaperInversion paperKey={props.paperKey} page={box.page} view={view} />}
      <HighlightLayer
        page={box}
        highlights={highlights}
        palette={palette}
        draft={draft ?? marked}
        draftColor={draftColor}
        invert={invert}
      />
      {selectedHighlight && <HighlightOutline page={box} shape={selectedHighlight} scale={scale} invert={invert} />}
      {pointedHighlight && <HighlightOutline page={box} shape={pointedHighlight} scale={scale} invert={invert} isPointed />}
      {searched !== null && <FoundText scan={props.scan} paperKey={props.paperKey} page={box} text={searched} current={currentMatch} />}
      {!isMarking && bands.length > 0 && <SelectedText page={box} bands={bands} />}
      {text && (
        <div
          // Nobody sees its letters, and laying them out holds up the scrolling: a plain font takes half the time of that
          // of the app, and a page off the screen waits until it comes.
          className="pointer-events-none absolute left-0 top-0 origin-top-left select-text [contain:strict] [content-visibility:auto]"
          style={{ width: box.w, height: box.h, transform: `scale(${scale})`, fontFamily: "sans-serif" }}
        >
          <TextLayer lines={text.lines} />
        </div>
      )}
    </>
  )
})
