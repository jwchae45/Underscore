import type { ComponentProps } from "react"
import { cn } from "@/lib/utils"

/** A field that grows with what is typed, up to the height its class allows. */
export function TextArea({ className, ...props }: ComponentProps<"textarea">) {
  return (
    <textarea
      rows={1}
      className={cn(
        "thin-scroll field-sizing-content max-h-60 min-h-target w-full resize-none rounded-lg border border-input bg-transparent px-2.5 py-1.75 text-body outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 aria-invalid:border-destructive",
        className,
      )}
      {...props}
    />
  )
}
