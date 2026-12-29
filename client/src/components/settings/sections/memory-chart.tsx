import { useState } from "react"
import { useTranslation } from "react-i18next"
import { HISTORY_MS, useMemoryHistory } from "@/lib/memory-history"
import { inUnits } from "@/lib/use-resources"
import { cn } from "@/lib/utils"

const MINUTE_MS = 60_000
const SLOTS = 60

/** The memory of the app in the last minutes, a bar for each time it was looked at. */
export function MemoryChart({ now, peak }: { now: number; peak: number }) {
  const { t } = useTranslation()
  const samples = useMemoryHistory((s) => s.samples)
  const [pointed, setPointed] = useState<number | null>(null)
  const highest = Math.max(now, ...samples.map(({ bytes }) => bytes))
  const shown = pointed === null ? null : samples[pointed]
  const minutes = HISTORY_MS / MINUTE_MS
  return (
    <figure className="rounded-md border px-4 py-3" aria-label={t("resources.chart", { now: inUnits(now), peak: inUnits(peak) })}>
      <figcaption className="flex items-baseline gap-5 text-body tabular-nums">
        <span className="flex-1 font-medium">{t("resources.memory")}</span>
        {shown ? (
          <span>
            <span className="text-muted-foreground">{t("resources.ago", { count: Math.round((Date.now() - shown.at) / 1000) })}</span> {inUnits(shown.bytes)}
          </span>
        ) : (
          <>
            <span>
              <span className="text-muted-foreground">{t("resources.now")}</span> {inUnits(now)}
            </span>
            <span>
              <span className="text-muted-foreground">{t("resources.peak")}</span> {inUnits(peak)}
            </span>
          </>
        )}
      </figcaption>
      <div className="mt-3 flex gap-2">
        <div className="flex h-24 min-w-0 flex-1 border-b" onPointerLeave={() => setPointed(null)}>
          {Array.from({ length: SLOTS }, (_, slot) => {
            const at = samples.length - SLOTS + slot
            const sample = samples[at]
            return (
              // The whole height answers to the pointer, also above a low bar.
              <div key={slot} className="flex min-w-0 flex-1 items-end px-px" onPointerEnter={() => setPointed(sample ? at : null)}>
                {sample && (
                  <div className={cn("w-full rounded-t-xs", pointed === at ? "bg-foreground" : "bg-foreground/45")} style={{ height: `${(100 * sample.bytes) / highest}%` }} />
                )}
              </div>
            )
          })}
        </div>
        <div aria-hidden className="flex w-14 flex-col justify-between text-label leading-none tabular-nums text-muted-foreground">
          <span>{inUnits(highest)}</span>
          <span>0</span>
        </div>
      </div>
      <div aria-hidden className="mr-16 mt-1.5 flex justify-between text-label text-muted-foreground">
        <span>{t("resources.minutesAgo", { count: minutes })}</span>
        <span>{t("resources.now")}</span>
      </div>
    </figure>
  )
}
