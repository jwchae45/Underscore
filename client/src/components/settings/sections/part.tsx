import type { ComponentType, ReactNode } from "react"

interface Props {
  /** To go to it from elsewhere. */
  id?: string
  title: string
  icon?: ComponentType<{ className?: string }>
  /** At the end of the line of the title. */
  actions?: ReactNode
  children?: ReactNode
}

/** A part of a section with a name of its own. */
export function Part({ id, title, icon: Icon, actions, children }: Props) {
  return (
    <section id={id} className="scroll-mt-6 space-y-3 not-first:pt-4">
      <div className="flex items-center justify-between">
        <h3 className="flex items-center gap-2.5 text-body font-semibold">
          {Icon && <Icon className="size-icon shrink-0" />}
          {title}
        </h3>
        {actions}
      </div>
      {children}
    </section>
  )
}
