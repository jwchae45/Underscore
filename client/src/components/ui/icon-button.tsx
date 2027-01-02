import type { ComponentProps } from "react"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { keysOf, type Shortcut } from "@/lib/shortcuts"
import { cn } from "@/lib/utils"

interface Props extends Omit<ComponentProps<typeof TooltipTrigger>, "children"> {
  label: string
  /** Its keys stand beside the label. */
  shortcut?: Shortcut
  /** `bar` for a toolbar, `row` for an item of a list. */
  size?: "bar" | "row"
  isDestructive?: boolean
  side?: ComponentProps<typeof TooltipContent>["side"]
  /** Only read out. */
  hasNoTooltip?: boolean
  children: React.ReactNode
}

/** A button that shows only an icon. Its label is read out and shown next to it. */
export function IconButton({ label, shortcut, size = "bar", isDestructive, side = "bottom", hasNoTooltip, className, onClick, disabled, children, ...props }: Props) {
  return (
    <Tooltip disabled={hasNoTooltip}>
      <TooltipTrigger
        type="button"
        // The trigger takes `disabled` for the tooltip alone.
        render={<button disabled={disabled} />}
        aria-label={label}
        className={cn(
          "flex shrink-0 items-center justify-center rounded-md text-muted-foreground outline-none transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-foreground/12 aria-pressed:text-foreground disabled:pointer-events-none disabled:opacity-40 [&_svg]:size-icon",
          size === "bar" ? "size-target" : "size-row-target",
          isDestructive && "hover:text-destructive",
          className,
        )}
        {...props}
        onClick={(e) => {
          // A press of the mouse leaves the focus behind, and the next key would draw the ring for the keyboard.
          if (e.detail > 0) e.currentTarget.blur()
          onClick?.(e)
        }}
      >
        {children}
      </TooltipTrigger>
      <TooltipContent side={side}>
        {label}
        {shortcut && <span className="opacity-60">{keysOf(shortcut)}</span>}
      </TooltipContent>
    </Tooltip>
  )
}
