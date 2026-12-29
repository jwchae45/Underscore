import type { ComponentProps } from "react"
import { cn } from "@/lib/utils"

interface Props extends Omit<ComponentProps<"button">, "color" | "children"> {
  color: string
  label: string
  isChosen: boolean
}

/** A color to choose. What can be hit is larger than the color that is seen. */
export function Swatch({ color, label, isChosen, className, ...props }: Props) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={isChosen}
      className={cn(
        "flex size-row-target shrink-0 items-center justify-center rounded-md outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
        className,
      )}
      {...props}
    >
      <span
        className={cn(
          "size-icon rounded-full border border-black/15",
          isChosen && "ring-2 ring-foreground ring-offset-2 ring-offset-background",
        )}
        style={{ background: color }}
      />
    </button>
  )
}
