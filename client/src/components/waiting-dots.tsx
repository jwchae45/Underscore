import { useTranslation } from "react-i18next"

const DOTS = [0, 1, 2]

/** Stands where the title of a paper will be while it is looked up. As high as a line of text. */
export function WaitingDots() {
  const { t } = useTranslation()
  return (
    <span role="status" aria-label={t("ingest.step.find")} className="inline-flex h-[1lh] items-center gap-1 align-top">
      {DOTS.map((dot) => (
        <span key={dot} className="waiting-dot size-1.5 rounded-full bg-current" style={{ animationDelay: `${dot * 0.15}s` }} />
      ))}
    </span>
  )
}
