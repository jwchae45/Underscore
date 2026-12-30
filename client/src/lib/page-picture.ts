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

/** The pixels of a QOI (qoiformat.org), which are never transparent. The browser takes four times as long for a PNG. */
function unpack(qoi: ArrayBuffer): ImageData {
  const head = new DataView(qoi)
  const [width, height] = [head.getUint32(4), head.getUint32(8)]
  const bytes = new Uint8Array(qoi)
  const pixels = new Uint32Array(width * height)
  const seen = new Uint32Array(64)
  let [r, g, b] = [0, 0, 0]
  let pixel = 0xff000000
  let from = 14
  for (let to = 0; to < pixels.length; ) {
    const byte = bytes[from++]
    if (byte >= 0xc0 && byte < 0xfe) {
      const end = to + (byte & 0x3f) + 1
      while (to < end) pixels[to++] = pixel
      continue
    }
    if (byte < 0x40) {
      pixel = seen[byte]
      r = pixel & 0xff
      g = (pixel >> 8) & 0xff
      b = (pixel >> 16) & 0xff
    } else {
      if (byte < 0x80) {
        r = (r + ((byte >> 4) & 3) - 2) & 0xff
        g = (g + ((byte >> 2) & 3) - 2) & 0xff
        b = (b + (byte & 3) - 2) & 0xff
      } else if (byte < 0xc0) {
        const green = (byte & 0x3f) - 32
        const others = bytes[from++]
        r = (r + green - 8 + (others >> 4)) & 0xff
        g = (g + green) & 0xff
        b = (b + green - 8 + (others & 0xf)) & 0xff
      } else {
        r = bytes[from++]
        g = bytes[from++]
        b = bytes[from++]
      }
      pixel = 0xff000000 | (b << 16) | (g << 8) | r
      seen[(r * 3 + g * 5 + b * 7 + 0xff * 11) & 63] = pixel
    }
    pixels[to++] = pixel
  }
  return new ImageData(new Uint8ClampedArray(pixels.buffer), width, height)
}

/**
 * Hands the pixels of a picture to `show`, which may not keep them, unless it is no longer wanted when they are there.
 * They come in memory that the app and the page share where that is possible, and packed elsewhere: an answer is copied
 * on its way, which takes longer than drawing.
 */
async function receive(
  share: (id: number) => Promise<void>,
  packed: () => Promise<ArrayBuffer>,
  show: Show,
  isWanted = () => true,
) {
  if (host) {
    const id = ++latestId
    const shown = new Promise<void>((resolve) =>
      waiting.set(id, (image) => {
        if (isWanted()) show(image)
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
  const picture = await packed()
  if (isWanted()) show(unpack(picture))
}

let kept: { of: string; image: ImageData } | null = null
const nameOf = (...of: [paper_key: string, page: number, scale: number]) => of.join(" ")

/** Brings a page that does not have to be drawn for the next `showPagePicture`, which then shows it before the next frame. */
export async function fetchKeptPicture(paper_key: string, page: number, scale: number) {
  const picture = await api.pdfKeptPage(paper_key, page, scale)
  kept = picture.byteLength > 0 ? { of: nameOf(paper_key, page, scale), image: unpack(picture) } : null
}

export async function showPagePicture(paper_key: string, page: number, scale: number, show: Show, isWanted: () => boolean) {
  const fetched = kept
  kept = null
  if (fetched?.of === nameOf(paper_key, page, scale)) return isWanted() ? show(fetched.image) : undefined
  await receive(
    (id) => api.pdfRenderPageShared(paper_key, page, scale, id),
    () => api.pdfRenderPage(paper_key, page, scale),
    show,
    isWanted,
  )
}

export const showRegionPicture = (paper_key: string, page: number, region: Bounds, scale: number, show: Show) =>
  receive(
    (id) => api.pdfRenderRegionShared(paper_key, page, region, scale, id),
    () => api.pdfRegionPicture(paper_key, page, region, scale),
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
