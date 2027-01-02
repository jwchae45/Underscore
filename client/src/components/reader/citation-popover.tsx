import { useLayoutEffect, useState, type RefObject, type SyntheticEvent } from "react"
import { Tooltip } from "@base-ui/react/tooltip"
import { PaperTitle } from "@/components/paper-title"
import type { Reference } from "@/lib/types"
import { creditLine } from "@/lib/format"
import { cn } from "@/lib/utils"

const GAP_PX = 4

// React hands the events here on to the page below, which would look for what is under the pointer there.
const keep = (e: SyntheticEvent) => e.stopPropagation()
const KEPT = { onPointerDown: keep, onPointerMove: keep, onPointerUp: keep, onClick: keep, onContextMenu: keep }

/** What a citation refers to, next to the place in the page where it stands. */
export function CitationPopover({ references, anchor }: { references: Reference[]; anchor: RefObject<Element | null> }) {
  const [popup, setPopup] = useState<HTMLDivElement | null>(null)
  /** Only then the pointer can go onto it, or it would be in the way of the text below. */
  const [isLong, setLong] = useState(false)
  useLayoutEffect(() => {
    if (!popup) return
    const measure = () => setLong(popup.scrollHeight > popup.clientHeight)
    measure()
    // The room below the citation is only known once it is placed.
    const observer = new ResizeObserver(measure)
    observer.observe(popup)
    return () => observer.disconnect()
  }, [popup, references])

  return (
    <Tooltip.Root open>
      <Tooltip.Portal>
        <Tooltip.Positioner
          anchor={anchor}
          side="bottom"
          align="start"
          // Without a gap, as the pointer would leave the citation on its way.
          sideOffset={isLong ? 0 : GAP_PX}
          className={cn("z-40", !isLong && "pointer-events-none")}
          {...(isLong && KEPT)}
        >
          <Tooltip.Popup
            ref={setPopup}
            className="thin-scroll max-h-[min(28rem,var(--available-height))] max-w-sm select-none space-y-3 overflow-y-auto overscroll-contain rounded-lg bg-foreground px-4 py-3 text-body text-background shadow-lg"
          >
            {references.map(({ ordinal, cited, parsed, raw_string }) => {
              const known = cited ?? parsed
              if (!known) return <div key={ordinal}>{raw_string}</div>
              return (
                <div key={ordinal}>
                  <div className="font-semibold"><PaperTitle text={known.title ?? cited?.openalex_id ?? ""} /></div>
                  <div className="mt-1 text-label opacity-75">{creditLine(known.authors, known.year)}</div>
                </div>
              )
            })}
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  )
}
