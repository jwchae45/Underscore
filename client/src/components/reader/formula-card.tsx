import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Check, Copy, Loader2, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { Formula } from "@/components/formula"
import { IconButton } from "@/components/ui/icon-button"
import type { PageArea } from "@/lib/types"
import { useReaderStore } from "@/stores/reader-store"
import { NotePicture } from "./note-picture"
import { inColumn, type Metrics } from "./viewer-geometry"

const GAP_PX = 6
const WIDTH_PX = 416
/** Its border and its padding on both sides. */
const EDGES_PX = 26

interface Props {
  asked: PageArea
  metrics: Metrics
  scale: number
  onClose: () => void
}

/** The LaTeX of a formula, copied as soon as it is read, drawn below the print so that both can be compared. */
export function FormulaCard({ asked: { page, area }, metrics, scale, onClose }: Props) {
  const { t } = useTranslation()
  const readFormula = useReaderStore((s) => s.readFormula)
  const [latex, setLatex] = useState<string | null>(null)
  const [isCopied, setCopied] = useState(false)
  const [error, setError] = useState<unknown>(null)

  async function copy(text: string) {
    await navigator.clipboard.writeText(text)
    setCopied(true)
  }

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
  }, [page, area, readFormula])

  const at = inColumn(metrics.pages[page - 1], area)
  const left = Math.max(0, Math.min(at.x * scale, metrics.columnWidth * scale - WIDTH_PX))
  return (
    <div
      data-overlay
      role="group"
      aria-label={t("formula.title")}
      className="absolute z-10 cursor-auto select-text space-y-2 rounded-xl border bg-popover p-3 text-body text-popover-foreground shadow-lg"
      style={{ left, top: (at.y + area.h) * scale + GAP_PX, width: WIDTH_PX, maxWidth: "100%" }}
    >
      <div className="flex items-center gap-1">
        <span className="min-w-0 flex-1 font-medium">{isCopied ? t("formula.copied") : t("formula.title")}</span>
        <IconButton size="row" label={t("formula.copy")} disabled={!latex} onClick={() => latex && void copy(latex)}>
          {isCopied ? <Check /> : <Copy />}
        </IconButton>
        <IconButton size="row" label={t("common.close")} onClick={onClose}>
          <X />
        </IconButton>
      </div>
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
          <div className="thin-scroll overflow-x-auto border-t py-2 text-center">
            <Formula latex={latex} isDisplay />
          </div>
          <code className="thin-scroll block max-h-28 overflow-y-auto rounded-md bg-muted px-3 py-2 font-code text-label break-all">{latex}</code>
        </>
      )}
    </div>
  )
}
