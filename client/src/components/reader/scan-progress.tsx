import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2 } from "lucide-react"
import * as api from "@/lib/api"
import { useReaderStore } from "@/stores/reader-store"

/** Nothing tells when the reading rests, for the battery or for the memory. */
const LOOK_EVERY_MS = 2000

/** How far the pages of a scan are read, for as long as they are. Until then their text cannot be selected. */
export function ScanProgress() {
  const { t } = useTranslation()
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const all = useReaderStore((s) => s.scanned.length)
  const read = useReaderStore((s) => s.scanned.filter(({ model }) => model !== null).length)
  const [isReading, setReading] = useState(false)
  const isLeft = read < all

  useEffect(() => {
    if (!isLeft) return setReading(false)
    let isCurrent = true
    const look = () =>
      void api.backgroundState().then(
        (now) => isCurrent && setReading(now.kind === "scan" && now.paper_key === paperKey && !now.is_saving_energy && !now.is_saving_memory),
        () => {},
      )
    look()
    const timer = setInterval(look, LOOK_EVERY_MS)
    return () => {
      isCurrent = false
      clearInterval(timer)
    }
  }, [isLeft, paperKey])

  if (!isReading) return null
  return (
    <span
      role="status"
      // Over the page, as nothing that is read may move when it comes and goes.
      className="pointer-events-none absolute bottom-4 left-4 z-10 flex items-center gap-2 whitespace-nowrap rounded-md border bg-popover px-3 py-1.5 text-label tabular-nums text-muted-foreground shadow-md"
    >
      <Loader2 className="size-icon animate-spin" />
      {t("reader.scanProgress", { read, all })}
    </span>
  )
}
