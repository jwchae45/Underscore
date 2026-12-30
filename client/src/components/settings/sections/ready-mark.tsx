import { CheckCircle2 } from "lucide-react"

/** After the name of what can be used right away. */
export function ReadyMark({ label }: { label: string }) {
  return <CheckCircle2 role="img" aria-label={label} className="size-icon shrink-0 text-emerald-600 dark:text-emerald-400" />
}
