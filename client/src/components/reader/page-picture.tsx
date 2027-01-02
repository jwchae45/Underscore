import { useEffect, useLayoutEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { clear, putOn, showPagePicture } from "@/lib/page-picture"
import type { PageQueue } from "./page-queue"

const IMAGE_RANK = 0

interface Props {
  paperKey: string
  page: number
  /** Device pixels per point to draw the page with. */
  renderScale: number
  queue: PageQueue
  /** Another one reads the page again. */
  attempt: number
  onRetry: () => void
}

/**
 * What is printed on a page, and what was drawn before at another scale until it is drawn anew. The pixels are written
 * to the canvas, because the browser keeps every image it draws, an `<img>` or an `ImageBitmap`, in a store of its own
 * for a while after it is gone. A page takes 32 MB at the largest zoom.
 */
export function PagePicture({ paperKey, page, renderScale, queue, attempt, onRetry }: Props) {
  const { t } = useTranslation()
  const ref = useRef<HTMLCanvasElement>(null)
  const [isDrawn, setIsDrawn] = useState(false)
  const [error, setError] = useState<unknown>(null)

  useLayoutEffect(() => {
    let isCurrent = true
    const show = (image: ImageData) => {
      putOn(ref.current!, image)
      setIsDrawn(true)
    }
    const draw = async () => {
      try {
        await showPagePicture(paperKey, page, renderScale, show, () => isCurrent)
        if (isCurrent) setError(null)
      } catch (e) {
        if (isCurrent) setError(e)
      }
    }
    const takeBack = queue.add(page, IMAGE_RANK, draw, () => {})
    return () => {
      isCurrent = false
      takeBack()
    }
  }, [paperKey, page, renderScale, queue, attempt])

  useEffect(() => {
    const canvas = ref.current!
    return () => clear(canvas)
  }, [])

  return (
    <>
      {!isDrawn && error === null && <div className="pointer-events-none absolute inset-0 animate-pulse bg-black/10" />}
      <canvas ref={ref} width={0} height={0} className="pointer-events-none absolute inset-0 size-full" />
      {!isDrawn && error !== null && (
        <div className="absolute inset-0 z-10 cursor-default py-16" onPointerDown={(e) => e.stopPropagation()}>
          <div className="sticky top-1/3 mx-auto flex w-fit max-w-full flex-col items-center gap-3 rounded-lg border bg-background p-4 text-body">
            <Failure error={error} />
            <Button variant="outline" onClick={onRetry}>
              {t("common.retry")}
            </Button>
          </div>
        </div>
      )}
    </>
  )
}
