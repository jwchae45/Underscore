import type { ReactNode } from "react"
import { CheckCircle2 } from "lucide-react"

interface Props {
  /** All rows with one name are one choice. */
  group: string
  name: string
  detail?: ReactNode
  isChosen: boolean
  isDisabled?: boolean
  /** Named where it is ready to be used, for example because its key is stored. */
  ready?: string
  onChoose: () => void
  /** At the end of the row. */
  actions?: ReactNode
  /** What belongs to it, below. */
  children?: ReactNode
}

/** One of several to choose from, with what there is to set for it. */
export function ChoiceRow({ group, name, detail, isChosen, isDisabled, ready, onChoose, actions, children }: Props) {
  return (
    <div>
      <div className="flex items-center gap-3 px-3 py-2.5">
        <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
          <input type="radio" name={group} checked={isChosen} disabled={isDisabled} onChange={onChoose} className="size-4.5 shrink-0 accent-foreground" />
          <span className="min-w-0 flex-1">
            <span className="flex items-center gap-1.5 font-medium">
              <span className="truncate" title={name}>
                {name}
              </span>
              {ready && <CheckCircle2 role="img" aria-label={ready} className="size-icon shrink-0 text-emerald-600 dark:text-emerald-400" />}
            </span>
            {detail && <span className="block truncate text-label text-muted-foreground">{detail}</span>}
          </span>
        </label>
        {actions}
      </div>
      {children && <div className="space-y-4 pb-4 pl-10.5 pr-3 pt-1">{children}</div>}
    </div>
  )
}

export function ChoiceGroup({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="space-y-2">
      <h3 className="text-body font-medium">{title}</h3>
      <div className="divide-y rounded-md border text-body">{children}</div>
    </section>
  )
}
