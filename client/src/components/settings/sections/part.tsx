import type { ReactNode } from "react"

interface Props {
  /** To go to it from elsewhere. */
  id?: string
  title: string
  /** At the end of the line of the title. */
  actions?: ReactNode
  children: ReactNode
}

/** A part of a section with a name of its own. */
export function Part({ id, title, actions, children }: Props) {
  return (
    <section id={id} className="scroll-mt-6 space-y-4 not-first:border-t not-first:pt-6">
      <div className="flex items-center justify-between">
        <h3 className="text-body font-semibold">{title}</h3>
        {actions}
      </div>
      {children}
    </section>
  )
}
