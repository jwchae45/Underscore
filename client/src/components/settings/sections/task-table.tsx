import type { ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { Gauge, Plus, Square } from "lucide-react"
import { Dropdown, type DropdownItem } from "@/components/ui/dropdown"
import { cn } from "@/lib/utils"
import { ReadyMark } from "./ready-mark"

/** What every table has beside its numbers. */
const COLUMNS = 4

interface TableProps {
  /** The names of the numbers, the same in every language. */
  numbers: string[]
  children: ReactNode
}

export function TaskTable({ numbers, children }: TableProps) {
  return (
    <div className="@container">
      <table className="w-full table-fixed border-separate border-spacing-0 rounded-md border text-body">
        <colgroup>
          <col className="w-10 @2xl:w-12" />
          <col />
          <col span={numbers.length} className="w-14 @2xl:w-20" />
          <col className="w-17 @2xl:w-24" />
          <col className="w-25 @2xl:w-32" />
        </colgroup>
        <thead className="text-label text-muted-foreground">
          <tr className="[&>th]:border-b [&>th]:px-1 @2xl:[&>th]:px-2 [&>th]:py-2 [&>th]:text-right [&>th]:font-normal [&>th]:whitespace-nowrap">
            <th />
            <th className="text-left!">Model</th>
            {numbers.map((name) => (
              <th key={name}>{name}</th>
            ))}
            <th>Size</th>
            <th />
          </tr>
        </thead>
        <tbody className="[&>tr:not(:last-child)>td]:border-b">{children}</tbody>
      </table>
    </div>
  )
}

interface RowProps {
  /** All rows of a task are one choice. */
  group: string
  name: string
  /** Below the name: the licence, or whose model it is. */
  detail?: string | null
  isReady: boolean
  isChosen: boolean
  isDisabled?: boolean
  onChoose: () => void
  /** In the order of their names in the table. */
  numbers: ReactNode[]
  size?: ReactNode
  actions?: ReactNode
  /** What belongs to it, below. */
  children?: ReactNode
}

export function TaskRow({ group, name, detail, isReady, isChosen, isDisabled, onChoose, numbers, size, actions, children }: RowProps) {
  const { t } = useTranslation()
  return (
    <>
      <tr
        className={cn(
          "[&>td]:px-1 @2xl:[&>td]:px-2 [&>td]:py-2 [&>td]:text-right [&>td]:tabular-nums [&>td:not(:nth-child(2))]:whitespace-nowrap",
          isChosen && "[&>td]:bg-muted",
          children && "[&>td]:border-b-0!",
        )}
      >
        <td>
          <input type="radio" name={group} aria-label={name} checked={isChosen} disabled={isDisabled} onChange={onChoose} className="mx-auto block size-4.5 accent-foreground" />
        </td>
        <td className="text-left!">
          <div className="flex min-h-row-target items-center">
            <div className="min-w-0">
              <div className="flex items-center gap-2">
                <span className="line-clamp-3 font-medium break-all" title={name}>
                  {name}
                </span>
                {isReady && <ReadyMark label={t("translator.installed")} />}
              </div>
              {detail && <div className="truncate text-label text-muted-foreground">{detail}</div>}
            </div>
          </div>
        </td>
        {numbers.map((number, i) => (
          <td key={i}>{number}</td>
        ))}
        <td>{size}</td>
        <td>
          <div className="flex justify-end">{actions}</div>
        </td>
      </tr>
      {children && (
        <tr className={cn(isChosen && "[&>td]:bg-muted")}>
          <td />
          <td colSpan={COLUMNS - 1 + numbers.length} className="pb-4 pl-2 pr-4 pt-1 [&_textarea]:bg-background">
            {children}
          </td>
        </tr>
      )}
    </>
  )
}

/** The last row, with what can be added. What is being added stands above the buttons. */
export function AddRow({ numbers, isAdding, children, actions }: { numbers: string[]; isAdding: boolean; children: ReactNode; actions: ReactNode }) {
  return (
    <>
      {isAdding && (
        <tr>
          <td colSpan={COLUMNS + numbers.length}>{children}</td>
        </tr>
      )}
      <tr>
        <td colSpan={COLUMNS + numbers.length}>
          <div className="flex gap-1 px-2 py-1.5">{actions}</div>
        </td>
      </tr>
    </>
  )
}

const ADD_LOOK = "flex h-row-target items-center gap-1.5 rounded-md px-2 text-body text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"

/** Like `AddButton`, with what there is to add in a list. */
export function AddMenu({ label, sections }: { label: string; sections: DropdownItem[][] }) {
  return (
    <Dropdown label={label} sections={sections} hasNoArrow isPlain className={cn(ADD_LOOK, "mx-0 data-popup-open:text-foreground")}>
      <span className="flex items-center gap-1.5">
        <Plus className="size-5 shrink-0" />
        {label}
      </span>
    </Dropdown>
  )
}

/** At the other end of the last row. */
export function MeasureButton({ isMeasuring, isDisabled, onClick }: { isMeasuring: boolean; isDisabled: boolean; onClick: () => void }) {
  const { t } = useTranslation()
  const Icon = isMeasuring ? Square : Gauge
  return (
    <button type="button" disabled={isDisabled} onClick={onClick} className={cn(ADD_LOOK, "ml-auto disabled:pointer-events-none disabled:opacity-50")}>
      <Icon className="size-5 shrink-0" />
      {t(isMeasuring ? "models.stopMeasuring" : "models.measure")}
    </button>
  )
}

export function AddButton({ label, isOpen, onClick }: { label: string; isOpen: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-expanded={isOpen}
      onClick={onClick}
      className={cn(ADD_LOOK, isOpen && "bg-accent text-foreground")}
    >
      <Plus className="size-5 shrink-0" />
      {label}
    </button>
  )
}
