import { cn } from "@/lib/utils"

interface Props<T extends string> {
  label: string
  options: readonly { value: T; label: string }[]
  value: T
  onChange: (value: T) => void
  disabled?: boolean
  className?: string
}

/** One of a few views of the same thing. */
export function Segmented<T extends string>({ label, options, value, onChange, disabled, className }: Props<T>) {
  return (
    <div role="radiogroup" aria-label={label} className={cn("flex rounded-lg bg-muted p-0.5", className)}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={value === option.value}
          disabled={disabled}
          onClick={() => onChange(option.value)}
          className={cn(
            "h-row-target flex-1 whitespace-nowrap rounded-md px-2 text-body outline-none focus-visible:ring-2 focus-visible:ring-ring",
            value === option.value ? "bg-background font-medium shadow-sm dark:bg-foreground/15" : "text-muted-foreground hover:text-foreground",
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  )
}
