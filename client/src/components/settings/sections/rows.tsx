/** A table of names and their values. */
export function Rows({ rows }: { rows: readonly (readonly [name: string, value: string])[] }) {
  return (
    <dl className="divide-y rounded-md border text-body">
      {rows.map(([name, value]) => (
        <div key={name} className="flex items-center justify-between gap-4 px-4 py-2.5">
          <dt className="shrink-0 text-muted-foreground">{name}</dt>
          <dd className="truncate tabular-nums" title={value}>
            {value}
          </dd>
        </div>
      ))}
    </dl>
  )
}
