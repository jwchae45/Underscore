import { useEffect, useState, type RefObject } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { Formula } from "@/components/formula"
import { CopyButton, useCopy } from "@/components/ui/copy-button"
import { IconButton } from "@/components/ui/icon-button"
import type { PageArea } from "@/lib/types"
import { useReaderStore } from "@/stores/reader-store"
import { BesideArea } from "./beside-area"
import { NotePicture } from "./note-picture"
import { inColumn, type Metrics } from "./viewer-geometry"

const WIDTH_PX = 416
/** Its border and its padding on both sides. */
const EDGES_PX = 26

interface Props {
  asked: PageArea
  metrics: Metrics
  scale: number
  scroller: RefObject<HTMLElement | null>
  onClose: () => void
}

/** The LaTeX of a formula, copied as soon as it is read, drawn beside the print so that both can be compared. */
export function FormulaCard({ asked: { page, area }, metrics, scale, scroller, onClose }: Props) {
  const { t } = useTranslation()
  const readFormula = useReaderStore((s) => s.readFormula)
  const [latex, setLatex] = useState<string | null>(null)
  const copier = useCopy()
  const { isCopied, copy } = copier
  const [error, setError] = useState<unknown>(null)

  useEffect(() => {
    let isCurrent = true
    async function read() {
      const found = await readFormula(page, area)
      if (!isCurrent) return
      setLatex(found)
      if (found) await copy(found)
    }
    read().catch((err) => isCurrent && setError(err))
    return () => {
      isCurrent = false
    }
  }, [page, area, readFormula, copy])

  const at = inColumn(metrics.pages[page - 1], area)
  return (
    <BesideArea
      area={{ x: at.x * scale, y: at.y * scale, w: area.w * scale, h: area.h * scale }}
      scroller={scroller}
      role="group"
      label={t("formula.title")}
      width={WIDTH_PX}
      className="thin-scroll overflow-y-auto select-text rounded-xl p-3 text-body shadow-lg space-y-2"
    >
      <div className="flex items-center gap-1">
        <span className="min-w-0 flex-1 font-medium">{isCopied ? t("formula.copied") : t("formula.title")}</span>
        <CopyButton label={t("formula.copy")} text={latex} copier={copier} />
        <IconButton size="row" label={t("common.close")} onClick={onClose}>
          <X />
        </IconButton>
      </div>
      <p className="text-label text-muted-foreground">{t("formula.printed")}</p>
      <div className="mx-auto" style={{ width: Math.min(area.w * scale, WIDTH_PX - EDGES_PX) }}>
        <NotePicture page={page} region={area} label={t("formula.printed")} />
      </div>
      {error !== null ? (
        <Failure error={error} />
      ) : latex === null ? (
        <p className="flex items-center gap-2 text-muted-foreground">
          <Loader2 className="size-icon animate-spin" />
          {t("formula.reading")}
        </p>
      ) : latex === "" ? (
        <p className="text-muted-foreground">{t("formula.none")}</p>
      ) : (
        <>
          <p className="border-t pt-2 text-label text-muted-foreground">{t("formula.drawn")}</p>
          <div className="thin-scroll overflow-x-auto py-2 text-center">
            <Formula latex={latex} isDisplay undrawn={<p className="text-muted-foreground">{t("formula.undrawn")}</p>} />
          </div>
          <code className="thin-scroll block max-h-28 overflow-y-auto rounded-md bg-muted px-3 py-2 font-code text-label break-all">{latex}</code>
        </>
      )}
    </BesideArea>
  )
}
