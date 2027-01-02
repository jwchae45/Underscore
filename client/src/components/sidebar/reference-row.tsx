import { memo } from "react"
import { useTranslation } from "react-i18next"
import { Eye, EyeOff, Pencil } from "lucide-react"
import { PaperTitle } from "@/components/paper-title"
import { PaperLinkButtons } from "@/components/paper-links"
import { IconButton } from "@/components/ui/icon-button"
import { authorLine } from "@/lib/format"
import { OpenPaperIcon } from "@/lib/icons"
import type { PaperLinks, ProjectReference } from "@/lib/types"
import { cn } from "@/lib/utils"
import { kindLabel } from "@/lib/venue"
import { openMenu, type MenuEntry } from "@/stores/context-menu-store"
import { useReaderStore } from "@/stores/reader-store"
import { ROW } from "./widget-frame"

/** What a row asks of the list. */
export type ReferenceActions = {
  findNext: (reference: ProjectReference) => void
  open: (reference: ProjectReference, besides: boolean) => void
  edit: (reference: ProjectReference) => void
  toggleHidden: (reference: ProjectReference) => Promise<void>
  menuOf: (reference: ProjectReference) => MenuEntry[]
}

interface Props {
  index: number
  /** Takes the element of the row, whose height the list needs. */
  measure: (row: HTMLElement | null) => void
  reference: ProjectReference
  /** In how many places it is cited in what the list is about. */
  placeCount: number
  /** Which of them was found last, -1 when none was. */
  foundAt: number
  isPointed: boolean
  links: PaperLinks | undefined
  /** The same for as long as the list is there, so that a row is only rendered again when something of it changes. */
  actions: ReferenceActions
}

export const ReferenceRow = memo(function ReferenceRow({ index, measure, reference: ref, placeCount, foundAt, isPointed, links, actions }: Props) {
  const { t } = useTranslation()
  const point = useReaderStore((s) => s.point)
  const kind = kindLabel(ref)
  return (
    <div
      ref={measure}
      data-index={index}
      onPointerEnter={() => point("list", ref.id)}
      onPointerLeave={() => point("list", null)}
      onContextMenu={(e) => openMenu(e, actions.menuOf(ref))}
      className={cn(ROW, "pb-1.5 pt-3", ref.is_hidden && "opacity-50", isPointed && "bg-accent")}
    >
      <button
        type="button"
        title={placeCount > 0 ? t("references.findNext") : undefined}
        disabled={placeCount === 0}
        onClick={() => actions.findNext(ref)}
        className="block w-full rounded-md text-left outline-none focus-visible:ring-2 focus-visible:ring-ring"
      >
        <div className={cn("text-body", ref.authors.length > 0 && "font-medium")}><PaperTitle text={ref.title} /></div>
        {ref.authors.length > 0 && (
          <div title={authorLine(ref.authors, Infinity)} className="mt-1 truncate text-label text-muted-foreground">
            {authorLine(ref.authors, 2)}
          </div>
        )}
      </button>
      <div className="-ml-1.5 mt-1 flex items-center">
        {ref.openalex_id && (
          <IconButton size="row" label={t("references.open")} onClick={(e) => actions.open(ref, e.ctrlKey || e.metaKey)}>
            <OpenPaperIcon />
          </IconButton>
        )}
        {links && <PaperLinkButtons links={links} size="row" />}
        <IconButton size="row" label={t("common.edit")} onClick={() => actions.edit(ref)}>
          <Pencil />
        </IconButton>
        <IconButton
          size="row"
          label={ref.is_hidden ? t("references.unhide") : t("references.hide")}
          onClick={() => actions.toggleHidden(ref)}
        >
          {ref.is_hidden ? <EyeOff /> : <Eye />}
        </IconButton>
        {foundAt >= 0 && (
          <span className="ml-2 text-label tabular-nums text-muted-foreground">
            {foundAt + 1} / {placeCount}
          </span>
        )}
        {(kind || ref.year) && (
          <span
            title={ref.venue ?? undefined}
            className="ml-auto min-w-0 truncate rounded-md border px-2 py-0.5 text-label text-muted-foreground"
          >
            {[kind, ref.year].filter(Boolean).join(" ")}
          </span>
        )}
      </div>
    </div>
  )
})
