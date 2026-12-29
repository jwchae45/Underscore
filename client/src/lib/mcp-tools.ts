export interface ToolGroup {
  id: "text" | "marks" | "references" | "library" | "delete" | "fetch" | "export"
  /** They change nothing. */
  reads: string[]
  writes: string[]
}

/** The tools of the MCP server, by what they are about. */
export const TOOL_GROUPS: readonly ToolGroup[] = [
  { id: "text", reads: ["read_pages", "search_papers", "ask_papers", "view_page"], writes: [] },
  { id: "marks", reads: ["get_marks"], writes: ["add_highlight", "change_highlight", "add_note", "change_note", "put_text_box", "add_capture", "change_capture"] },
  { id: "references", reads: ["get_references"], writes: ["add_reference", "change_reference"] },
  { id: "library", reads: ["get_library"], writes: ["change_project", "rename_tag", "open_tab", "close_tab", "rename_tab"] },
  { id: "delete", reads: [], writes: ["delete_mark", "delete_reference", "delete_tag", "delete_project"] },
  { id: "fetch", reads: [], writes: ["fetch_paper"] },
  { id: "export", reads: [], writes: ["export_pdf"] },
]

export type Access = "none" | "read" | "write"

export const toolsOf = ({ reads, writes }: ToolGroup) => [...reads, ...writes]

/** What can be chosen for a whole group. One that only reads or only writes is allowed or not. */
export const accessesOf = ({ reads, writes }: ToolGroup): Access[] => (reads.length > 0 && writes.length > 0 ? ["none", "read", "write"] : ["none", reads.length > 0 ? "read" : "write"])

const deniedBy = (group: ToolGroup, access: Access) => (access === "none" ? toolsOf(group) : access === "read" ? group.writes : [])

/** Null when the tools of the group were chosen one by one. */
export function accessOf(group: ToolGroup, denied: ReadonlySet<string>): Access | null {
  const own = toolsOf(group).filter((tool) => denied.has(tool)).join()
  return accessesOf(group).find((access) => deniedBy(group, access).join() === own) ?? null
}

export function withAccess(group: ToolGroup, access: Access, denied: readonly string[]): string[] {
  const tools = toolsOf(group)
  return [...denied.filter((tool) => !tools.includes(tool)), ...deniedBy(group, access)]
}
