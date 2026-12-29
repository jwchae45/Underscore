import { cn } from "@/lib/utils"
import { useTabDragStore } from "@/stores/tab-drag-store"

/** Shows where a dragged tab would open. */
export function DropPlaces() {
  const over = useTabDragStore((s) => (s.spot?.before === undefined ? s.spot?.pane : undefined))
  if (!over) return null
  return (
    <div className="pointer-events-none absolute inset-0 z-40 p-3">
      <div className={cn("h-full w-1/2 rounded-xl border-2 border-primary bg-primary/15", over === "right" && "ml-auto")} />
    </div>
  )
}
