import { useRef, type RefObject } from "react"
import { Popover } from "@base-ui/react/popover"
import { useTranslation } from "react-i18next"
import { Pencil, Trash2 } from "lucide-react"
import { MemoIcon } from "@/lib/icons"
import * as api from "@/lib/api"
import { isImeComposing } from "@/lib/keyboard"
import { COLOR_IDS, type Bounds, type ColorId, type Highlight, type Palette } from "@/lib/types"
import { IconButton } from "@/components/ui/icon-button"
import { Swatch } from "@/components/ui/swatch"
import { cn } from "@/lib/utils"
import { useReaderStore } from "@/stores/reader-store"

interface Props {
  highlight: Highlight
  palette: Palette
  /** Where the highlight is drawn, in pixels of the column. */
  area: Bounds
  scroller: RefObject<HTMLElement | null>
}

export function HighlightToolbar({ highlight, palette, area, scroller }: Props) {
  const { t } = useTranslation()
  const frame = useRef<HTMLDivElement>(null)
  const reloadMarks = useReaderStore((s) => s.reloadMarks)
  const deleteHighlight = useReaderStore((s) => s.deleteHighlight)
  const isWriting = useReaderStore((s) => s.isWritingMemo)
  const setIsWriting = useReaderStore((s) => s.setWritingMemo)

  async function recolor(color: ColorId) {
    await api.setHighlightColor(highlight.id, color)
    await reloadMarks()
  }

  /** The words of the user: a memo on text, a name for what is drawn. */
  const isDrawn = highlight.kind !== "text"

  async function write(text: string | null) {
    setIsWriting(false)
    if (text === null || (isDrawn && !text)) return
    await (isDrawn ? api.renameHighlight(highlight.id, text) : api.setHighlightNote(highlight.id, text || null))
    await reloadMarks()
  }

  return (
    <>
      <div ref={frame} className="pointer-events-none absolute" style={{ left: area.x, top: area.y, width: area.w, height: area.h }} />
      {/* Escape is for the page, which gives up the choice. */}
      <Popover.Root
        open
        onOpenChange={(_, details) => {
          details.cancel()
          details.allowPropagation()
        }}
      >
        <Popover.Portal>
          <Popover.Positioner
            anchor={frame}
            side="bottom"
            align="start"
            sideOffset={6}
            collisionBoundary={scroller.current ?? undefined}
            collisionPadding={8}
            // Above or below one that fills the view there is no room, so it stands on it.
            collisionAvoidance={{ side: area.h > (scroller.current?.clientHeight ?? 0) / 2 ? "shift" : "flip" }}
            className="z-30"
          >
            <Popover.Popup
              // As a dialog it would turn off the keys of the reader.
              role="toolbar"
              data-overlay
              initialFocus={false}
              finalFocus={false}
              className="flex items-center rounded-lg border bg-popover p-1 text-popover-foreground shadow-md"
            >
              {COLOR_IDS.map((id, i) => (
                <Swatch
                  key={id}
                  color={palette[id]}
                  label={t("tools.color", { n: i + 1 })}
                  isChosen={highlight.color_id === id}
                  onClick={() => void recolor(id)}
                />
              ))}
              <span className="mx-0.5 h-4 w-px bg-border" />
              {isWriting ? (
                <WordsInput
                  text={(isDrawn ? highlight.name : highlight.note_text) ?? ""}
                  label={t(isDrawn ? "common.rename" : "highlights.note")}
                  onDone={(text) => void write(text)}
                />
              ) : (
                <IconButton
                  size="row"
                  label={t(isDrawn ? "common.rename" : "highlights.note")}
                  onClick={() => setIsWriting(true)}
                  className={cn(highlight.note_text && "text-foreground")}
                >
                  {isDrawn ? <Pencil /> : <MemoIcon />}
                </IconButton>
              )}
              <IconButton size="row" isDestructive label={t("common.delete")} onClick={() => void deleteHighlight(highlight.id)}>
                <Trash2 />
              </IconButton>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    </>
  )
}

/** Calls `onDone` once, with the text or with null when it stays as it was. */
function WordsInput({ text, label, onDone }: { text: string; label: string; onDone: (text: string | null) => void }) {
  const isDone = useRef(false)

  function finish(next: string | null) {
    if (isDone.current) return
    isDone.current = true
    onDone(next === text ? null : next)
  }

  return (
    <input
      autoFocus
      defaultValue={text}
      aria-label={label}
      onFocus={(e) => e.currentTarget.select()}
      onBlur={(e) => finish(e.currentTarget.value.trim())}
      onKeyDown={(e) => {
        if (isImeComposing(e)) return
        if (e.key === "Enter") finish(e.currentTarget.value.trim())
        if (e.key === "Escape") finish(null)
      }}
      className="h-row-target w-72 rounded-md border bg-background px-2 text-body text-foreground outline-none focus:ring-2 focus:ring-ring"
    />
  )
}
