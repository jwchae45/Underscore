import { useEffect } from "react"
import { useTranslation } from "react-i18next"
import { Menu } from "@base-ui/react/menu"
import { openUrl } from "@tauri-apps/plugin-opener"
import { ClipboardPaste, Copy, Scissors, TextSelect } from "lucide-react"
import { BrowserIcon } from "@/lib/icons"
import { isTextInput } from "@/lib/keyboard"
import { TEXT_COLORS } from "@/lib/note-look"
import { COLOR_IDS } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useSettings } from "@/stores/app-store"
import { openMenu, SEPARATOR, useContextMenuStore, type MenuEntry } from "@/stores/context-menu-store"

const ITEM = "flex cursor-default items-center rounded-md outline-none data-highlighted:bg-accent"

function editMenu(field: HTMLInputElement | HTMLTextAreaElement, t: (key: string) => string): MenuEntry[] {
  const { selectionStart, selectionEnd } = field
  const hasSelection = selectionStart !== selectionEnd
  // The menu took the focus, and these commands work on the field that has it.
  const inField = (act: () => unknown) => () => {
    field.focus()
    field.setSelectionRange(selectionStart, selectionEnd)
    return act()
  }
  const canRead = field.type !== "password"
  return [
    {
      kind: "action",
      label: t("menu.cut"),
      icon: Scissors,
      isDisabled: !hasSelection || !canRead,
      run: inField(() => document.execCommand("cut")),
    },
    {
      kind: "action",
      label: t("menu.copy"),
      icon: Copy,
      isDisabled: !hasSelection || !canRead,
      run: inField(() => document.execCommand("copy")),
    },
    {
      kind: "action",
      label: t("menu.paste"),
      icon: ClipboardPaste,
      run: async () => {
        const text = await navigator.clipboard.readText()
        inField(() => document.execCommand("insertText", false, text))()
      },
    },
    SEPARATOR,
    { kind: "action", label: t("menu.selectAll"), icon: TextSelect, run: inField(() => field.select()) },
  ]
}

function linkMenu(href: string, t: (key: string) => string): MenuEntry[] {
  return [
    { kind: "action", label: t("menu.openLink"), icon: BrowserIcon, run: () => openUrl(href) },
    { kind: "action", label: t("menu.copyLink"), icon: Copy, run: () => navigator.clipboard.writeText(href) },
  ]
}

/**
 * The one context menu of the app. Things that have a menu open it themselves; what is left are text fields, links and
 * selected text, and everything else has none instead of that of the browser.
 */
export function ContextMenu() {
  const { t } = useTranslation()
  const { palette } = useSettings()
  const menu = useContextMenuStore((s) => s.menu)
  const close = useContextMenuStore((s) => s.close)

  useEffect(() => {
    const onContextMenu = (e: MouseEvent) => {
      e.preventDefault()
      const { target } = e
      if (!(target instanceof Element)) return
      const field = target.closest<HTMLInputElement | HTMLTextAreaElement>("input, textarea")
      if (field && isTextInput(field)) return openMenu(e, editMenu(field, t))
      const href = target.closest("a")?.getAttribute("href")
      if (href && /^https?:/.test(href)) return openMenu(e, linkMenu(href, t))
      const selected = getSelection()
      if (selected && !selected.isCollapsed && selected.containsNode(target, true)) {
        const text = selected.toString()
        openMenu(e, [
          { kind: "action", label: t("menu.copy"), icon: Copy, run: () => navigator.clipboard.writeText(text) },
        ])
      }
    }
    window.addEventListener("contextmenu", onContextMenu)
    return () => window.removeEventListener("contextmenu", onContextMenu)
  }, [t])

  /** Only once the menu is gone, because it takes the focus from a field that the action opens. */
  function act(run: () => unknown) {
    close()
    setTimeout(run)
  }

  if (!menu) return null
  const { x, y, entries } = menu
  return (
    <Menu.Root key={`${x},${y}`} open onOpenChange={(open) => !open && close()}>
      <Menu.Portal>
        <Menu.Positioner
          anchor={{ getBoundingClientRect: () => new DOMRect(x, y, 0, 0) }}
          side="bottom"
          align="start"
          sideOffset={2}
          className="z-50"
        >
          <Menu.Popup
            finalFocus={false}
            className="thin-scroll max-h-(--available-height) min-w-56 max-w-80 overflow-y-auto rounded-xl border bg-popover p-1.5 text-body text-popover-foreground shadow-lg outline-none"
          >
            {entries.map((entry, i) => {
              if (entry.kind === "separator") return <Menu.Separator key={i} className="mx-2 my-1.5 h-px bg-border" />
              if (entry.kind === "colors" || entry.kind === "textColors") {
                const colors =
                  entry.kind === "colors"
                    ? COLOR_IDS.map((id, n) => ({ color: palette[id], label: t("tools.color", { n: n + 1 }), isChosen: entry.chosen === id, choose: () => entry.choose(id) }))
                    : [{ color: null, labelKey: "textboxes.plain" }, ...TEXT_COLORS].map(({ color, labelKey }) => ({
                        color: color ?? "black",
                        label: t(labelKey),
                        isChosen: entry.chosen === color,
                        choose: () => entry.choose(color),
                      }))
                return (
                  <div key={i} className="flex px-1.5">
                    {colors.map(({ color, label, isChosen, choose }) => (
                      <Menu.Item key={label} aria-label={label} onClick={() => act(choose)} className={cn(ITEM, "size-row-target justify-center")}>
                        <span
                          className={cn(
                            "size-icon rounded-full border border-black/15",
                            isChosen && "ring-2 ring-foreground ring-offset-2 ring-offset-popover",
                          )}
                          style={{ background: color }}
                        />
                      </Menu.Item>
                    ))}
                  </div>
                )
              }
              const { label, icon: Icon, run, isDestructive, isDisabled } = entry
              return (
                <Menu.Item
                  key={i}
                  disabled={isDisabled}
                  onClick={() => act(run)}
                  className={cn(ITEM, "h-row-target gap-3 px-2.5 data-disabled:opacity-40", isDestructive && "text-destructive")}
                >
                  <span className="flex size-icon shrink-0 items-center justify-center opacity-70 [&_svg]:size-icon">{Icon && <Icon />}</span>
                  <span className="truncate">{label}</span>
                </Menu.Item>
              )
            })}
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  )
}
