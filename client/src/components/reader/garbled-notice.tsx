import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { ScanText, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import { useReader, useReaderStore } from "@/stores/reader-store"

/** Offers OCR for a paper whose letters can be seen but not copied, until it is closed for that paper. */
export function GarbledNotice() {
  const { t } = useTranslation()
  const reader = useReader()
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const isRead = useReaderStore((s) => s.scanned.length > 0)
  const [garbled, setGarbled] = useState<string | null>(null)

  useEffect(() => {
    if (!paperKey || isRead || loadPrefs().garbledKept.includes(paperKey)) return
    void api.pdfIsGarbled(paperKey, reader.getState().currentPage).then(
      (isGarbled) => setGarbled(isGarbled ? paperKey : null),
      () => {},
    )
  }, [paperKey, isRead, reader])

  if (!paperKey || garbled !== paperKey || isRead) return null

  function keep() {
    savePrefs({ garbledKept: [...loadPrefs().garbledKept, paperKey!] })
    setGarbled(null)
  }

  return (
    <div
      role="status"
      // Over the page, as nothing that is read may move when it comes and goes.
      className="absolute left-1/2 top-3 z-10 flex w-max max-w-[calc(100%-1rem)] -translate-x-1/2 flex-wrap items-center gap-x-3 gap-y-1 rounded-xl border bg-popover py-1.5 pl-4 pr-1.5 text-body text-popover-foreground shadow-lg"
    >
      {t("reader.garbled")}
      <div className="ml-auto flex items-center gap-1">
        <Button variant="outline" size="sm" onClick={() => void reader.getState().readInstead()}>
          <ScanText />
          {t("menu.readInstead")}
        </Button>
        <IconButton size="row" label={t("common.close")} onClick={keep}>
          <X />
        </IconButton>
      </div>
    </div>
  )
}
