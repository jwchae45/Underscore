import type { ReactNode, Ref } from "react"
import { useTranslation } from "react-i18next"
import { Plus } from "lucide-react"
import { Button } from "@/components/ui/button"
import type { WidgetId } from "@/lib/sidebar"

interface Props {
  widget: WidgetId
  /** What acts on the whole list, next to the title. */
  actions?: ReactNode
  /** What makes a new item, below the title. */
  add?: ReactNode
  /** What chooses a part of the list, below that. */
  filter?: ReactNode
  /** What the list scrolls in. */
  scroller?: Ref<HTMLDivElement>
  children: ReactNode
}

/** The title of a widget, which stays, above its list, which scrolls. */
export function WidgetFrame({ widget, actions, add, filter, scroller, children }: Props) {
  const { t } = useTranslation()
  return (
    <section className="flex h-full flex-col">
      <header className="flex h-14 shrink-0 items-center gap-1 px-4">
        <h2 className="min-w-0 flex-1 truncate text-title">{t(`sidebar.${widget}`)}</h2>
        <div className="-mr-2.25 flex items-center gap-1 empty:hidden">{actions}</div>
      </header>
      {add && <div className="shrink-0 px-4 pb-3">{add}</div>}
      {filter && <div className="shrink-0 px-4 pb-3">{filter}</div>}
      <div ref={scroller} className="thin-scroll min-h-0 flex-1 overflow-y-auto pb-4">{children}</div>
    </section>
  )
}

/**
 * A row of a list. Its text, its last icon and the line below it end where the button above the list ends, whatever room
 * the scrollbar takes.
 */
export const ROW =
  "relative pl-4 pr-[calc(1rem-var(--scrollbar-size))] after:absolute after:bottom-0 after:left-4 after:right-[calc(1rem-var(--scrollbar-size))] after:h-px after:bg-border last:after:hidden"
/** For the icon buttons at the end of a row or a title, so that the icon ends there and not its target. */
export const TO_EDGE = "-mr-1.75"

export function EmptyWidget({ children }: { children: ReactNode }) {
  return <p className="px-4 py-2 text-body text-muted-foreground">{children}</p>
}

interface AddButtonProps {
  label: string
  /** Whether the tool that makes it is in the hand. */
  isPressed?: boolean
  isDisabled?: boolean
  onClick: () => void
}

export function AddButton({ label, isPressed, isDisabled, onClick }: AddButtonProps) {
  return (
    <Button variant="outline" aria-pressed={isPressed} disabled={isDisabled} onClick={onClick} className="w-full aria-pressed:bg-foreground/12">
      <Plus />
      {label}
    </Button>
  )
}
