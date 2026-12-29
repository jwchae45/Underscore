import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { Popover } from "@base-ui/react/popover"
import { AlertTriangle, FileText, Loader2, X } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import { cn } from "@/lib/utils"
import { useAppStore, type Opening } from "@/stores/app-store"

/** How long the reason shows by itself. After that it shows when the tab is clicked. */
const REASON_MS = 6000

/** Stands where the tab of a cited paper will be, from the click until its PDF is there, or says why it does not come. */
export function OpeningTab({ opening }: { opening: Opening }) {
  const { t } = useTranslation()
  const dismiss = useAppStore((s) => s.dismiss)
  const openWork = useAppStore((s) => s.openWork)
  const openWorkFrom = useAppStore((s) => s.openWorkFrom)
  const ref = useRef<HTMLDivElement>(null)
  const { workId, title, error } = opening
  const isFailed = error !== null
  const [isReasonOpen, setIsReasonOpen] = useState(false)
  /** Whether the reason goes by itself: nobody asked for it or points at it. */
  const [isPassing, setIsPassing] = useState(false)

  useEffect(() => {
    setIsReasonOpen(isFailed)
    setIsPassing(isFailed)
  }, [error, isFailed])
  useEffect(() => {
    if (!isPassing) return
    const timer = setTimeout(() => setIsReasonOpen(false), REASON_MS)
    return () => clearTimeout(timer)
  }, [isPassing])

  return (
    <div
      ref={ref}
      role="status"
      title={title}
      onClick={() => {
        if (!isFailed) return
        setIsPassing(false)
        setIsReasonOpen(true)
      }}
      className={cn(
        "relative flex min-w-40 max-w-56 items-center gap-2 overflow-hidden border-r border-t-2 border-t-transparent pb-0.5 pl-3 text-body text-muted-foreground",
        isFailed ? "cursor-pointer pr-1.5 hover:bg-accent" : "pr-4",
      )}
    >
      {isFailed ? (
        <AlertTriangle className="size-icon shrink-0 text-destructive" />
      ) : (
        <Loader2 className="size-icon shrink-0 animate-spin" />
      )}
      <span className="min-w-0 flex-1 truncate">{title}</span>
      {isFailed ? (
        <IconButton size="row" label={t("common.close")} onClick={(e) => {
            e.stopPropagation()
            dismiss(opening)
          }}>
          <X />
        </IconButton>
      ) : (
        <span className="absolute inset-x-0 bottom-0 h-0.5 animate-pulse bg-primary" />
      )}
      <Popover.Root open={isFailed && isReasonOpen} onOpenChange={setIsReasonOpen}>
        <Popover.Portal>
          <Popover.Positioner anchor={ref} side="bottom" align="start" sideOffset={6} className="z-40">
            <Popover.Popup
              initialFocus={false}
              finalFocus={false}
              onPointerEnter={() => setIsPassing(false)}
              onPointerLeave={() => setIsPassing(true)}
              // What happens in it bubbles to the tab, where a click opens it.
              onClick={(e) => e.stopPropagation()}
              className="w-88 rounded-xl border bg-popover p-4 text-body text-popover-foreground shadow-lg outline-none"
            >
              <p className="line-clamp-3 font-medium">{title}</p>
              <Failure error={error} className="mt-1" />
              {workId && (
                <>
                  <p className="mt-2 text-label text-muted-foreground">{t("fetch.havePdf")}</p>
                  <div className="mt-3 flex gap-2">
                    <Button variant="outline" onClick={() => void openWorkFrom({ workId, title })}>
                      <FileText />
                      {t("fetch.openOwn")}
                    </Button>
                    <Button variant="ghost" onClick={() => void openWork({ workId, title })}>
                      {t("common.retry")}
                    </Button>
                  </div>
                </>
              )}
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </div>
  )
}
