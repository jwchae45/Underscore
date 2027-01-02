import { useTranslation } from "react-i18next"
import { useLongList } from "@/hooks/use-long-list"
import type { ProjectOrder } from "@/lib/prefs"
import type { Project } from "@/lib/types"
import { ProjectRow, type RowActions } from "./project-row"

/** A row whose title fits on one line, until it is measured. */
const USUAL_ROW_PX = 71

interface Props {
  projects: Project[]
  selectedIds: Set<string>
  chosenTags: string[]
  chosenVenue: string | null
  order: ProjectOrder
  actions: RowActions
  /** What the list scrolls in, with other things above it. */
  scroller: HTMLElement | null
}

export function ProjectList({ projects, selectedIds, chosenTags, chosenVenue, order, actions, scroller }: Props) {
  const { t } = useTranslation()
  const { list, indexes, measure, style } = useLongList<HTMLDivElement>({
    scroller,
    count: projects.length,
    keyOf: (index) => projects[index].id,
    usualRow: USUAL_ROW_PX,
  })
  return (
    <div
      ref={list}
      role="grid"
      aria-label={t("home.projects")}
      aria-multiselectable
      aria-rowcount={projects.length}
      style={style}
    >
      {indexes.map((index) => (
        <ProjectRow
          key={projects[index].id}
          index={index}
          measure={measure}
          project={projects[index]}
          chosenTags={chosenTags}
          chosenVenue={chosenVenue}
          order={order}
          isSelected={selectedIds.has(projects[index].id)}
          actions={actions}
        />
      ))}
    </div>
  )
}
