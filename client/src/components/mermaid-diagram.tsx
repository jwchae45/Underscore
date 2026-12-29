import { Children, isValidElement, useEffect, useRef, useState, type ReactElement, type ReactNode, type RefObject } from "react"
import { flushSync } from "react-dom"
import { useTranslation } from "react-i18next"
import { Maximize2 } from "lucide-react"
import { errorMessage } from "@/lib/api"
import { DRAWING_BOX, drawDiagram, isMermaid, keptDrawing, type Drawing } from "@/lib/mermaid"
import { usePrinting } from "@/lib/printing"
import { cn } from "@/lib/utils"
import { EnlargedDiagram } from "./enlarged-diagram"

/** The code block in a `pre` when it is a diagram and all there is, else null. */
export function unwrapMermaidPre(children: ReactNode): ReactElement | null {
  const [block, ...others] = Children.toArray(children)
  if (others.length > 0 || !isValidElement<{ className?: string }>(block)) return null
  return isMermaid(block.props.className) ? block : null
}

const NEAR = "200px"
/**
 * `rootMargin` widens the window alone, and the reader and the note cut off what they scroll. `scrollMargin` widens
 * those. The types of TypeScript do not have it yet, and a browser without it draws what has come into view.
 */
const NEARNESS: IntersectionObserverInit & { scrollMargin: string } = { rootMargin: NEAR, scrollMargin: NEAR }

/** Stays true once the element was near the view. */
function useWasNear(place: RefObject<HTMLElement | null>): boolean {
  const [wasNear, setWasNear] = useState(false)
  useEffect(() => {
    if (wasNear) return
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setWasNear(true)
    }, NEARNESS)
    observer.observe(place.current!)
    return () => observer.disconnect()
  }, [place, wasNear])
  return wasNear
}

/** No diagram tells its height before it is drawn. This one takes every line of its code for a row of the drawing. */
const roughHeight = (code: string) => `clamp(6em, ${3 * code.trim().split("\n").length}em, 30em)`

/** Some parsers of mermaid throw an object of their own instead of an `Error`. */
function messageOf(error: unknown): string {
  if (error instanceof Error || typeof error !== "object" || error === null) return errorMessage(error)
  if ("message" in error && error.message) return String(error.message)
  return "str" in error ? String(error.str) : errorMessage(error)
}

/** The first line that says something other than that there is an error and which version of mermaid found it. */
function reasonIn(message: string): string {
  const lines = message.split("\n").map((line) =>
    line
      .replace(/[\s,:]*mermaid version \S+/i, "")
      .replace(/^\s*(\w*Error:\s*)+/, "")
      .trim(),
  )
  return lines.find((line) => line !== "") ?? message
}

/** A diagram as wide as the text of its note at most. */
export function MermaidDiagram({ code }: { code: string }) {
  const { t } = useTranslation()
  const printing = usePrinting()
  const place = useRef<HTMLDivElement>(null)
  const wasNear = useWasNear(place)
  const isNeeded = printing !== null || wasNear
  const [drawing, setDrawing] = useState<Drawing | null>(() => keptDrawing(code) ?? null)
  const [failure, setFailure] = useState<string | null>(null)
  const [isEnlarged, setEnlarged] = useState(false)

  useEffect(() => {
    if (!isNeeded) return
    let isCurrent = true
    const show = (drawn: Drawing | null, failed: string | null) => {
      if (!isCurrent) return
      const update = () => {
        if (drawn) setDrawing(drawn)
        setFailure(failed)
      }
      // The page is printed as soon as the promise ends, and React would put the drawing into it later.
      if (printing) flushSync(update)
      else update()
    }
    const shown = drawDiagram(code, () => isCurrent).then(
      (drawn) => show(drawn, null),
      (error) => show(null, messageOf(error)),
    )
    printing?.await(shown)
    return () => {
      isCurrent = false
    }
  }, [code, isNeeded, printing])

  return (
    <div ref={place} className="my-[0.4em] rounded-[4px] border border-black/10 p-[6px]">
      {failure !== null ? (
        <Failed message={failure} />
      ) : drawing ? (
        <>
          <button
            type="button"
            onClick={() => setEnlarged(true)}
            onDoubleClick={(e) => e.stopPropagation()}
            title={t("mermaid.enlarge")}
            aria-label={t("mermaid.enlarge")}
            className={cn(
              "mb-[4px] ml-auto flex size-[20px] items-center justify-center rounded-[4px] border border-black/10 text-muted-foreground hover:bg-accent hover:text-foreground",
              printing && "invisible",
            )}
          >
            <Maximize2 className="size-[12px]" />
          </button>
          <div
            className={cn(DRAWING_BOX, "[&>svg]:mx-auto [&>svg]:block")}
            dangerouslySetInnerHTML={{ __html: drawing.svg }}
          />
          {isEnlarged && <EnlargedDiagram drawing={drawing} onClose={() => setEnlarged(false)} />}
        </>
      ) : (
        <div className="flex items-center justify-center text-muted-foreground" style={{ height: roughHeight(code) }}>
          {isNeeded ? t("mermaid.drawing") : t("mermaid.notDrawn")}
        </div>
      )}
    </div>
  )
}

function Failed({ message }: { message: string }) {
  const { t } = useTranslation()
  return (
    <>
      <p className="text-destructive">{t("mermaid.failed")}</p>
      <p className="truncate text-muted-foreground">{reasonIn(message)}</p>
      <details onDoubleClick={(e) => e.stopPropagation()}>
        <summary className="cursor-pointer text-muted-foreground">{t("mermaid.showReason")}</summary>
        <pre dir="ltr" className="thin-scroll overflow-x-auto font-code">
          {message}
        </pre>
      </details>
    </>
  )
}
