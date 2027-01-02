import type { ReactNode, RefObject } from "react"
import { Menu } from "@base-ui/react/menu"
import { Check, ChevronDown, type LucideIcon } from "lucide-react"
import { cn } from "@/lib/utils"

export interface DropdownItem {
  label: string
  /** Shown at the end of the row, e.g. how many there are. */
  detail?: string
  icon?: LucideIcon
  isChosen?: boolean
  isDestructive?: boolean
  isDisabled?: boolean
  /** For one of several that can be chosen at once. */
  keepsOpen?: boolean
  run: () => unknown
}

interface Props {
  /** What is chosen now, on the button. */
  children: ReactNode
  /** Names the choice for assistive technology. */
  label: string
  onOpen?: () => void
  /** Groups of rows, with a line between them. */
  sections: DropdownItem[][]
  /** Leaves the room of the arrow to what is chosen. */
  hasNoArrow?: boolean
  /** Without a frame, its text at the edge of its column. */
  isPlain?: boolean
  /** What has the focus once the menu is closed, instead of the button. */
  finalFocus?: RefObject<HTMLElement | null>
  className?: string
}

export function Dropdown({ children, label, onOpen, sections, hasNoArrow, isPlain, finalFocus, className }: Props) {
  return (
    <Menu.Root onOpenChange={(isOpen) => isOpen && onOpen?.()}>
      <Menu.Trigger
        aria-label={label}
        title={label}
        className={cn(
          "flex h-row-target shrink-0 items-center gap-1.5 rounded-lg border bg-background px-3 text-body outline-none transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring data-popup-open:bg-accent",
          isPlain && "-mx-2 max-w-[calc(100%+var(--spacing)*4)] rounded-md border-0 bg-transparent px-2",
          className,
        )}
      >
        <span className="min-w-0 truncate">{children}</span>
        {!hasNoArrow && <ChevronDown className="size-4 shrink-0 text-muted-foreground" />}
      </Menu.Trigger>
      <Menu.Portal>
        {/* React hands a press in here on to the page of a paper that the button may stand on. */}
        <Menu.Positioner data-overlay side="bottom" align="start" sideOffset={4} className="z-50">
          <Menu.Popup
            finalFocus={finalFocus}
            className="thin-scroll max-h-96 w-max min-w-52 max-w-96 overflow-y-auto rounded-xl border bg-popover p-1.5 text-body text-popover-foreground shadow-lg outline-none"
          >
            {sections
              .filter((items) => items.length > 0)
              .map((items, i) => (
                <div key={i} className={cn(i > 0 && "mt-1.5 border-t pt-1.5")}>
                  {items.map((item, n) => (
                    <Menu.Item
                      key={n}
                      disabled={item.isDisabled}
                      // After the menu is gone, because it takes the focus from a field that opens.
                      onClick={() => (item.keepsOpen ? item.run() : setTimeout(item.run))}
                      closeOnClick={!item.keepsOpen}
                      className={cn(
                        "flex h-row-target cursor-default items-center gap-3 rounded-md px-2.5 outline-none data-disabled:opacity-50 data-highlighted:bg-accent",
                        item.isDestructive && "text-destructive",
                      )}
                    >
                      <span className="flex size-icon shrink-0 items-center justify-center opacity-70 [&_svg]:size-icon">
                        {item.icon ? <item.icon /> : item.isChosen && <Check />}
                      </span>
                      <span className={cn("min-w-0 flex-1 truncate", item.isChosen && "font-medium")}>{item.label}</span>
                      {item.detail && <span className="text-label tabular-nums text-muted-foreground">{item.detail}</span>}
                    </Menu.Item>
                  ))}
                </div>
              ))}
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  )
}
