import { useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { isImeComposing } from "@/lib/keyboard"
import { cn } from "@/lib/utils"

interface Props {
  name: string
  /** Called once, with the new name or with null when it stays as it was. */
  onDone: (name: string | null) => void
  className?: string
}

export function NameInput({ name, onDone, className }: Props) {
  const { t } = useTranslation()
  const [value, setValue] = useState(name)
  const isDone = useRef(false)
  const typed = value.trim()

  function finish(next: string | null) {
    if (isDone.current) return
    isDone.current = true
    onDone(next === name ? null : next)
  }

  return (
    <input
      autoFocus
      value={value}
      placeholder={t("common.emptyName")}
      aria-label={t("common.rename")}
      aria-invalid={!typed && value !== name}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setValue(e.target.value)}
      onBlur={() => finish(typed || null)}
      onKeyDown={(e) => {
        if (isImeComposing(e)) return
        if (e.key === "Enter" && typed) finish(typed)
        if (e.key === "Escape") {
          e.stopPropagation()
          finish(null)
        }
      }}
      className={cn(
        "min-w-0 rounded border bg-background px-1.5 py-0.5 text-foreground outline-none focus:ring-2 focus:ring-ring aria-invalid:border-destructive",
        className,
      )}
    />
  )
}
