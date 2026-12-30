import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Eye, EyeOff, Pencil, Trash2 } from "lucide-react"
import { CropIcon } from "@/lib/icons"
import { isTextInput } from "@/lib/keyboard"
import { captureMenu } from "@/lib/mark-menus"
import { openMenu } from "@/stores/context-menu-store"
import { NameInput } from "@/components/name-input"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { useReader, useReaderStore } from "@/stores/reader-store"
import { cn } from "@/lib/utils"
import type { Capture } from "@/lib/types"
import { Fold } from "./fold"
import { RegionPreview } from "./region-preview"
import { useUnfolding } from "./use-unfolding"
import { AddButton, EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

export function CapturesWidget() {
  const { t } = useTranslation()
  const reader = useReader()
  const paper = useReaderStore((s) => s.paper)
  const projectId = useReaderStore((s) => s.projectId)
  const captures = useReaderStore((s) => s.captures)
  const reload = useReaderStore((s) => s.reloadMarks)
  const jumpTo = useReaderStore((s) => s.jumpTo)
  const setCut = useReaderStore((s) => s.setCut)
  const tool = useReaderStore((s) => s.tool)
  const setTool = useReaderStore((s) => s.setTool)
  const point = useReaderStore((s) => s.point)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "paper" ? s.pointed.id : null))
  const [renamingId, setRenamingId] = useState<string | null>(null)
  const { listProps, stateOf } = useUnfolding(captures.map(({ id }) => id), (id) => point("list", id))
  if (!paper || !projectId) return null

  const allVisible = captures.length > 0 && captures.every((c) => c.visible)

  function adjust(c: Capture) {
    jumpTo({ page: c.page, ...c.region, align: "center" })
    setCut({ id: c.id, page: c.page, region: c.region })
  }

  async function rename(id: string, name: string | null) {
    setRenamingId(null)
    if (name === null) return
    await api.renameCapture(id, name)
    await reload()
  }

  return (
    <WidgetFrame
      widget="captures"
      add={<AddButton label={t("captures.add")} isPressed={tool === "capture"} onClick={() => setTool("capture")} />}
      actions={
        captures.length > 0 && (
          <IconButton
            label={allVisible ? t("captures.hideAll") : t("captures.showAll")}
            onClick={() => api.setAllCapturesVisible(projectId, paper.paper_key, !allVisible).then(reload)}
          >
            {allVisible ? <Eye /> : <EyeOff />}
          </IconButton>
        )
      }
    >
      {captures.length === 0 && <EmptyWidget>{t("captures.none")}</EmptyWidget>}
      {captures.length > 0 && (
        <div {...listProps} className="min-h-full">
          {captures.map((c) => (
            <div
              key={c.id}
              onContextMenu={(e) => !isTextInput(e.target) && openMenu(e, captureMenu(reader, c, t, () => setRenamingId(c.id)))}
              className={cn(ROW, pointedId === c.id && "bg-accent")}
            >
              <div className="flex items-center gap-1 py-2">
              {renamingId === c.id ? (
                <NameInput name={c.name} onDone={(name) => void rename(c.id, name)} className="h-row-target flex-1 text-body" />
              ) : (
                <button
                  type="button"
                  className={cn(
                    "min-w-0 flex-1 truncate rounded-md py-1 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    !c.visible && "text-muted-foreground",
                  )}
                  onClick={() => jumpTo({ page: c.page, ...c.region })}
                  onDoubleClick={() => setRenamingId(c.id)}
                >
                  {c.name}
                </button>
              )}
              <IconButton size="row" label={t("common.rename")} onClick={() => setRenamingId(c.id)}>
                <Pencil />
              </IconButton>
              <IconButton size="row" label={t("captures.editRegion")} onClick={() => adjust(c)}>
                <CropIcon />
              </IconButton>
              <IconButton
                size="row"
                label={c.visible ? t("captures.hide") : t("captures.show")}
                onClick={() => api.setCaptureVisible(c.id, !c.visible).then(reload)}
              >
                {c.visible ? <Eye /> : <EyeOff />}
              </IconButton>
              <IconButton size="row" isDestructive className={TO_EDGE} label={t("common.delete")} onClick={() => api.deleteCapture(c.id).then(reload)}>
                <Trash2 />
              </IconButton>
              </div>
              <Fold state={stateOf(c.id)}>
                <div className="px-px pb-3 pt-px">
                  <RegionPreview paperKey={c.paper_key} page={c.page} region={c.region} />
                </div>
              </Fold>
            </div>
          ))}
        </div>
      )}
    </WidgetFrame>
  )
}
