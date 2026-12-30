import type { ComponentProps } from "react"
import { Check, Minus } from "lucide-react"
import { cn } from "@/lib/utils"

interface Props extends Omit<ComponentProps<"input">, "type" | "checked"> {
  label: string
  checked: boolean
  /** Some of what it stands for is checked. */
  isPartial?: boolean
}

/** What can be hit is larger than the box. */
export function Checkbox({ label, checked, isPartial = false, className, ...props }: Props) {
  const Mark = isPartial ? Minus : Check
  return (
    <label className={cn("flex h-row-target shrink-0 items-center", className)}>
      <span className="relative flex size-4.5">
        <input
          ref={(box) => {
            if (box) box.indeterminate = isPartial
          }}
          type="checkbox"
          checked={checked}
          aria-label={label}
          // One with an id has its name written beside it.
          title={props.id ? undefined : label}
          className="peer size-full appearance-none rounded-[5px] border border-foreground/25 outline-none transition-colors hover:border-foreground/60 checked:border-foreground checked:bg-foreground indeterminate:border-foreground indeterminate:bg-foreground focus-visible:ring-2 focus-visible:ring-ring"
          {...props}
        />
        {(checked || isPartial) && (
          <Mark strokeWidth={3} className="pointer-events-none absolute inset-0 m-auto size-3.5 text-background" />
        )}
      </span>
    </label>
  )
}
