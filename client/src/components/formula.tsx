import { useMemo, type ReactNode } from "react"
import { drawFormula } from "@/lib/formulas"
import { cn } from "@/lib/utils"

interface Props {
  latex: string
  isDisplay?: boolean
  className?: string
  /** Stands there when the LaTeX cannot be drawn, in place of the LaTeX. */
  undrawn?: ReactNode
}

/** A formula as it is printed. */
export function Formula({ latex, isDisplay = false, className, undrawn }: Props) {
  const drawn = useMemo(() => drawFormula(latex, isDisplay), [latex, isDisplay])
  if (drawn === null) return undrawn ?? <code className={cn("font-code break-all", className)}>{latex}</code>
  return <span role="math" aria-label={latex} className={className} dangerouslySetInnerHTML={{ __html: drawn }} />
}
