import { useEffect, useLayoutEffect, useRef, useState } from "react"
import { clear, putOn, showPagePicture } from "@/lib/page-picture"
import type { PageQueue } from "./page-queue"

const IMAGE_RANK = 0

interface Props {
  paperKey: string
  page: number
  /** Device pixels per point to draw the page with. Null while the scale changes. */
  renderScale: number | null
  queue: PageQueue
}

/**
 * What is printed on a page, and what was drawn before at another scale until it is drawn anew. The pixels are written
 * to the canvas, because the browser keeps every image it draws, an `<img>` or an `ImageBitmap`, in a store of its own
 * for a while after it is gone. A page takes 32 MB at the largest zoom.
 */
export function PagePicture({ paperKey, page, renderScale, queue }: Props) {
  const ref = useRef<HTMLCanvasElement>(null)
  const [isDrawn, setIsDrawn] = useState(false)

  useLayoutEffect(() => {
    if (renderScale === null) return
    let isCurrent = true
    const draw = () =>
      showPagePicture(paperKey, page, renderScale, (image) => {
        const canvas = ref.current
        if (!isCurrent || !canvas) return
        putOn(canvas, image)
        setIsDrawn(true)
      })
    const takeBack = queue.add(page, IMAGE_RANK, draw, () => {})
    return () => {
      isCurrent = false
      takeBack()
    }
  }, [paperKey, page, renderScale, queue])

  useEffect(() => {
    const canvas = ref.current!
    return () => clear(canvas)
  }, [])

  return (
    <>
      {!isDrawn && <div className="pointer-events-none absolute inset-0 animate-pulse bg-black/10" />}
      <canvas ref={ref} width={0} height={0} className="pointer-events-none absolute inset-0 size-full" />
    </>
  )
}
