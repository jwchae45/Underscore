import { shortKey } from "./format"
import type { Project, ProjectTab } from "./types"

export const isMainTab = (project: Project, tab: ProjectTab) => tab.paper_key === project.root_paper_key

/** What a tab is called: as the project, by the name it was given, or by the title of its paper. */
export const tabName = (project: Project, tab: ProjectTab) =>
  isMainTab(project, tab) ? project.name : (tab.name ?? tab.title ?? shortKey(tab.paper_key))

/** A name without what Windows does not take in the name of a file. */
export function asFileName(name: string): string {
  const allowed = name.replace(/[<>:"/\\|?*\u0000-\u001f]+/g, " ").replace(/\s+/g, " ")
  // The whole name can have 255 letters there, and what follows needs some.
  return allowed.trim().slice(0, 200).replace(/[. ]+$/, "")
}
