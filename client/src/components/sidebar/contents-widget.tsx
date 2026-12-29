import { useEffect, useRef } from "react"
import { useTranslation } from "react-i18next"
import { Copy } from "lucide-react"
import type { PaperView, Section } from "@/lib/types"
import { cn } from "@/lib/utils"
import { openMenu } from "@/stores/context-menu-store"
import { useReaderStore, type JumpTarget, type Place } from "@/stores/reader-store"
import { ExtractionNotice } from "./extraction-notice"
import { EmptyWidget } from "./widget-frame"

const isBefore = (a: Place, b: Place) => a.page < b.page || (a.page === b.page && a.y <= b.y)

interface Reading {
  paper: PaperView | null
  firstSections: Section[] | null
  place: { top: Place; end: Place | null }
  jump: JumpTarget | null
}

/** Null while nothing is known yet. */
const sectionsOf = ({ paper, firstSections }: Pick<Reading, "paper" | "firstSections">) =>
  paper?.extraction?.outputs.sections ?? firstSections

/** The section at the top of the view: of those that begin above it the nearest, whatever column they are in. */
function currentSection(reading: Reading): number {
  const { place, jump } = reading
  const sections = sectionsOf(reading) ?? []
  // At the end the last sections cannot come to the top any more, so the one that was asked for counts.
  const { end } = place
  if (end) {
    const asked = sections.findIndex((s) => s.page === jump?.page && s.y === jump.y)
    if (asked >= 0 && isBefore(place.top, sections[asked]) && isBefore(sections[asked], end)) return asked
  }
  const line = end ?? place.top
  return sections.reduce(
    (best, section, i) => (isBefore(section, line) && (best < 0 || isBefore(sections[best], section)) ? i : best),
    -1,
  )
}

export function ContentsWidget() {
  const { t } = useTranslation()
  const extraction = useReaderStore((s) => s.paper?.extraction)
  const sections = useReaderStore(sectionsOf)
  const current = useReaderStore(currentSection)
  const jumpTo = useReaderStore((s) => s.jumpTo)
  const list = useRef<HTMLElement>(null)
  const currentRow = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    if (currentRow.current) currentRow.current.scrollIntoView({ block: "nearest" })
    else list.current?.scrollTo(0, 0)
  }, [current])

  return (
    <nav ref={list} aria-label={t("sidebar.contents")} className="thin-scroll h-full overflow-y-auto p-2">
      {(extraction || !sections) && <ExtractionNotice />}
      {sections?.length === 0 && !extraction?.error && <EmptyWidget>{t("contents.none")}</EmptyWidget>}
      {sections?.map((s, i) => (
        <button
          key={`${s.page}-${i}`}
          ref={i === current ? currentRow : undefined}
          type="button"
          aria-current={i === current || undefined}
          onClick={() => jumpTo({ page: s.page, y: s.y })}
          onContextMenu={(e) =>
            openMenu(e, [
              { kind: "action", label: t("menu.copyTitle"), icon: Copy, run: () => navigator.clipboard.writeText(s.title) },
            ])
          }
          className={cn(
            // Some of what comes before and after it shows too.
            "block w-full scroll-my-28 break-words rounded-md py-1.5 pr-2 text-left text-body outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
            s.level > 0 && "text-muted-foreground",
            i === current && "bg-accent font-medium text-foreground",
          )}
          style={{ paddingLeft: `${0.5 + s.level}rem` }}
        >
          {s.title}
        </button>
      ))}
    </nav>
  )
}
