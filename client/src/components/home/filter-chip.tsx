import type { MouseEvent } from "react"

interface Props {
  name: string
  /** All of the name, where `name` is a short one. */
  wholeName?: string | null
  /** Whether the list is filtered by it. */
  isChosen: boolean
  onFilter: () => void
  onContextMenu?: (e: MouseEvent) => void
}

/** What papers have in common, which filters the list by a press. */
export function FilterChip({ name, wholeName, isChosen, onFilter, onContextMenu }: Props) {
  return (
    <button
      type="button"
      title={wholeName ?? name}
      aria-pressed={isChosen}
      onClick={onFilter}
      onContextMenu={onContextMenu}
      className="h-7 max-w-full truncate rounded-full bg-foreground/6 px-2.5 text-label outline-none transition-colors hover:bg-foreground/12 focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-foreground aria-pressed:text-background"
    >
      {name}
    </button>
  )
}
