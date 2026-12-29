import dark from "@/assets/setup/dark.webp"
import darkInverted from "@/assets/setup/dark-inverted.webp"
import light from "@/assets/setup/light.webp"
import lightInverted from "@/assets/setup/light-inverted.webp"
import page from "@/assets/setup/page.webp"
import { HIGHLIGHT_ALPHA } from "@/lib/highlight-paint"
import { cn } from "@/lib/utils"
import { COLOR_IDS, type Palette } from "@/lib/types"

const PICTURES = { light, dark, "light-inverted": lightInverted, "dark-inverted": darkInverted }

/** The window with a paper in it. All pictures are there from the start, so that one takes the place of another at once. */
export function LookPreview({ theme, isInverted }: { theme: "light" | "dark"; isInverted: boolean }) {
  const shown = isInverted ? `${theme}-inverted` : theme
  return (
    <div className="grid overflow-hidden rounded-xl border shadow-lg">
      {Object.entries(PICTURES).map(([name, picture]) => (
        <img key={name} src={picture} alt="" decoding="sync" className={cn("col-start-1 row-start-1 w-full", name !== shown && "invisible")} />
      ))}
    </div>
  )
}

/** Words of the picture of the page, as shares of its width and height. */
const WORDS = [
  { left: 41.88, top: 31.03, width: 12.39, height: 9.43 },
  { left: 64.62, top: 42.34, width: 14.21, height: 9.43 },
  { left: 2.93, top: 53.65, width: 20.35, height: 9.43 },
  { left: 64.43, top: 64.96, width: 11.75, height: 9.43 },
  { left: 87.95, top: 76.29, width: 8.98, height: 9.43 },
]

export function PalettePreview({ palette }: { palette: Palette }) {
  return (
    <div className="relative isolate overflow-hidden rounded-xl border bg-white shadow-lg">
      <img src={page} alt="" decoding="sync" className="w-full" />
      {COLOR_IDS.map((id, i) => {
        const { left, top, width, height } = WORDS[i]
        const place = { left: `${left}%`, top: `${top}%`, width: `${width}%`, height: `${height}%` }
        return <div key={id} className="absolute mix-blend-multiply" style={{ ...place, background: palette[id], opacity: HIGHLIGHT_ALPHA }} />
      })}
    </div>
  )
}
