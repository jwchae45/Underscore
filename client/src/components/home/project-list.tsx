import { useLayoutEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { useVirtualizer } from "@tanstack/react-virtual"
import type { Project } from "@/lib/types"
import { ProjectRow, type RowActions } from "./project-row"

/** A row whose title fits on one line, until it is measured. */
const USUAL_ROW_PX = 71
const ROWS_BEYOND = 8

interface Props {
  projects: Project[]
  selectedIds: Set<string>
  chosenTags: string[]
  actions: RowActions
  /** What the list scrolls in, with other things above it. */
  scroller: HTMLElement | null
}

/** Only the rows in and around the view are there, because a library can have hundreds. */
export function ProjectList({ projects, selectedIds, chosenTags, actions, scroller }: Props) {
  const { t } = useTranslation()
  const list = useRef<HTMLDivElement>(null)
  const [above, setAbove] = useState(0)
  useLayoutEffect(() => {
    if (scroller) setAbove(list.current!.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop)
  })
  const rows = useVirtualizer({
    count: projects.length,
    getScrollElement: () => scroller,
    estimateSize: () => USUAL_ROW_PX,
    getItemKey: (index) => projects[index].id,
    overscan: ROWS_BEYOND,
    scrollMargin: above,
  })
  const shown = rows.getVirtualItems()
  const before = shown.length > 0 ? shown[0].start - above : 0
  const after = shown.length > 0 ? rows.getTotalSize() - (shown[shown.length - 1].end - above) : 0
  return (
    <div
      ref={list}
      role="grid"
      aria-label={t("home.projects")}
      aria-multiselectable
      aria-rowcount={projects.length}
      style={{ paddingTop: before, paddingBottom: after }}
    >
      {shown.map(({ index, key }) => (
        <ProjectRow
          key={key}
          index={index}
          measure={rows.measureElement}
          project={projects[index]}
          chosenTags={chosenTags}
          isSelected={selectedIds.has(projects[index].id)}
          actions={actions}
        />
      ))}
    </div>
  )
}
