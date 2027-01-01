import { useId, type ReactNode } from "react"
import { Label } from "@/components/ui/label"
import { Switch } from "@/components/ui/switch"
import { cn } from "@/lib/utils"

interface Props {
  label: string
  isOn: boolean
  onChange: (isOn: boolean) => void
  isDisabled?: boolean
  /** Before the switch, while it is on. */
  value?: ReactNode
  /** What there is to set while it is on. */
  children?: ReactNode
}

export function SwitchRow({ label, isOn, onChange, isDisabled, value, children }: Props) {
  const id = useId()
  return (
    <div>
      <div className="flex min-h-target items-center gap-4">
        <Label htmlFor={id} className={cn("flex-1", isDisabled && "opacity-50")}>
          {label}
        </Label>
        {isOn && value}
        <Switch id={id} label={label} checked={isOn} disabled={isDisabled} onChange={onChange} />
      </div>
      {isOn && children && <div className="space-y-2 pl-6 pt-2">{children}</div>}
    </div>
  )
}
