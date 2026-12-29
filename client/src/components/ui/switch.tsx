import { cn } from "@/lib/utils"

interface Props {
  id?: string
  label: string
  checked: boolean
  disabled?: boolean
  onChange: (checked: boolean) => void
}

/** Turns something on or off at once. */
export function Switch({ id, label, checked, disabled, onChange }: Props) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cn(
        "flex h-6 w-11 shrink-0 items-center rounded-full p-0.5 outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50",
        checked ? "bg-emerald-600 dark:bg-emerald-500" : "bg-foreground/20 hover:bg-foreground/30",
      )}
    >
      <span className={cn("size-5 rounded-full bg-white shadow-sm transition-transform", checked && "translate-x-5")} />
    </button>
  )
}
