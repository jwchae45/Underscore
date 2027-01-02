import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react"
import { useTranslation } from "react-i18next"
import { ArrowDown, ArrowUp, CircleAlert, Loader2, Pencil, Plus, Search, Settings, Trash2, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Dropdown } from "@/components/ui/dropdown"
import { ModelButton } from "@/components/model-button"
import { MeaningModel } from "@/components/settings/sections/fetched-models"
import { UpdateButton } from "@/components/update-button"
import { IconButton } from "@/components/ui/icon-button"
import { personName } from "@/lib/format"
import { loadPrefs, PROJECT_ORDERS, savePrefs, type ProjectOrder } from "@/lib/prefs"
import type { Project, ProjectStatus } from "@/lib/types"
import * as api from "@/lib/api"
import { MeaningIcon } from "@/lib/icons"
import { isTextInput } from "@/lib/keyboard"
import { useSteady } from "@/hooks/use-steady"
import { cn } from "@/lib/utils"
import { useAppDialog } from "@/stores/app-dialog-store"
import { isPending, useAddingStore } from "@/stores/adding-store"
import { isFormulaModelStale, useAppStore } from "@/stores/app-store"
import { ClosePassages, FoundPapers, useLibrarySearch } from "./found-papers"
import { ProjectList } from "./project-list"
import { COLUMNS, LINE, ORDER_PARTS, publishedIn, STATUSES, venueOf, type RowActions, type SelectHow } from "./project-row"

function compare(order: ProjectOrder, isAscending: boolean, a: Project, b: Project): number {
  const direction = isAscending ? 1 : -1
  switch (order) {
    case "opened":
      return direction * (a.opened_at ?? a.created_at).localeCompare(b.opened_at ?? b.created_at)
    case "added":
      return direction * a.created_at.localeCompare(b.created_at)
    case "published": {
      const [one, other] = [publishedIn(a), publishedIn(b)]
      // Those without a year stand at the end either way.
      if (one === null || other === null) return Number(one === null) - Number(other === null)
      return direction * one.localeCompare(other)
    }
  }
}

/** Whether every typed word is in the name, the title, an author, the year or the venue. */
function matches(project: Project, typed: string): boolean {
  const { name, title, authors, year, venue, venue_short } = project
  const text = [name, title, ...authors, ...authors.map(personName), year, venue, venue_short].join(" ").toLocaleLowerCase()
  return typed.toLocaleLowerCase().split(/\s+/).every((word) => text.includes(word))
}

export function HomeScreen() {
  const { t } = useTranslation()
  const appDialog = useAppDialog()
  const projects = useAppStore((s) => s.projects)
  const refreshProjects = useAppStore((s) => s.refreshProjects)
  const tags = useAppStore((s) => s.tags)
  const setIngestOpen = useAppStore((s) => s.setIngestOpen)
  const isModelStale = useAppStore(isFormulaModelStale)
  const adding = useAddingStore((s) => s.adding)
  const failed = adding.filter(({ state }) => state === "failed").length
  const isAdding = adding.some(isPending)
  const openSettings = useAppStore((s) => s.openSettings)
  const [tagIds, setTagIds] = useState(loadPrefs().tagIds)
  const [venueWanted, setVenueWanted] = useState(loadPrefs().venue)
  const [order, setOrder] = useState(loadPrefs().projectOrder)
  const [isAscending, setAscending] = useState(() => loadPrefs().isOrderAscending)
  const [status, setStatus] = useState<ProjectStatus | null>(null)
  const [typed, setTyped] = useState("")
  const canAsk = useAppStore((s) => s.canAsk)
  const [isAsking, setAsking] = useState(false)
  /** What is looked for by its meaning, in place of the names and the text. */
  const question = canAsk && isAsking ? typed.trim() : ""
  const [error, setError] = useState<unknown>(null)
  // A tag that was deleted is not chosen any more.
  const chosen = useMemo(() => tagIds.filter((id) => tags.some((tag) => tag.id === id)), [tagIds, tags])
  const withTag = projects.filter((project) => chosen.every((id) => project.tag_ids.includes(id)))
  const venues = [...new Set(projects.map(venueOf).filter((venue) => venue !== null))].sort((a, b) => a.localeCompare(b))
  // So is a venue that no paper has any more.
  const venue = venueWanted !== null && venues.includes(venueWanted) ? venueWanted : null
  const narrowed = venue === null ? withTag : withTag.filter((project) => venueOf(project) === venue)
  const shown = narrowed
    .filter((project) => (!status || project.status === status) && matches(project, typed.trim()))
    .sort((a, b) => compare(order, isAscending, a, b))
  function sortBy(order: ProjectOrder, isOrderAscending: boolean) {
    setOrder(order)
    setAscending(isOrderAscending)
    savePrefs({ projectOrder: order, isOrderAscending })
  }

  const [scroller, setScroller] = useState<HTMLElement | null>(null)
  const [barWidth, setBarWidth] = useState(0)
  useEffect(() => {
    if (!scroller) return
    const observer = new ResizeObserver(() => setBarWidth(scroller.offsetWidth - scroller.clientWidth))
    observer.observe(scroller)
    return () => observer.disconnect()
  }, [scroller])
  const search = useLibrarySearch(question ? "" : typed.trim())
  // The papers found by their text stand below, so the list has nothing to say about that there are none.
  const isNarrowed = chosen.length > 0 || venue !== null || status !== null
  const inText = (search.found?.papers ?? [])
    .map((paper) => ({ ...paper, project: projects.find((project) => project.root_paper_key === paper.paper_key) ?? null }))
    .filter(({ project }) => !isNarrowed || (project !== null && narrowed.includes(project) && (!status || project.status === status)))
  const isOnlyInText = shown.length === 0 && inText.length > 0
  const isFiltered = isNarrowed || typed.trim() !== ""

  const [selectedIds, setSelectedIds] = useState<string[]>([])
  const setEdited = useAppStore((s) => s.setEdited)
  const lastSelected = useRef<string | null>(null)
  // What a filter hides is not selected, so nothing is deleted that is not seen.
  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds])
  const selected = shown.filter((project) => selectedSet.has(project.id))

  function select(id: string, how: SelectHow) {
    const from = shown.findIndex((project) => project.id === lastSelected.current)
    const to = shown.findIndex((project) => project.id === id)
    if (how === "range" && from >= 0) {
      return setSelectedIds(shown.slice(Math.min(from, to), Math.max(from, to) + 1).map((project) => project.id))
    }
    lastSelected.current = id
    const ids = selected.map((project) => project.id)
    if (how !== "toggle") setSelectedIds([id])
    else setSelectedIds(ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id])
  }

  /** Whether the click that began the last row of them met several selected papers. */
  const wasPicking = useRef(false)
  function press(id: string, nth: number) {
    if (nth === 1) wasPicking.current = selected.length > 1
    select(id, nth === 1 && wasPicking.current ? "toggle" : "only")
  }

  async function remove(doomed: Project[]) {
    const ok = await appDialog.confirm({
      title: t("home.deleteTitle"),
      message:
        doomed.length === 1
          ? t("home.deleteMessage", { name: doomed[0].name })
          : t("home.deleteManyMessage", { count: doomed.length }),
      confirmLabel: t("common.delete"),
      variant: "destructive",
    })
    if (!ok) return
    setError(null)
    try {
      for (const project of doomed) await api.projectDelete(project.id)
    } catch (err) {
      setError(err)
    }
    await refreshProjects()
  }

  // On the window, because the focus is nowhere after a question was answered.
  useEffect(() => {
    if (selectedIds.length === 0) return
    function onKeyDown(e: KeyboardEvent) {
      const isElsewhere = isTextInput(e.target) || document.querySelector("[role=dialog], [role=alertdialog], [role=menu]")
      if (e.key === "Escape" && !e.defaultPrevented && !isElsewhere) setSelectedIds([])
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [selectedIds])

  function clearOutside(e: MouseEvent) {
    if (e.target === e.currentTarget) setSelectedIds([])
  }

  function choose(ids: string[]) {
    setTagIds(ids)
    savePrefs({ tagIds: ids })
  }

  function chooseVenue(venue: string | null) {
    setVenueWanted(venue)
    savePrefs({ venue })
  }

  const toggle = (id: string) => choose(chosen.includes(id) ? chosen.filter((other) => other !== id) : [...chosen, id])

  /** What a menu on a row is about: all that are selected, when it is one of them. */
  const together = (project: Project) => (selected.includes(project) ? selected : [project])

  const actions = useSteady<RowActions>({
    filter: toggle,
    filterByVenue: (pressed) => chooseVenue(pressed === venue ? null : pressed),
    select,
    press,
    pressTwice: (open) => !wasPicking.current && open(),
    edit: setEdited,
    remove: (project) => remove(together(project)),
    together,
  })

  return (
    <div className="h-full bg-background px-6 py-8" onClick={clearOutside}>
      <div onClick={clearOutside} className="mx-auto flex h-full w-full max-w-7xl flex-col gap-6">
        <header className="flex items-center gap-2">
          <h1 className="flex-1 text-display">Underscore</h1>
          {selected.length > 0 && (
            <div role="toolbar" aria-label={t("home.selected", { count: selected.length })} className="flex items-center gap-1">
              <span className="mr-2 text-body text-muted-foreground">{t("home.selected", { count: selected.length })}</span>
              <IconButton
                label={t("common.edit")}
                disabled={selected.length !== 1}
                onClick={() => setEdited(selected[0])}
              >
                <Pencil />
              </IconButton>
              <IconButton isDestructive label={t("common.delete")} onClick={() => void remove(selected)}>
                <Trash2 />
              </IconButton>
            </div>
          )}
          <UpdateButton />
          <IconButton label={t("nav.settings")} shortcut="settings" onClick={() => openSettings()}>
            <Settings />
          </IconButton>
          {isModelStale && (
            <Button variant="outline" onClick={() => openSettings("models", "formulas")}>
              <CircleAlert className="text-destructive" />
              {t("scans.fetchAgain")}
            </Button>
          )}
          {(isAdding || failed > 0) && (
            <Button variant="outline" onClick={() => setIngestOpen(true)}>
              {isAdding ? <Loader2 className="animate-spin" /> : <CircleAlert className="text-destructive" />}
              {isAdding
                ? t("ingest.adding", { done: adding.filter((one) => !isPending(one)).length, all: adding.length })
                : t("ingest.notAdded", { count: failed })}
            </Button>
          )}
          <Button onClick={() => setIngestOpen(true)}>
            <Plus />
            {t("nav.addPaper")}
          </Button>
        </header>

        {error !== null && <Failure error={error} />}
        <div className="flex min-h-0 flex-col overflow-hidden rounded-xl border">
          {/* As wide as the rows, which a scrollbar makes narrower. */}
          <div className="shrink-0 border-b bg-muted/40" style={{ paddingRight: barWidth }}>
            <div className={cn(LINE, "py-1.5")}>
              <Checkbox
                label={t("home.selectAll")}
                checked={selected.length > 0 && selected.length === shown.length}
                isPartial={selected.length > 0 && selected.length < shown.length}
                disabled={shown.length === 0}
                onChange={() => setSelectedIds(selected.length === shown.length ? [] : shown.map((project) => project.id))}
              />
              <div className={COLUMNS.tag}>
                <Dropdown
                  label={t("home.tags")}
                  isPlain
                  sections={[
                    [
                      { label: t("home.all"), detail: `${projects.length}`, isChosen: chosen.length === 0, run: () => choose([]) },
                      ...tags.map((tag) => ({
                        label: tag.name,
                        // How many are left when it is chosen too.
                        detail: `${narrowed.filter((project) => project.tag_ids.includes(tag.id)).length}`,
                        isChosen: chosen.includes(tag.id),
                        keepsOpen: true,
                        run: () => toggle(tag.id),
                      })),
                    ],
                  ]}
                >
                  {chosen.length === 0
                    ? t("home.tags")
                    : tags
                        .filter((tag) => chosen.includes(tag.id))
                        .map((tag) => tag.name)
                        .join(", ")}
                </Dropdown>
              </div>
              <label className="flex h-row-target min-w-0 flex-1 items-center gap-2">
                <Search className="size-icon shrink-0 text-muted-foreground" />
                <input
                  value={typed}
                  onChange={(e) => setTyped(e.target.value)}
                  onKeyDown={(e) => e.key === "Escape" && setTyped("")}
                  placeholder={t(canAsk && isAsking ? "home.ask" : "home.search")}
                  aria-label={t(canAsk && isAsking ? "home.ask" : "home.search")}
                  className="min-w-0 flex-1 truncate bg-transparent text-body outline-none placeholder:text-muted-foreground"
                />
                {typed && (
                  <button type="button" aria-label={t("home.clearSearch")} onClick={() => setTyped("")}>
                    <X className="size-icon text-muted-foreground hover:text-foreground" />
                  </button>
                )}
              </label>
              <ModelButton
                size="row"
                label={t("find.kinds.meaning")}
                isPressed={canAsk && isAsking}
                canUse={canAsk}
                onUse={() => setAsking(!isAsking)}
                model={<MeaningModel />}
              >
                <MeaningIcon />
              </ModelButton>
              <div className={COLUMNS.venue}>
                <Dropdown
                  label={t("home.edit.fields.venue")}
                  isPlain
                  sections={[
                    [
                      { label: t("home.all"), detail: `${withTag.length}`, isChosen: venue === null, run: () => chooseVenue(null) },
                      ...venues.map((name) => ({
                        label: name,
                        detail: `${withTag.filter((project) => venueOf(project) === name).length}`,
                        isChosen: name === venue,
                        run: () => chooseVenue(name),
                      })),
                    ],
                  ]}
                >
                  {venue ?? t("home.edit.fields.venue")}
                </Dropdown>
              </div>
              <div className={cn(COLUMNS.order, "flex items-center")}>
                <button
                  type="button"
                  aria-label={t(isAscending ? "home.ascending" : "home.descending")}
                  title={t(isAscending ? "home.ascending" : "home.descending")}
                  onClick={() => sortBy(order, !isAscending)}
                  className={cn(
                    ORDER_PARTS.arrow,
                    "flex h-row-target items-center justify-center rounded-md text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&_svg]:size-4",
                  )}
                >
                  {isAscending ? <ArrowUp /> : <ArrowDown />}
                </button>
                <Dropdown
                  label={t("home.order")}
                  isPlain
                  className={cn("mx-0", ORDER_PARTS.text)}
                  sections={[
                    PROJECT_ORDERS.map((o) => ({
                      label: t(`home.orders.${o}`),
                      isChosen: o === order,
                      run: () => o !== order && sortBy(o, false),
                    })),
                  ]}
                >
                  {t(`home.orders.${order}`)}
                </Dropdown>
              </div>
              <div className={COLUMNS.status}>
                <Dropdown
                  label={t("home.status")}
                  isPlain
                  sections={[
                    [
                      { label: t("home.all"), detail: `${narrowed.length}`, isChosen: !status, run: () => setStatus(null) },
                      ...STATUSES.map((s) => ({
                        label: t(`status.${s}`),
                        detail: `${narrowed.filter((project) => project.status === s).length}`,
                        isChosen: s === status,
                        run: () => setStatus(s),
                      })),
                    ],
                  ]}
                >
                  {status ? t(`status.${status}`) : t("home.anyStatus")}
                </Dropdown>
              </div>
            </div>
          </div>
          <div ref={setScroller} className="thin-scroll min-h-0 overflow-y-auto [scrollbar-gutter:auto]!">
            {isOnlyInText || question ? null : shown.length === 0 ? (
              <div className="flex flex-col items-center gap-3 px-4 py-12 text-center text-body text-muted-foreground">
                {t(isFiltered ? "home.noMatch" : "home.noProjects")}
                {!isFiltered && (
                  <Button onClick={() => setIngestOpen(true)}>
                    <Plus />
                    {t("nav.addPaper")}
                  </Button>
                )}
                {isFiltered && (
                  <Button
                    variant="outline"
                    onClick={() => {
                      setTyped("")
                      setStatus(null)
                      choose([])
                      chooseVenue(null)
                    }}
                  >
                    {t("home.showAll")}
                  </Button>
                )}
              </div>
            ) : (
              <ProjectList projects={shown} selectedIds={selectedSet} chosenTags={chosen} chosenVenue={venue} order={order} actions={actions} scroller={scroller} />
            )}
            <div className="px-5 py-4 empty:hidden">
              {question ? <ClosePassages question={question} /> : <FoundPapers text={typed.trim()} papers={inText} search={search} />}
            </div>
          </div>
        </div>
      </div>
    </div>
  )
}
