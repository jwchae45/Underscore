import { memo, useState, type SyntheticEvent } from "react"
import { useTranslation } from "react-i18next"
import { Check, CloudUpload, Pencil, Tag as TagIcon, Trash2 } from "lucide-react"
import { PaperTitle } from "@/components/paper-title"
import { HighlightIcon, NoteIcon, OpenPaperIcon } from "@/lib/icons"
import { isTextInput } from "@/lib/keyboard"
import { openMenu, SEPARATOR } from "@/stores/context-menu-store"
import { Failure } from "@/components/failure"
import { WaitingDots } from "@/components/waiting-dots"
import { Dropdown } from "@/components/ui/dropdown"
import { Checkbox } from "@/components/ui/checkbox"
import { useAppStore } from "@/stores/app-store"
import { useReader } from "@/stores/reader-store"
import { useStorageStore } from "@/stores/storage-store"
import * as api from "@/lib/api"
import type { Project, ProjectStatus, Tag } from "@/lib/types"
import { authorLine, localTime, sinceThen, yearAndMonth } from "@/lib/format"
import type { ProjectOrder } from "@/lib/prefs"
import { cn } from "@/lib/utils"
import { FilterChip } from "./filter-chip"
import { ProjectTags } from "./project-tags"

export const STATUSES: ProjectStatus[] = ["planned", "reading", "done"]

/** The controls above the list and every row of it stand in the same columns with the same margins. */
export const LINE = "flex items-center gap-4 px-5 lg:gap-6"
export const COLUMNS = { tag: "w-36 shrink-0 lg:w-52", venue: "w-24 shrink-0 lg:w-32", order: "w-34 shrink-0 lg:w-40", status: "w-24 shrink-0" }
/** In the column of the order: the arrow, and the name of the order with what stands under it. */
export const ORDER_PARTS = { arrow: "-ml-1.5 w-7 shrink-0", text: "min-w-0 px-1.5" }

/** What the venue of a project goes by, in its row and in the filter. */
export const venueOf = (project: Project) => project.venue_short ?? project.venue

/** As `2026-02`, or only the year where the month is not known. */
export const publishedIn = ({ published, year }: Project) => published ?? (year === null ? null : `${year}`)

/** What a row asks of the list. */
export type RowActions = {
  filter: (tagId: string) => void
  filterByVenue: (venue: string) => void
  select: (id: string, how: SelectHow) => void
  /** A plain click, which is the `nth` of a row of quick ones. */
  press: (id: string, nth: number) => void
  /** A double click. */
  pressTwice: (open: () => void) => void
  edit: (project: Project) => void
  remove: (project: Project) => unknown
  /** All that a menu on the row of a project is about. */
  together: (project: Project) => Project[]
}

interface Props {
  project: Project
  chosenTags: string[]
  chosenVenue: string | null
  /** What the list is sorted by, which the row shows. */
  order: ProjectOrder
  isSelected: boolean
  /** The same for as long as the list is there, so that a row is only rendered again when something of it changes. */
  actions: RowActions
  index: number
  measure: (row: HTMLElement | null) => void
}

/** Only this one, this one more or less, or all from the last one to this one. */
export type SelectHow = "only" | "toggle" | "range"

/** Whether an event is about the row itself, not about a control on it or a menu that belongs to one. */
const isOnRow = ({ target, currentTarget }: SyntheticEvent) =>
  target instanceof Element && currentTarget.contains(target) && !target.closest("button, input, label")

export const ProjectRow = memo(function ProjectRow({ project, chosenTags, chosenVenue, order, isSelected, actions, index, measure }: Props) {
  const { t } = useTranslation()
  const venue = venueOf(project)
  const openProject = useAppStore((s) => s.openProject)
  const reader = useReader()
  const refreshProjects = useAppStore((s) => s.refreshProjects)
  const tags = useAppStore((s) => s.tags)
  const isIdentifying = useAppStore((s) => s.identifying.includes(project.root_paper_key))
  const onSelect = (how: SelectHow) => actions.select(project.id, how)
  const [error, setError] = useState<unknown>(null)

  async function attempt(action: () => Promise<void>) {
    setError(null)
    try {
      await action()
    } catch (err) {
      setError(err)
    }
  }

  // With Notion as the primary storage every paper goes there anyway.
  const canGoToNotion = useStorageStore((s) => s.state?.connection != null && s.state.storage.primary !== "notion")
  async function sendToNotion() {
    await api.notionWant(project.root_paper_key)
    await api.storageBackUp()
  }

  async function setStatus(status: ProjectStatus, projects: Project[]) {
    for (const one of projects) if (one.status !== status) await api.projectSetStatus(one.id, status)
    await refreshProjects()
  }

  /** Given to all, unless all have it. */
  async function toggleTag({ id }: Tag, projects: Project[]) {
    const isOnAll = projects.every((one) => one.tag_ids.includes(id))
    for (const { id: projectId, tag_ids: ids } of projects) {
      if (ids.includes(id) === isOnAll) await api.projectSetTags(projectId, isOnAll ? ids.filter((other) => other !== id) : [...ids, id])
    }
    await refreshProjects()
  }

  const subtitle = (
    <div className="mt-0.5 flex gap-1 text-label text-muted-foreground">
      <span className="truncate">{authorLine(project.authors)}</span>
      {project.year && <span>({project.year})</span>}
    </div>
  )

  return (
    <div
      ref={measure}
      data-index={index}
      role="row"
      aria-rowindex={index + 1}
      tabIndex={0}
      aria-selected={isSelected}
      className="select-none border-b py-3 outline-none last:border-b-0 hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring aria-selected:bg-accent"
      onClick={(e) => {
        if (!isOnRow(e)) return
        if (e.shiftKey) onSelect("range")
        else if (e.ctrlKey || e.metaKey) onSelect("toggle")
        else actions.press(project.id, e.detail)
      }}
      // Also the first press of a double click brings it.
      onFocus={(e) => {
        if (e.target !== e.currentTarget) return
        // What fails here fails in the opening too, which says why.
        void api.projectPrepare(project.id, reader.getState().scale * devicePixelRatio).catch(() => {})
      }}
      onDoubleClick={(e) => isOnRow(e) && actions.pressTwice(() => void attempt(() => openProject(project.id)))}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget) return
        if (e.key === "Enter") void attempt(() => openProject(project.id))
        if (e.key === " ") {
          e.preventDefault()
          onSelect("toggle")
        }
      }}
      onContextMenu={(e) => {
        if (isTextInput(e.target)) return
        if (!isSelected) onSelect("only")
        const all = actions.together(project)
        openMenu(e, [
          ...(all.length === 1
            ? [
                { kind: "action", label: t("menu.openProject"), icon: OpenPaperIcon, run: () => attempt(() => openProject(project.id)) } as const,
                { kind: "action", label: t("common.edit"), icon: Pencil, run: () => actions.edit(project) } as const,
                SEPARATOR,
              ]
            : []),
          ...STATUSES.map((status) => ({
            kind: "action" as const,
            label: t(`status.${status}`),
            icon: all.every((one) => one.status === status) ? Check : undefined,
            run: () => attempt(() => setStatus(status, all)),
          })),
          SEPARATOR,
          ...tags.map((tag) => ({
            kind: "action" as const,
            label: tag.name,
            icon: all.every((one) => one.tag_ids.includes(tag.id)) ? Check : TagIcon,
            run: () => attempt(() => toggleTag(tag, all)),
          })),
          ...(tags.length > 0 ? [SEPARATOR] : []),
          ...(canGoToNotion && all.length === 1
            ? [{ kind: "action", label: t("storage.alsoInNotion"), icon: CloudUpload, run: () => attempt(sendToNotion) } as const, SEPARATOR]
            : []),
          { kind: "action", label: t("common.delete"), icon: Trash2, isDestructive: true, run: () => actions.remove(project) },
        ])
      }}
    >
      <div className={LINE}>
        <Checkbox label={t("home.select")} checked={isSelected} onChange={() => onSelect("toggle")} />
        <ProjectTags project={project} chosen={chosenTags} onFilter={actions.filter} attempt={attempt} className={COLUMNS.tag} />
        <div className="min-w-0 flex-1">
          <div title={project.name} className="line-clamp-2 text-body font-medium">
            {isIdentifying ? <WaitingDots /> : <PaperTitle text={project.name} />}
          </div>
          {subtitle}
        </div>
        <Traces project={project} />
        <div className={cn(COLUMNS.venue, "flex")}>
          {venue && <FilterChip name={venue} wholeName={project.venue} isChosen={venue === chosenVenue} onFilter={() => actions.filterByVenue(venue)} />}
        </div>
        <div className={cn(COLUMNS.order, "flex text-label text-muted-foreground")}>
          <span className={ORDER_PARTS.arrow} />
          <div className={cn(ORDER_PARTS.text, "truncate")}>
            <SortedBy project={project} order={order} />
          </div>
        </div>
        <div className={COLUMNS.status}>
          <Dropdown
            label={t("home.status")}
            isPlain
            sections={[STATUSES.map((s) => ({ label: t(`status.${s}`), isChosen: s === project.status, run: () => attempt(() => setStatus(s, [project])) }))]}
          >
            {t(`status.${project.status}`)}
          </Dropdown>
        </div>
      </div>
      {error !== null && <Failure error={error} className="mt-1 px-5 text-label" />}
    </div>
  )
})

/** What gives a project its place in the list. */
function SortedBy({ project, order }: { project: Project; order: ProjectOrder }) {
  const { t, i18n } = useTranslation()
  if (order === "published") return yearAndMonth(publishedIn(project))
  // Making a project opens it.
  const at = order === "added" ? project.created_at : (project.opened_at ?? project.created_at)
  return (
    <time dateTime={at} title={`${t(`home.orders.${order}`)}: ${localTime(at)}`}>
      {sinceThen(at, i18n.language)}
    </time>
  )
}

/** How many marks the paper of a project has. */
function Traces({ project }: { project: Project }) {
  const { t } = useTranslation()
  const { highlight_count, note_count } = project
  const marks = [
    { icon: HighlightIcon, count: highlight_count, label: t("sidebar.highlights") },
    { icon: NoteIcon, count: note_count, label: t("sidebar.notes") },
  ]
  return (
    <div className="hidden shrink-0 items-center gap-5 text-label text-muted-foreground lg:flex">
      <div className="flex items-center gap-2">
        {marks.map(({ icon: Icon, count, label }) => (
          <span key={label} title={label} className={cn("flex w-9 items-center gap-1 tabular-nums", count === 0 && "invisible")}>
            <Icon className="size-4" />
            {count}
          </span>
        ))}
      </div>
    </div>
  )
}
