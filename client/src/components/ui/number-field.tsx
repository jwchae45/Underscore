import { useEffect, useState } from "react"
import { Input } from "./input"
import { Label } from "./label"

interface Props {
  id: string
  label: string
  unit: string
  step: number
  value: number
  onStore: (value: number) => void
  /** Off where the name is written before it already. */
  isNamed?: boolean
}

/** Not negative. Stored when the focus leaves it or with `Enter`. */
export function NumberField({ id, label, unit, step, value, onStore, isNamed = true }: Props) {
  const [typed, setTyped] = useState(String(value))
  useEffect(() => setTyped(String(value)), [value])
  function store() {
    const next = Number(typed)
    if (typed.trim() === "" || !Number.isFinite(next) || next < 0) return setTyped(String(value))
    if (next !== value) onStore(next)
  }
  return (
    <div className="flex items-center gap-3">
      {isNamed && (
        <Label htmlFor={id} className="flex-1">
          {label}
        </Label>
      )}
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
        className="w-28 text-right tabular-nums"
      />
      <span className="w-6 text-right text-muted-foreground">{unit}</span>
    </div>
  )
}
