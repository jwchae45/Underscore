import type { ReactNode } from "react"

interface Props {
  title: string
  /** At the end of the line of the title. */
  actions?: ReactNode
  children: ReactNode
}

/** A part of a section with a name of its own. */
export function Part({ title, actions, children }: Props) {
  return (
    <section className="space-y-4 not-first:border-t not-first:pt-6">
      <div className="flex items-center justify-between">
        <h3 className="text-body font-semibold">{title}</h3>
        {actions}
      </div>
      {children}
    </section>
  )
}
