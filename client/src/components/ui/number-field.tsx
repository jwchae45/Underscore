import { useEffect, useState } from "react"
import { Minus, Plus } from "lucide-react"
import { IconButton } from "./icon-button"
import { Input } from "./input"
import { Label } from "./label"
import { cn } from "@/lib/utils"

interface Props {
  id: string
  label: string
  unit: string
  step: number
  value: number
  onStore: (value: number) => void
  /** With a button on each side that goes one step, as far as the range reaches. */
  buttons?: { min: number; max: number; less: string; more: string }
  /** Off where the name is written before it already. */
  isNamed?: boolean
}

/** Not negative. Stored when the focus leaves it or with `Enter`. */
export function NumberField({ id, label, unit, step, value, onStore, buttons, isNamed = true }: Props) {
  const [typed, setTyped] = useState(String(value))
  useEffect(() => setTyped(String(value)), [value])
  function store() {
    const next = Number(typed)
    if (typed.trim() === "" || !Number.isFinite(next) || next < 0) return setTyped(String(value))
    const kept = buttons ? Math.min(buttons.max, Math.max(buttons.min, next)) : next
    setTyped(String(kept))
    if (kept !== value) onStore(kept)
  }
  const field = (
    <span className="relative">
      <Input
        id={id}
        type="number"
        aria-label={label}
        min={0}
        step={step}
        value={typed}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={store}
        onKeyDown={(e) => e.key === "Enter" && store()}
        className={cn("pr-10 text-right tabular-nums [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none", buttons ? "w-20" : "w-28")}
      />
      <span className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-muted-foreground">{unit}</span>
    </span>
  )
  return (
    <div className="flex items-center gap-3">
      {isNamed && (
        <Label htmlFor={id} className="flex-1">
          {label}
        </Label>
      )}
      {buttons ? (
        <div className="flex items-center gap-1">
          <IconButton label={buttons.less} disabled={value <= buttons.min} onClick={() => onStore(Math.max(buttons.min, value - step))}>
            <Minus />
          </IconButton>
          {field}
          <IconButton label={buttons.more} disabled={value >= buttons.max} onClick={() => onStore(Math.min(buttons.max, value + step))}>
            <Plus />
          </IconButton>
        </div>
      ) : (
        field
      )}
    </div>
  )
}
