import { useRef, useState, type KeyboardEvent, type PointerEvent } from "react"
import { useTranslation } from "react-i18next"
import { Eye, EyeOff } from "lucide-react"
import { IconButton } from "@/components/ui/icon-button"
import { Label } from "@/components/ui/label"
import { TOOL_ICONS } from "@/lib/tool-icons"
import { cn } from "@/lib/utils"
import type { DraftProps } from "../settings-draft"

interface Drag {
  from: number
  to: number
  startY: number
  /** How far the row is moved from its place, in pixels. */
  by: number
  rowHeight: number
}

function moved<T>(items: T[], from: number, to: number): T[] {
  const rest = items.filter((_, i) => i !== from)
  return [...rest.slice(0, to), items[from], ...rest.slice(to)]
}

export function SidebarSection({ draft: { sidebarTools: tools }, edit }: DraftProps) {
  const { t } = useTranslation()
  const list = useRef<HTMLOListElement>(null)
  const [drag, setDrag] = useState<Drag | null>(null)

  const move = (from: number, to: number) => from !== to && edit({ sidebarTools: moved(tools, from, to) })

  function grab(e: PointerEvent<HTMLLIElement>, index: number) {
    if (e.button !== 0 || (e.target instanceof Element && e.target.closest("[data-visibility]"))) return
    e.currentTarget.setPointerCapture(e.pointerId)
    setDrag({ from: index, to: index, startY: e.clientY, by: 0, rowHeight: list.current!.offsetHeight / tools.length })
  }

  function follow(e: PointerEvent) {
    if (!drag) return
    const { from, startY, rowHeight } = drag
    const by = Math.max(-from * rowHeight, Math.min((tools.length - 1 - from) * rowHeight, e.clientY - startY))
    setDrag({ ...drag, by, to: from + Math.round(by / rowHeight) })
  }

  function drop() {
    if (drag) move(drag.from, drag.to)
    setDrag(null)
  }

  function onKeyDown(e: KeyboardEvent, index: number) {
    const to = index + (e.key === "ArrowUp" ? -1 : e.key === "ArrowDown" ? 1 : 0)
    if (to === index) return
    e.preventDefault()
    if (tools[to]) move(index, to)
  }

  /** Where a row is shown while another one is dragged past it. */
  function shift(index: number): number {
    if (!drag) return 0
    const { from, to, by, rowHeight } = drag
    if (index === from) return by
    if (index > from && index <= to) return -rowHeight
    if (index < from && index >= to) return rowHeight
    return 0
  }

  return (
    <div className="space-y-2">
      <Label>{t("settings.sidebar.tools")}</Label>
      <ol ref={list} className="rounded-md border text-body">
        {tools.map(({ id, isHidden }, index) => {
          const Icon = TOOL_ICONS[id]
          return (
            <li
              key={id}
              onPointerDown={(e) => grab(e, index)}
              onPointerMove={follow}
              onPointerUp={drop}
              onPointerCancel={() => setDrag(null)}
              style={{ transform: `translateY(${shift(index)}px)` }}
              className={cn(
                "relative flex cursor-grab touch-none select-none items-center gap-2 bg-background py-1.5 pl-2 pr-2 not-last:border-b first:rounded-t-md last:rounded-b-md",
                drag && (drag.from === index ? "z-10 cursor-grabbing shadow-md" : "transition-transform"),
              )}
            >
              <button
                type="button"
                aria-label={t("settings.sidebar.move", { name: t(`sidebar.${id}`) })}
                onKeyDown={(e) => onKeyDown(e, index)}
                className="flex size-row-target shrink-0 cursor-[inherit] items-center justify-center rounded-md text-muted-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring [&_svg]:size-icon"
              >
                <Icon />
              </button>
              <span className={cn("flex-1", isHidden && "text-muted-foreground")}>{t(`sidebar.${id}`)}</span>
              <span data-visibility>
                <IconButton
                  size="row"
                  label={t(isHidden ? "settings.sidebar.show" : "settings.sidebar.hide")}
                  onClick={() => edit({ sidebarTools: tools.map((tool) => (tool.id === id ? { id, isHidden: !isHidden } : tool)) })}
                >
                  {isHidden ? <EyeOff /> : <Eye />}
                </IconButton>
              </span>
            </li>
          )
        })}
      </ol>
    </div>
  )
}
