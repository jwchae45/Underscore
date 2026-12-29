import { useEffect, useMemo, useRef, type RefObject } from "react"
import { createPortal } from "react-dom"
import { useTranslation } from "react-i18next"
import { Formula } from "@/components/formula"
import { outputsOf } from "@/lib/extraction"
import { inMarkdown } from "@/lib/formulas"
import { regionAddress } from "@/lib/note-regions"
import { areaAt, useFloatAreas } from "@/lib/use-float-areas"
import { cn } from "@/lib/utils"
import { useReaderStore } from "@/stores/reader-store"
import { shownFrom } from "./link-preview"

export interface Insertion {
  key: string
  label: string
  detail: string
  text: string
  /** Drawn in place of the label. */
  latex?: string
}

const GAP_PX = 4
const MAX_HEIGHT_PX = 280
/** More than anybody looks through, and few enough to draw while typing. */
const MAX_SHOWN = 40

const asImage = (label: string, address: string) => `![${label.replace(/[[\]\\]/g, "")}](${address})`

/** What a note can take from its paper. Every word of the query has to stand in the kind or the name of a thing. */
export function useInsertions(query: string | null): Insertion[] {
  const { t } = useTranslation()
  const paper = useReaderStore((s) => s.paper)
  const captures = useReaderStore((s) => s.captures)
  const formulas = useReaderStore((s) => s.formulas)
  const currentPage = useReaderStore((s) => s.currentPage)
  const { floats } = outputsOf(paper)
  const areas = useFloatAreas(paper?.paper_key, query === null ? [] : floats.map(({ target }) => target.page))
  const all = useMemo(() => {
    if (!paper) return []
    const printed = floats.map(({ kind, label, start, target }) => {
      const page = paper.pages[target.page - 1]
      const region = (areas && areaAt({ kind, target }, floats, areas, page)) ?? shownFrom({ kind, target }, page)
      return { key: `${target.page} ${label}`, kind: t(`insert.${kind}`), label, detail: start, text: asImage(label, regionAddress({ page: target.page, region })) }
    })
    const cut = captures.map(({ id, name, page, region }) => ({
      key: id,
      kind: t("insert.capture"),
      label: name,
      detail: "",
      text: asImage(name, regionAddress({ page, region })),
    }))
    const nearest = [...formulas].sort(([a], [b]) => Math.abs(a - currentPage) - Math.abs(b - currentPage))
    const read = nearest.flatMap(([page, found]) =>
      found.flatMap(({ latex, is_display }, i) =>
        latex ? [{ key: `${page} formula ${i}`, kind: t("insert.formula"), label: latex, latex, detail: "", text: inMarkdown(latex, is_display) }] : [],
      ),
    )
    // The same symbol stands on every page.
    const once = [...new Map(read.map((formula) => [formula.text, formula])).values()]
    return [...printed, ...cut, ...once]
  }, [paper, floats, areas, captures, formulas, currentPage, t])
  if (query === null) return []
  const words = query.toLocaleLowerCase().split(/\s+/)
  return all.filter(({ kind, label }) => words.every((word) => `${kind} ${label}`.toLocaleLowerCase().includes(word))).slice(0, MAX_SHOWN)
}

interface Props {
  field: RefObject<HTMLTextAreaElement | null>
  insertions: Insertion[]
  chosen: number
  onChoose: (insertion: Insertion) => void
}

/** Below the field it belongs to, or above it where there is no room. The focus stays in the field. */
export function InsertMenu({ field, insertions, chosen, onChoose }: Props) {
  const { t } = useTranslation()
  const current = useRef<HTMLButtonElement>(null)
  useEffect(() => void current.current?.scrollIntoView({ block: "nearest" }), [chosen])
  const at = field.current?.getBoundingClientRect()
  if (!at) return null
  const isBelow = at.bottom + GAP_PX + MAX_HEIGHT_PX <= innerHeight || at.top < innerHeight - at.bottom
  return createPortal(
    <div
      data-overlay
      role="listbox"
      aria-label={t("insert.title")}
      onPointerDown={(e) => e.preventDefault()}
      onMouseDown={(e) => e.preventDefault()}
      className="thin-scroll fixed z-50 w-80 max-w-[calc(100vw-1rem)] overflow-y-auto rounded-lg border bg-popover p-1 text-popover-foreground shadow-lg"
      style={{
        maxHeight: MAX_HEIGHT_PX,
        left: Math.max(8, Math.min(at.left, innerWidth - 328)),
        ...(isBelow ? { top: at.bottom + GAP_PX } : { bottom: innerHeight - at.top + GAP_PX }),
      }}
    >
      {insertions.map((insertion, i) => (
        <button
          key={insertion.key}
          ref={i === chosen ? current : undefined}
          type="button"
          role="option"
          aria-selected={i === chosen}
          tabIndex={-1}
          onClick={() => onChoose(insertion)}
          className={cn("block w-full rounded-md px-3 py-1.5 text-left text-body hover:bg-accent", i === chosen && "bg-accent")}
        >
          {insertion.latex ? (
            <Formula latex={insertion.latex} className="block overflow-hidden" />
          ) : (
            <span className="block font-medium">{insertion.label}</span>
          )}
          {insertion.detail && <span className="block truncate text-label text-muted-foreground">{insertion.detail}</span>}
        </button>
      ))}
    </div>,
    document.body,
  )
}
