import { useRef, useState, type ReactNode } from "react"
import { Popover } from "@base-ui/react/popover"
import { IconButton } from "@/components/ui/icon-button"

interface Props {
  label: string
  size?: "bar" | "row"
  isPressed: boolean
  /** Whether its model is there. */
  canUse: boolean
  onUse: () => void
  /** What there is to fetch, shown at a press until it is there. */
  model: ReactNode
  children: ReactNode
}

/** The button of a tool that needs a model. */
export function ModelButton({ label, size, isPressed, canUse, onUse, model, children }: Props) {
  const anchor = useRef<HTMLButtonElement>(null)
  const [isOffered, setOffered] = useState(false)
  const isOpen = isOffered && !canUse
  return (
    <>
      <IconButton ref={anchor} size={size} label={label} aria-pressed={isPressed} onClick={() => (canUse ? onUse() : setOffered(!isOpen))}>
        {children}
      </IconButton>
      <Popover.Root
        open={isOpen}
        onOpenChange={(_, { reason, event }) => {
          // A press of the button closes it by itself, after it has taken the focus away.
          const isElsewhere = reason === "outside-press" && !(event.target instanceof Node && anchor.current?.contains(event.target))
          if (isElsewhere || reason === "escape-key") setOffered(false)
        }}
      >
        <Popover.Portal>
          <Popover.Positioner anchor={anchor} side="bottom" align="end" sideOffset={6} collisionPadding={8} className="z-50">
            <Popover.Popup className="w-104 rounded-xl border bg-popover p-2 text-body text-popover-foreground shadow-lg outline-none">{model}</Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </>
  )
}
