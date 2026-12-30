import { useTranslation } from "react-i18next"
import { Pencil, Trash2 } from "lucide-react"
import { Formula } from "@/components/formula"
import { IconButton } from "@/components/ui/icon-button"
import { textBoxMenu } from "@/lib/mark-menus"
import type { TextBox } from "@/lib/types"
import { cn } from "@/lib/utils"
import { openMenu } from "@/stores/context-menu-store"
import { useReader, useReaderStore } from "@/stores/reader-store"
import { FoldedText } from "./fold"
import { useUnfolding } from "./use-unfolding"
import { AddButton, EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

/** What the user wrote onto the pages, in the order of the paper. */
export function TextBoxesWidget() {
  const { t } = useTranslation()
  const reader = useReader()
  const boxes = useReaderStore((s) => s.textBoxes)
  const tool = useReaderStore((s) => s.tool)
  const setTool = useReaderStore((s) => s.setTool)
  const jumpTo = useReaderStore((s) => s.jumpTo)
  const point = useReaderStore((s) => s.point)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "paper" ? s.pointed.id : null))
  const writeText = useReaderStore((s) => s.writeText)
  const deleteText = useReaderStore((s) => s.deleteText)
  const ordered = [...boxes].sort((a, b) => a.page - b.page || a.rect.y - b.rect.y)
  const { listProps, stateOf } = useUnfolding(ordered.map(({ id }) => id), (id) => point("list", id))
  const go = ({ page, rect }: TextBox) => jumpTo({ page, ...rect })
  const edit = (box: TextBox) => {
    go(box)
    writeText(box)
  }
  const add = (
    <div className="space-y-2">
      <AddButton label={t("textboxes.add")} isPressed={tool === "textbox"} onClick={() => setTool("textbox")} />
      <AddButton label={t("textboxes.addFormula")} isPressed={tool === "formulabox"} onClick={() => setTool("formulabox")} />
    </div>
  )
  return (
    <WidgetFrame widget="textboxes" add={add}>
      {boxes.length === 0 && <EmptyWidget>{t("textboxes.none")}</EmptyWidget>}
      <div {...listProps}>
        {ordered.map((box) => (
          <div
            key={box.id}
            onContextMenu={(e) => openMenu(e, textBoxMenu(reader, box, t))}
            className={cn(ROW, "py-2", pointedId === box.id && "bg-accent")}
          >
            <div className="flex items-start gap-1">
              <button
                type="button"
                onClick={() => go(box)}
                onDoubleClick={() => edit(box)}
                className="flex min-w-0 flex-1 gap-3 self-stretch rounded-md py-1.5 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                <span className="w-1 shrink-0 rounded-full bg-foreground" style={box.color ? { background: box.color } : undefined} />
                {box.is_formula ? (
                  <Formula latex={box.text} className="min-w-0 flex-1 overflow-hidden" />
                ) : (
                  <FoldedText state={stateOf(box.id)} lines={2} className="min-w-0 flex-1">
                    {box.text}
                  </FoldedText>
                )}
              </button>
              <IconButton size="row" label={t("common.edit")} onClick={() => edit(box)}>
                <Pencil />
              </IconButton>
              <IconButton size="row" isDestructive className={TO_EDGE} label={t("common.delete")} onClick={() => void deleteText(box.id)}>
                <Trash2 />
              </IconButton>
            </div>
          </div>
        ))}
      </div>
    </WidgetFrame>
  )
}
