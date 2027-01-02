/** Text on the page itself, laid out in points like a note. */
export const TEXT_BOX = "origin-top-left whitespace-pre-wrap break-keep break-words font-sans leading-[1.35]"

/** A formula of its own, as wide as it is. */
export const FORMULA_BOX = "origin-top-left w-max p-[2px] font-sans leading-[1.35] [&_.katex-display]:m-0!"

/**
 * Beside black, from the text colors of the PDF viewer of Chromium: `TEXT_AND_SIGNATURE_COLORS` in its `constants.ts`.
 * It has no purple, which is that of Google's palette.
 */
export const TEXT_COLORS = [
  { color: "#e94235", labelKey: "textboxes.red" },
  { color: "#fbbc04", labelKey: "textboxes.yellow" },
  { color: "#34a853", labelKey: "textboxes.green" },
  { color: "#4285f4", labelKey: "textboxes.blue" },
  { color: "#a142f4", labelKey: "textboxes.purple" },
]

/** What a note looks like on the page and in an exported PDF. */
export const NOTE_CARD =
  "light flex origin-top-left flex-col overflow-hidden rounded-[4px] border border-black/25 leading-[1.35] text-foreground"
/** As high as with its button, which a printed one does not have. */
export const NOTE_BAR = "note-bar flex min-h-[24px] shrink-0 items-center gap-[2px] py-[2px] pl-[8px] pr-[4px]"
export const NOTE_TITLE = "min-w-0 flex-1 truncate font-semibold"
export const NOTE_BODY = "mb-(--scrollbar-size) min-h-0 flex-1 px-[8px] py-[6px]"
