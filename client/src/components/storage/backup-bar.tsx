import { useTranslation } from "react-i18next"
import type { BackupProgress } from "@/lib/types"

/** The paper that goes to Notion now, and how far all of them are. */
export function BackupBar({ progress: { title, papers_done, papers, bytes_done, bytes, seconds_left } }: { progress: BackupProgress }) {
  const { t } = useTranslation()
  const percent = bytes === 0 ? 0 : Math.floor((100 * bytes_done) / bytes)
  const left =
    seconds_left === null
      ? null
      : seconds_left < 60
        ? t("storage.secondsLeft", { count: seconds_left })
        : t("storage.minutesLeft", { count: Math.ceil(seconds_left / 60) })
  return (
    <div className="space-y-1.5">
      <p className="truncate" title={title}>
        {title}
      </p>
      <div role="progressbar" aria-valuenow={percent} aria-valuemin={0} aria-valuemax={100} className="h-1.5 overflow-hidden rounded-full bg-muted">
        <div className="h-full bg-primary" style={{ width: `${percent}%` }} />
      </div>
      <p className="flex justify-between text-label tabular-nums text-muted-foreground">
        <span>{t("storage.count", { done: papers_done, all: papers })}</span>
        <span>
          {percent} %{left && `, ${left}`}
        </span>
      </p>
    </div>
  )
}
