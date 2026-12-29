import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { Copy, Loader2, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { IconButton } from "@/components/ui/icon-button"
import { useAppStore } from "@/stores/app-store"
import { useTranslationStore } from "@/stores/translation-store"
import { inColumn, type Metrics } from "./viewer-geometry"

const GAP_PX = 6
const WIDTH_PX = 480

/** The selected text in Korean, below it, while it is written. */
export function TranslationCard({ paperKey, metrics, scale }: { paperKey: string; metrics: Metrics; scale: number }) {
  const { t } = useTranslation()
  const place = useTranslationStore((s) => (s.paperKey === paperKey ? s.place : null))
  const korean = useTranslationStore((s) => s.korean)
  const error = useTranslationStore((s) => s.error)
  const close = useTranslationStore((s) => s.close)
  const service = useAppStore((s) => s.translationChoice?.service ?? null)
  if (!place) return null
  const at = inColumn(metrics.pages[place.page - 1], place.area)
  const left = Math.max(0, Math.min(at.x * scale, metrics.columnWidth * scale - WIDTH_PX))
  return (
    <div
      data-overlay
      role="group"
      aria-label={t("translation.title")}
      className="absolute z-10 cursor-auto select-text rounded-xl border bg-popover p-3 text-body text-popover-foreground shadow-lg"
      style={{ left, top: (at.y + place.area.h) * scale + GAP_PX, width: WIDTH_PX, maxWidth: "100%" }}
    >
      <div className="flex items-start gap-1">
        <div className="thin-scroll max-h-80 min-w-0 flex-1 overflow-y-auto pt-1.5 leading-relaxed">
          {error !== null ? <Failure error={error} keySection="translation" /> : korean || <Loader2 className="size-icon animate-spin text-muted-foreground" />}
        </div>
        <IconButton size="row" label={t("translation.copy")} disabled={!korean} onClick={() => void navigator.clipboard.writeText(korean)}>
          <Copy />
        </IconButton>
        <IconButton size="row" label={t("common.close")} onClick={close}>
          <X />
        </IconButton>
      </div>
      {/* Naver asks for its name and a link wherever a translation of Papago is shown. */}
      {service === "papago" && (
        <button type="button" onClick={() => void openUrl("https://papago.naver.com")} className="mt-2 text-label text-muted-foreground underline-offset-2 hover:underline">
          Papago
        </button>
      )}
    </div>
  )
}
