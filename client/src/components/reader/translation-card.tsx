import type { RefObject } from "react"
import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { Loader2, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { CopyButton } from "@/components/ui/copy-button"
import { IconButton } from "@/components/ui/icon-button"
import { useAppStore } from "@/stores/app-store"
import { useTranslationStore } from "@/stores/translation-store"
import { BesideArea } from "./beside-area"
import { inColumn, type Metrics } from "./viewer-geometry"

const WIDTH_PX = 480

interface Props {
  paperKey: string
  metrics: Metrics
  scale: number
  scroller: RefObject<HTMLElement | null>
}

/** The selected text in Korean, beside it, while it is written. */
export function TranslationCard({ paperKey, metrics, scale, scroller }: Props) {
  const { t } = useTranslation()
  const place = useTranslationStore((s) => (s.paperKey === paperKey ? s.place : null))
  const korean = useTranslationStore((s) => s.korean)
  const error = useTranslationStore((s) => s.error)
  const close = useTranslationStore((s) => s.close)
  const isPapago = useAppStore((s) => s.apis.some(({ id, kind }) => id === s.taskChoices.translation && kind === "papago"))
  if (!place) return null
  const at = inColumn(metrics.pages[place.page - 1], place.area)
  return (
    <BesideArea
      area={{ x: at.x * scale, y: at.y * scale, w: place.area.w * scale, h: place.area.h * scale }}
      scroller={scroller}
      role="group"
      label={t("translation.title")}
      width={WIDTH_PX}
      className="@container flex flex-col select-text rounded-xl p-3 text-body shadow-lg"
    >
      <div className="flex min-h-0 items-start gap-1 @max-3xs:flex-col-reverse @max-3xs:items-stretch">
        <div className="thin-scroll max-h-80 min-w-0 flex-1 self-stretch overflow-y-auto py-1.5 leading-relaxed">
          {error !== null ? <Failure error={error} /> : korean || <Loader2 className="size-icon animate-spin text-muted-foreground" />}
        </div>
        <div className="flex shrink-0 justify-end gap-1">
          <CopyButton label={t("translation.copy")} text={korean} />
          <IconButton size="row" label={t("common.close")} onClick={close}>
            <X />
          </IconButton>
        </div>
      </div>
      {/* Naver asks for its name and a link wherever a translation of Papago is shown. */}
      {isPapago && (
        <button type="button" onClick={() => void openUrl("https://papago.naver.com")} className="mt-2 shrink-0 self-start text-label text-muted-foreground underline-offset-2 hover:underline">
          Papago
        </button>
      )}
    </BesideArea>
  )
}
