import type { ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { megabytes } from "@/lib/format"
import type { Presence } from "@/lib/types"
import { cn } from "@/lib/utils"
import { ReadyMark } from "./ready-mark"

/** The name, the size, the choice and the button. */
export const COLUMNS = 4

interface TableProps {
  /** What stands between the name and the size. */
  columns?: string[]
  /** What is chosen with the radio buttons. Left out where there is nothing to choose. */
  choice?: string
  children: ReactNode
}

/** Models for one task, a row for each. The last columns stand in the same places in every table. */
export function ModelTable({ columns = [], choice, children }: TableProps) {
  const { t } = useTranslation()
  return (
    <table className="w-full table-fixed border-separate border-spacing-0 rounded-md border text-body">
      <colgroup>
        <col />
        {columns.map((column) => (
          <col key={column} className="w-20" />
        ))}
        <col className="w-24" />
        <col className="w-20" />
        <col className="w-26" />
      </colgroup>
      <thead className="text-label text-muted-foreground">
        <tr className="[&>th]:border-b [&>th]:px-3 [&>th]:py-2 [&>th]:text-right [&>th]:font-normal">
          <th className="text-left!">{t("scans.model")}</th>
          {columns.map((column) => (
            <th key={column}>{column}</th>
          ))}
          <th>{t("scans.size")}</th>
          <th className="text-center!">{choice}</th>
          <th />
        </tr>
      </thead>
      <tbody className="[&>tr:not(:last-child)>td]:border-b">{children}</tbody>
    </table>
  )
}

interface RowProps {
  name: string
  details?: ReactNode[]
  /** Named where it can be used, for example because its key is stored. */
  ready?: string
  cells?: ReactNode[]
  /** Progress while it is on its way. */
  size?: ReactNode
  choice?: { group: string; label: string; isChosen: boolean; isDisabled?: boolean; onChoose: () => void }
  /** At its end. */
  actions?: ReactNode
  /** What belongs to it, below. */
  children?: ReactNode
}

export function ModelTableRow({ name, details = [], ready, cells = [], size, choice, actions, children }: RowProps) {
  return (
    <>
      <tr className={cn("[&>td]:px-3 [&>td]:py-2.5 [&>td]:text-right [&>td]:tabular-nums [&>td:not(:first-child)]:whitespace-nowrap", children && "[&>td]:border-b-0!")}>
        <td className="text-left!">
          <div className="flex items-center gap-1.5 font-medium">
            <span className="truncate" title={name}>
              {name}
            </span>
            {ready && <ReadyMark label={ready} />}
          </div>
          {details.map((detail, i) => (
            <div key={i} className="break-words text-label text-muted-foreground">
              {detail}
            </div>
          ))}
        </td>
        {cells.map((cell, i) => (
          <td key={i}>{cell}</td>
        ))}
        <td>{size}</td>
        <td>
          {choice && (
            <input
              type="radio"
              name={choice.group}
              aria-label={`${choice.label}: ${name}`}
              checked={choice.isChosen}
              disabled={choice.isDisabled}
              onChange={choice.onChoose}
              className="mx-auto block size-4.5 accent-foreground"
            />
          )}
        </td>
        <td>
          <div className="flex justify-end">{actions}</div>
        </td>
      </tr>
      {children && (
        <tr>
          <td colSpan={COLUMNS + cells.length} className="px-3 pb-4 pt-1">
            <div className="space-y-4">{children}</div>
          </td>
        </tr>
      )}
    </>
  )
}

/** How large a model is, or how much of it has arrived. */
export const sizeOf = ({ state, bytes, bytes_here }: Presence, size = bytes) =>
  state === "fetching" ? `${Math.floor((100 * bytes_here) / bytes)} %` : megabytes(size)
