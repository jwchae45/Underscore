import { memo } from "react"
import type { TextLine } from "@/lib/types"

/** The invisible text that the browser's selection and clipboard work on, in points. */
export const TextLayer = memo(function TextLayer({ lines }: { lines: TextLine[] }) {
  return lines.map(({ bounds, glyphs }, i) => (
    <span
      key={i}
      data-line={i}
      className="absolute whitespace-nowrap text-transparent selection:bg-transparent"
      // Half the size always fits, and justifying puts each word about where it is printed.
      style={{
        left: bounds.x,
        top: bounds.y,
        width: bounds.w,
        height: bounds.h,
        lineHeight: `${bounds.h}px`,
        fontSize: Math.min(bounds.w, bounds.h) / 2,
        textAlignLast: "justify",
      }}
    >
      {glyphs.map((glyph) => glyph.text).join("")}
    </span>
  ))
})
