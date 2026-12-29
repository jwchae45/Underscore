export interface Drawing {
  /** As wide as its place, but not wider than `width`. */
  svg: string
  /** In px, at its own size. */
  width: number
}

/** Whether a code block with this class is a diagram. */
export const isMermaid = (className: string | undefined) => className?.split(/\s+/).includes("language-mermaid") ?? false

/** What a label inherits, so that it breaks its lines everywhere as it did when it was measured. */
export const DRAWING_BOX = "light text-[16px] font-normal not-italic leading-normal break-normal whitespace-normal text-start"

/** While a diagram is typed, every state of it is drawn. */
const KEPT_DRAWINGS = 64

type Loaded = Awaited<ReturnType<typeof load>>
let loaded: Promise<Loaded> | null = null

async function load() {
  const { default: mermaid } = await import("mermaid")
  const { fontFamily: ownFonts = "sans-serif", secure = [] } = mermaid.mermaidAPI.defaultConfig
  // The default is written as the end of a CSS declaration, which is no valid list of fonts.
  const fontFamily = `${ownFonts.replace(/;\s*$/, "")}, "Pretendard Variable"`
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: "strict",
    suppressErrorRendering: true,
    theme: "default",
    darkMode: false,
    fontFamily,
    themeVariables: { fontFamily },
    // A diagram can bring settings of its own, but not these.
    secure: [...secure, "theme", "darkMode"],
  })
  return { mermaid, fontFamily }
}

function loadOnce(): Promise<Loaded> {
  loaded ??= load().catch((error) => {
    loaded = null
    throw error
  })
  return loaded
}

let drawn = 0

async function render(code: string): Promise<Drawing> {
  const { mermaid, fontFamily } = await loadOnce()
  // A font that is missing is missing in the note as well, so the labels still fit.
  await document.fonts.load(`16px ${fontFamily}`, code).catch(() => {})
  const place = document.createElement("div")
  // Some diagrams are as wide as their place. The class has the rules that the labels meet in a note.
  place.className = "note-markdown pointer-events-none fixed top-0 -left-[10000px] w-[800px]"
  const box = document.createElement("div")
  box.className = DRAWING_BOX
  place.append(box)
  document.body.append(place)
  try {
    const { svg } = await mermaid.render(`mermaid-drawing-${++drawn}`, code, box)
    box.innerHTML = svg
    const drawing = box.querySelector("svg")
    if (!drawing) throw new Error(svg)
    const { width } = drawing.viewBox.baseVal
    drawing.setAttribute("width", "100%")
    drawing.removeAttribute("height")
    drawing.style.maxWidth = `${width}px`
    for (const link of drawing.querySelectorAll("a")) {
      link.removeAttribute("href")
      link.removeAttributeNS("http://www.w3.org/1999/xlink", "href")
    }
    return { svg: box.innerHTML, width }
  } finally {
    place.remove()
  }
}

const kept = new Map<string, Drawing>()

function keep(code: string, drawing: Drawing) {
  kept.set(code, drawing)
  const [oldest] = kept.keys()
  if (kept.size > KEPT_DRAWINGS) kept.delete(oldest)
}

export const keptDrawing = (code: string) => kept.get(code)

let turn: Promise<unknown> = Promise.resolve()

/** Draws one diagram at a time. Gives null when it is not wanted any more once its turn has come. */
export function drawDiagram(code: string, isWanted: () => boolean): Promise<Drawing | null> {
  const drawing = turn.then(async () => {
    if (!isWanted()) return null
    const before = kept.get(code)
    if (before) return before
    const next = await render(code)
    keep(code, next)
    return next
  })
  turn = drawing.catch(() => {})
  return drawing
}
