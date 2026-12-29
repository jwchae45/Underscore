import * as api from "./api"
import type { Bounds } from "./types"

interface SharedBufferEvent extends Event {
  additionalData: { id: number; width: number; height: number }
  getBuffer: () => ArrayBuffer
}

interface WebViewHost {
  addEventListener: (type: "sharedbufferreceived", listener: (event: SharedBufferEvent) => void) => void
  releaseBuffer: (buffer: ArrayBuffer) => void
}

/** Only WebView2 has it. */
const host = (window as { chrome?: { webview?: WebViewHost } }).chrome?.webview

type Show = (image: ImageData) => void

let latestId = 0
const waiting = new Map<number, Show>()
host?.addEventListener("sharedbufferreceived", (event) => {
  const { id, width, height } = event.additionalData
  const buffer = event.getBuffer()
  try {
    waiting.get(id)?.(new ImageData(new Uint8ClampedArray(buffer), width, height))
  } finally {
    waiting.delete(id)
    host.releaseBuffer(buffer)
  }
})

/** The pixels of a PNG. */
async function decode(data: ArrayBuffer): Promise<ImageData> {
  if (!("ImageDecoder" in window)) {
    // WebKit has no decoder to call.
    const bitmap = await createImageBitmap(new Blob([data], { type: "image/png" }))
    const { width, height } = bitmap
    const canvas = new OffscreenCanvas(width, height)
    try {
      const context = canvas.getContext("2d", { willReadFrequently: true })!
      context.drawImage(bitmap, 0, 0)
      return context.getImageData(0, 0, width, height)
    } finally {
      // Both hold a whole page until they are collected, and a fast scroll makes many.
      bitmap.close()
      canvas.width = 0
      canvas.height = 0
    }
  }
  const decoder = new ImageDecoder({ data, type: "image/png" })
  try {
    const { image } = await decoder.decode()
    const { displayWidth: width, displayHeight: height } = image
    const pixels = new Uint8ClampedArray(width * height * 4)
    await image.copyTo(pixels, { format: "RGBA" })
    image.close()
    return new ImageData(pixels, width, height)
  } finally {
    decoder.close()
  }
}

/**
 * Hands the pixels of a picture to `show`, which may not keep them. They come in memory that the app and the page share
 * where that is possible, and as a PNG elsewhere: an answer is copied on its way, which takes longer than drawing.
 */
async function receive(share: (id: number) => Promise<void>, png: () => Promise<ArrayBuffer>, show: Show) {
  if (host) {
    const id = ++latestId
    const shown = new Promise<void>((resolve) =>
      waiting.set(id, (image) => {
        show(image)
        resolve()
      }),
    )
    try {
      await share(id)
      return await shown
    } catch {
      // An old WebView2 cannot share. What else fails, fails again below and says so.
      waiting.delete(id)
    }
  }
  show(await decode(await png()))
}

export const showPagePicture = (paper_key: string, page: number, scale: number, show: Show) =>
  receive(
    (id) => api.pdfRenderPageShared(paper_key, page, scale, id),
    () => api.pdfRenderPage(paper_key, page, scale),
    show,
  )

export const showRegionPicture = (paper_key: string, page: number, region: Bounds, scale: number, show: Show) =>
  receive(
    (id) => api.pdfRenderRegionShared(paper_key, page, region, scale, id),
    async () => (await api.pdfRenderRegion(paper_key, page, region, scale)).arrayBuffer(),
    show,
  )

/** Writes pixels to a canvas that takes their size. */
export function putOn(canvas: HTMLCanvasElement, image: ImageData) {
  canvas.width = image.width
  canvas.height = image.height
  canvas.getContext("2d", { alpha: false })!.putImageData(image, 0, 0)
}

/** Lets go of the pixels of a canvas at once, and not when it is collected. */
export function clear(canvas: HTMLCanvasElement) {
  canvas.width = 0
  canvas.height = 0
}
