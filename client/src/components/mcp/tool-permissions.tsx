import { useState } from "react"
import { useTranslation } from "react-i18next"
import { ChevronDown } from "lucide-react"
import { Checkbox } from "@/components/ui/checkbox"
import { IconButton } from "@/components/ui/icon-button"
import { Segmented } from "@/components/ui/segmented"
import { accessesOf, accessOf, TOOL_GROUPS, toolsOf, withAccess, type ToolGroup } from "@/lib/mcp-tools"
import { cn } from "@/lib/utils"

interface Props {
  denied: string[]
  isDisabled: boolean
  onChange: (denied: string[]) => void
}

/** What AI apps may do, for groups of tools and for each one. */
export function ToolPermissions({ denied, isDisabled, onChange }: Props) {
  return (
    <div className={cn("divide-y rounded-md border text-body", isDisabled && "opacity-50")}>
      {TOOL_GROUPS.map((group) => (
        <Group key={group.id} group={group} denied={denied} isDisabled={isDisabled} onChange={onChange} />
      ))}
    </div>
  )
}

function Group({ group, denied, isDisabled, onChange }: Props & { group: ToolGroup }) {
  const { t } = useTranslation()
  const [isOpen, setOpen] = useState(false)
  const refused = new Set(denied)
  const access = accessOf(group, refused)
  const tools = toolsOf(group)
  const accesses = accessesOf(group)
  const name = t(`mcp.groups.${group.id}`)
  // One that only reads or only writes is allowed or denied.
  const nameOf = (one: (typeof accesses)[number]) => t(one === "none" ? "mcp.deny" : accesses.length === 2 ? "mcp.allow" : `mcp.${one}`)
  return (
    <div>
      <div className="flex items-center gap-2 py-1.5 pl-3 pr-1.5">
        <span className="min-w-0 flex-1">
          <span className="block truncate font-medium">{name}</span>
          {access === null && (
            <span className="block text-label text-muted-foreground">{t("mcp.some", { count: tools.filter((tool) => !refused.has(tool)).length, all: tools.length })}</span>
          )}
        </span>
        <Segmented
          label={name}
          className="[&>button]:px-3"
          disabled={isDisabled}
          options={accesses.map((value) => ({ value, label: nameOf(value) }))}
          value={access ?? ("" as never)}
          onChange={(chosen) => onChange(withAccess(group, chosen, denied))}
        />
        {tools.length > 1 ? (
          <IconButton size="row" label={t("mcp.each")} aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
            <ChevronDown className={cn("transition-transform", isOpen && "rotate-180")} />
          </IconButton>
        ) : (
          <span className="size-row-target shrink-0" />
        )}
      </div>
      {isOpen && (
        <ul className="grid grid-cols-2 gap-x-4 pb-2 pl-3 pr-3">
          {tools.map((tool) => {
            const id = `mcp-tool-${tool}`
            const toolName = t(`mcp.tools.${tool}`)
            return (
              <li key={tool} className="flex min-w-0 items-center gap-3">
                <Checkbox
                  id={id}
                  label={toolName}
                  checked={!refused.has(tool)}
                  disabled={isDisabled}
                  onChange={(e) => onChange(e.target.checked ? denied.filter((one) => one !== tool) : [...denied, tool])}
                />
                <label htmlFor={id} className="min-w-0 truncate" title={tool}>
                  {toolName}
                </label>
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}
