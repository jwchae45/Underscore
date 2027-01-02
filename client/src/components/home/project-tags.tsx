import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Filter, Pencil, Plus, Trash2, X } from "lucide-react"
import { NameInput } from "@/components/name-input"
import { Dropdown } from "@/components/ui/dropdown"
import * as api from "@/lib/api"
import type { Project, Tag } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useAppDialog } from "@/stores/app-dialog-store"
import { useAppStore } from "@/stores/app-store"
import { openMenu, SEPARATOR } from "@/stores/context-menu-store"

interface Props {
  project: Project
  /** The tags the list is filtered by. */
  chosen: string[]
  onFilter: (tagId: string) => void
  /** Runs a change and shows its failure on the row. */
  attempt: (action: () => Promise<void>) => Promise<void>
  className?: string
}

/** Every tag of a project, and a button that adds more. */
export function ProjectTags({ project, chosen, onFilter, attempt, className }: Props) {
  const { t } = useTranslation()
  const appDialog = useAppDialog()
  const tags = useAppStore((s) => s.tags)
  const refreshProjects = useAppStore((s) => s.refreshProjects)
  /** The tag whose name is typed, or `new`. */
  const [naming, setNaming] = useState<string | null>(null)
  const ids = project.tag_ids

  const change = (action: () => Promise<unknown>) =>
    void attempt(async () => {
      await action()
      await refreshProjects()
    })
  const setTags = (next: string[]) => api.projectSetTags(project.id, next)
  const toggle = ({ id }: Tag) => change(() => setTags(ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id]))

  function finish(name: string | null) {
    const renamed = naming
    setNaming(null)
    if (!name || !renamed) return
    change(async () => {
      if (renamed === "new") await setTags([...ids, (await api.tagCreate(name)).id])
      else await api.tagRename(renamed, name)
    })
  }

  async function remove(tag: Tag) {
    const ok = await appDialog.confirm({
      title: t("home.deleteTag"),
      message: t("home.deleteTagMessage", { name: tag.name }),
      confirmLabel: t("common.delete"),
      variant: "destructive",
    })
    if (ok) change(() => api.tagDelete(tag.id))
  }

  const field = (name: string) => <NameInput name={name} onDone={finish} className="h-7 w-full rounded-full px-3 text-label" />

  return (
    <div className={cn("flex flex-wrap items-center gap-1", className)}>
      {tags
        .filter((tag) => ids.includes(tag.id))
        .map((tag) =>
          naming === tag.id ? (
            <div key={tag.id} className="w-full">
              {field(tag.name)}
            </div>
          ) : (
            <button
              key={tag.id}
              type="button"
              title={tag.name}
              aria-pressed={chosen.includes(tag.id)}
              onClick={() => onFilter(tag.id)}
              onContextMenu={(e) =>
                openMenu(e, [
                  { kind: "action", label: t("home.filterByTag"), icon: Filter, run: () => onFilter(tag.id) },
                  { kind: "action", label: t("home.takeOffTag"), icon: X, run: () => toggle(tag) },
                  SEPARATOR,
                  { kind: "action", label: t("home.renameTag"), icon: Pencil, run: () => setNaming(tag.id) },
                  { kind: "action", label: t("home.deleteTag"), icon: Trash2, isDestructive: true, run: () => remove(tag) },
                ])
              }
              className="h-7 max-w-full truncate rounded-full bg-foreground/6 px-2.5 text-label outline-none transition-colors hover:bg-foreground/12 focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-foreground aria-pressed:text-background"
            >
              {tag.name}
            </button>
          ),
        )}
      {naming === "new" ? (
        field("")
      ) : (
        <Dropdown
          label={t("home.addTag")}
          hasNoArrow
          className={cn(
            "h-7 rounded-full border-0 bg-transparent px-1.5 text-muted-foreground hover:text-foreground",
            ids.length === 0 && "-ml-1.5",
          )}
          sections={[
            [{ label: t("home.newTag"), icon: Plus, run: () => setNaming("new") }],
            tags.map((tag) => ({ label: tag.name, isChosen: ids.includes(tag.id), keepsOpen: true, run: () => toggle(tag) })),
          ]}
        >
          <Plus className="size-4" />
        </Dropdown>
      )}
    </div>
  )
}
