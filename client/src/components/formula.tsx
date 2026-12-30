import { useMemo } from "react"
import { drawFormula } from "@/lib/formulas"
import { cn } from "@/lib/utils"

/** A formula as it is printed, or its LaTeX where that cannot be drawn. */
export function Formula({ latex, isDisplay = false, className }: { latex: string; isDisplay?: boolean; className?: string }) {
  const drawn = useMemo(() => drawFormula(latex, isDisplay), [latex, isDisplay])
  if (drawn === null) return <code className={cn("font-code break-all", className)}>{latex}</code>
  return <span role="math" aria-label={latex} className={className} dangerouslySetInnerHTML={{ __html: drawn }} />
}
