import { useEffect, useMemo, useRef, useState, type ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Copy, EyeOff, Eye, FileText, Pencil } from "lucide-react"
import { OpenPaperIcon } from "@/lib/icons"
import { SEPARATOR, type MenuEntry } from "@/stores/context-menu-store"
import { IconButton } from "@/components/ui/icon-button"
import { useLongList } from "@/hooks/use-long-list"
import { useSteady } from "@/hooks/use-steady"
import * as api from "@/lib/api"
import type { CitationLocation, PaperLinks, ProjectReference } from "@/lib/types"
import { outputsOf } from "@/lib/extraction"
import { creditLine } from "@/lib/format"
import { useAppStore } from "@/stores/app-store"
import { useReaderStore } from "@/stores/reader-store"
import { ExtractionNotice } from "./extraction-notice"
import { MissingReferences } from "./missing-references"
import { Segmented } from "@/components/ui/segmented"
import { ReferenceEditDialog } from "./reference-edit-dialog"
import { ReferenceRow, type ReferenceActions } from "./reference-row"
import { AddButton, EmptyWidget, WidgetFrame } from "./widget-frame"

const NO_PLACES: CitationLocation[] = []
/** A row whose title takes two lines, until it is measured. */
const USUAL_ROW_PX = 116

interface ListProps {
  scroller: HTMLElement | null
  references: ProjectReference[]
  children: (reference: ProjectReference, row: { index: number; measure: (row: HTMLElement | null) => void }) => ReactNode
}

function ReferenceList({ scroller, references, children }: ListProps) {
  const { list, indexes, measure, style } = useLongList<HTMLDivElement>({
    scroller,
    count: references.length,
    keyOf: (index) => references[index].id,
    usualRow: USUAL_ROW_PX,
  })
  return (
    <div ref={list} style={style}>
      {indexes.map((index) => children(references[index], { index, measure }))}
    </div>
  )
}

export function ReferencesWidget() {
  const { t } = useTranslation()
  const paper = useReaderStore((s) => s.paper)
  const projectId = useReaderStore((s) => s.projectId)
  const references = useReaderStore((s) => s.references)
  const currentPage = useReaderStore((s) => s.currentPage)
  const reload = useReaderStore((s) => s.reloadReferences)
  const jumpTo = useReaderStore((s) => s.jumpTo)
  const found = useReaderStore((s) => s.found)
  const setFound = useReaderStore((s) => s.setFound)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "paper" ? s.pointed.id : null))
  const openWork = useAppStore((s) => s.openWork)
  const openWorkFrom = useAppStore((s) => s.openWorkFrom)
  const tabs = useAppStore((s) => s.tabs)
  const [chosenScope, setScope] = useState<"page" | "all">("page")
  /** Opened on a page that was there already, and not together with its paper. */
  const isAsked = useRef(paper !== null)
  const [showHidden, setShowHidden] = useState(false)
  const [onPage, setOnPage] = useState<ProjectReference[]>([])
  const [editing, setEditing] = useState<ProjectReference | null | "new">(null)
  const [heldKeys, setHeldKeys] = useState<string[]>([])
  const [links, setLinks] = useState<Record<string, PaperLinks>>({})
  const [scroller, setScroller] = useState<HTMLElement | null>(null)

  useEffect(() => {
    if (!paper || !projectId || paper.pages.length === 0) return
    let alive = true
    api
      .referencesForPage(projectId, paper.paper_key, currentPage, paper.pages.length)
      .then((list) => {
        if (!alive) return
        setOnPage(list)
        // Only at first, or the list would change under the eyes with every page.
        if (isAsked.current && list.length === 0) setScope("all")
        isAsked.current = false
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [paper, projectId, currentPage, references])

  useEffect(() => {
    if (!paper || !projectId || references.length === 0) return
    let alive = true
    void api.referenceLinks(projectId, paper.paper_key).then((found) => alive && setLinks(found), () => {})
    return () => {
      alive = false
    }
  }, [paper?.paper_key, projectId, references])

  // A paper that has just been fetched gets a tab, so the tabs tell when to ask again.
  useEffect(() => {
    api.heldKeys().then(setHeldKeys).catch(() => {})
  }, [tabs])

  const cited = outputsOf(paper).citation_locations
  /** By the number of the reference in the PDF. */
  const places = useMemo(() => {
    const byOrdinal = new Map<number, CitationLocation[]>()
    for (const place of cited) {
      if (place.boxes.length === 0 || (chosenScope === "page" && place.page !== currentPage)) continue
      const same = byOrdinal.get(place.reference_ordinal)
      if (same) same.push(place)
      else byOrdinal.set(place.reference_ordinal, [place])
    }
    return byOrdinal
    // All places are the same on every page.
  }, [cited, chosenScope, chosenScope === "page" && currentPage])
  const actions = useSteady<ReferenceActions>({
    findNext,
    open: (ref, besides) => void openWork({ workId: ref.openalex_id, title: ref.title }, besides),
    edit: setEditing,
    toggleHidden: (ref) => api.referenceSetHidden(ref.id, !ref.is_hidden).then(reload),
    menuOf,
  })

  if (!paper || !projectId) return null

  const isRead = paper.extraction?.error === null
  /** Why OpenAlex could not be asked which papers they are. */
  const notLookedUp = paper.extraction?.resolution_error_code ?? null
  const outputs = outputsOf(paper)
  const hasHidden = references.some((r) => r.is_hidden)
  // Without places in the text no reference belongs to a page.
  const hasPlaces = outputs.citation_locations.length > 0 || references.some((r) => r.page_notation)
  const scope = hasPlaces ? chosenScope : "all"
  const shown = (scope === "page" ? onPage : references).filter((r) => showHidden || !r.is_hidden)
  const nothing = scope === "page" ? "references.noneOnPage" : "references.none"

  /** Where a reference is cited in what the list is about now, in the order of the text. */
  const placesOf = (ref: ProjectReference) => (ref.source_ordinal !== null && places.get(ref.source_ordinal)) || NO_PLACES
  const foundIn = (ref: ProjectReference, places: CitationLocation[]) =>
    found?.referenceId === ref.id ? places.findIndex((c) => c.page === found.page && c.sequence === found.sequence) : -1

  /** The one after the last that was found, and after the last one the first again. */
  function findNext(ref: ProjectReference) {
    const places = placesOf(ref)
    if (places.length === 0) return
    const last = foundIn(ref, places)
    const ahead = places.findIndex((c) => c.page >= currentPage)
    const next = places[last >= 0 ? (last + 1) % places.length : Math.max(0, ahead)]
    const [{ page, bounds }] = next.boxes
    setFound({ referenceId: ref.id, page: next.page, sequence: next.sequence })
    // On this page the view moves no more than it has to, or another page would be the one that is read.
    jumpTo({ page, ...bounds, align: scope === "all" ? "center" : "nearest" })
  }

  function menuOf(ref: ProjectReference): MenuEntry[] {
    const workId = ref.openalex_id
    const credit = creditLine(ref.authors, ref.year)
    return [
      { kind: "action", label: t("references.open"), icon: OpenPaperIcon, isDisabled: !workId, run: () => openWork({ workId, title: ref.title }) },
      ...(workId && !heldKeys.includes(workId)
        ? [{ kind: "action", label: t("fetch.openOwn"), icon: FileText, run: () => openWorkFrom({ workId, title: ref.title }) } as const]
        : []),
      {
        kind: "action",
        label: t("menu.copyReference"),
        icon: Copy,
        run: () => navigator.clipboard.writeText([credit, ref.title].filter(Boolean).join(" ")),
      },
      SEPARATOR,
      { kind: "action", label: t("common.edit"), icon: Pencil, run: () => setEditing(ref) },
      {
        kind: "action",
        label: t(ref.is_hidden ? "references.unhide" : "references.hide"),
        icon: ref.is_hidden ? Eye : EyeOff,
        run: () => actions.toggleHidden(ref),
      },
    ]
  }

  const scopes = [
    { value: "page", label: t("references.thisPage", { count: onPage.length }) },
    { value: "all", label: t("references.all", { count: references.filter((r) => !r.is_hidden).length }) },
  ] as const

  return (
    <WidgetFrame
      widget="references"
      scroller={setScroller}
      add={<AddButton label={t("references.add")} isDisabled={!paper.extraction} onClick={() => setEditing("new")} />}
      actions={
        <>
          {hasHidden && (
            <IconButton
              label={showHidden ? t("references.hideHidden") : t("references.showHidden")}
              onClick={() => setShowHidden((v) => !v)}
            >
              {showHidden ? <Eye /> : <EyeOff />}
            </IconButton>
          )}
        </>
      }
      filter={
        hasPlaces && (
          <Segmented label={t("sidebar.references")} options={scopes} value={scope} onChange={setScope} />
        )
      }
    >
      <ExtractionNotice />
      {notLookedUp && <Failure error={{ code: notLookedUp, message: notLookedUp }} className="px-4 py-2 text-body" />}
      {references.length === 0 && !hasPlaces && isRead ? (
        <MissingReferences key={paper.paper_key} projectId={projectId} paperKey={paper.paper_key} />
      ) : (
        shown.length === 0 && isRead && <EmptyWidget>{t(nothing)}</EmptyWidget>
      )}
      <ReferenceList key={scope} scroller={scroller} references={shown}>
        {(ref, row) => (
          <ReferenceRow
            key={ref.id}
            {...row}
            reference={ref}
            placeCount={placesOf(ref).length}
            foundAt={foundIn(ref, placesOf(ref))}
            isPointed={pointedId === ref.id || found?.referenceId === ref.id}
            links={links[ref.id]}
            actions={actions}
          />
        )}
      </ReferenceList>
      {editing && (
        <ReferenceEditDialog
          reference={editing === "new" ? null : editing}
          projectId={projectId}
          paperKey={paper.paper_key}
          pageCount={paper.pages.length}
          onClose={() => setEditing(null)}
          onSaved={async () => {
            setEditing(null)
            await reload()
          }}
        />
      )}
    </WidgetFrame>
  )
}
