import type { ReactNode } from "react"
import { cn } from "@/lib/utils"
import { FOLD_MS, type FoldState } from "./use-unfolding"

const isOpen = (state: FoldState) => state === "open" || state === "opening"
const motion = (state: FoldState) => ({ transitionDuration: state === "opening" || state === "closing" ? `${FOLD_MS}ms` : "0ms" })

/** What opens below a row. */
export function Fold({ state, children }: { state: FoldState; children: ReactNode }) {
  return (
    <div className={cn("grid transition-[grid-template-rows]", isOpen(state) ? "grid-rows-[1fr]" : "grid-rows-[0fr]")} style={motion(state)}>
      <div className="min-h-0 overflow-hidden">{state !== "closed" && children}</div>
    </div>
  )
}

/** Text of a row, cut after `lines` until the row opens. */
export function FoldedText({ state, lines, className, children }: { state: FoldState; lines: 1 | 2; className?: string; children: ReactNode }) {
  return (
    <span
      className={cn(
        "block overflow-hidden [interpolate-size:allow-keywords] transition-[max-height]",
        className,
        isOpen(state) ? "max-h-max" : lines === 1 ? "max-h-[1lh]" : "max-h-[2lh]",
      )}
      style={motion(state)}
    >
      <span className={cn("whitespace-pre-line break-words", state !== "closed" ? "block" : lines === 1 ? "line-clamp-1" : "line-clamp-2")}>{children}</span>
    </span>
  )
}
