import { useTranslation } from "react-i18next"
import { Eye, EyeOff, Pencil, Trash2 } from "lucide-react"
import { isTextInput } from "@/lib/keyboard"
import { noteMenu } from "@/lib/mark-menus"
import { openMenu } from "@/stores/context-menu-store"
import { NoteBodyField, NoteTitleField } from "@/components/reader/note-fields"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import { Swatch } from "@/components/ui/swatch"
import * as api from "@/lib/api"
import { COLOR_IDS } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { useReader, useReaderStore } from "@/stores/reader-store"
import { cn } from "@/lib/utils"
import { FoldedText } from "./fold"
import { useUnfolding } from "./use-unfolding"
import { AddButton, EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

export function NotesWidget() {
  const { t } = useTranslation()
  const reader = useReader()
  const palette = useAppStore((s) => s.settings?.palette)
  const paper = useReaderStore((s) => s.paper)
  const notes = useReaderStore((s) => s.notes)
  const draft = useReaderStore((s) => s.noteDraft)
  const editNote = useReaderStore((s) => s.editNote)
  const deleteNote = useReaderStore((s) => s.deleteNote)
  const updateDraft = useReaderStore((s) => s.updateNoteDraft)
  const saveDraft = useReaderStore((s) => s.saveNoteDraft)
  const cancelDraft = useReaderStore((s) => s.cancelNoteDraft)
  const raise = useReaderStore((s) => s.raiseNote)
  const jumpTo = useReaderStore((s) => s.jumpTo)
  const tool = useReaderStore((s) => s.tool)
  const setTool = useReaderStore((s) => s.setTool)
  const point = useReaderStore((s) => s.point)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "paper" ? s.pointed.id : null))
  const reload = useReaderStore((s) => s.reloadMarks)
  const { listProps, stateOf } = useUnfolding(notes.map(({ id }) => id), (id) => point("list", id))
  if (!palette || !paper) return null

  const allVisible = notes.length > 0 && notes.every((n) => n.visible)

  async function setAll(visible: boolean) {
    await api.setAllNotesVisible(paper!.paper_key, visible)
    await reload()
  }

  return (
    <WidgetFrame
      widget="notes"
      add={<AddButton label={t("notes.add")} isPressed={tool === "note"} onClick={() => setTool("note")} />}
      actions={
        notes.length > 0 && (
          <IconButton label={allVisible ? t("notes.hideAll") : t("notes.showAll")} onClick={() => void setAll(!allVisible)}>
            {allVisible ? <Eye /> : <EyeOff />}
          </IconButton>
        )
      }
    >
      {notes.length === 0 && <EmptyWidget>{t("notes.none")}</EmptyWidget>}
      <div {...listProps}>
        {notes.map((note) => {
          const editing = draft?.id === note.id
          return (
            <div
              key={note.id}
              onContextMenu={(e) => !isTextInput(e.target) && openMenu(e, noteMenu(reader, note, "sidebar", t))}
              className={cn(ROW, "py-2", editing && "bg-accent/50", pointedId === note.id && "bg-accent")}
            >
              <div className="flex items-start gap-1">
                {editing ? (
                  <NoteTitleField
                    draft={draft}
                    editor="sidebar"
                    className="h-row-target min-w-0 flex-1 rounded-md border bg-background px-3 text-body font-medium outline-none focus:ring-2 focus:ring-ring"
                  />
                ) : (
                  <button
                    type="button"
                    className="flex min-w-0 flex-1 gap-3 self-stretch rounded-md py-1.5 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring"
                    onClick={() => {
                      jumpTo({ x: note.x, y: note.y, w: note.w })
                      raise(note.id)
                    }}
                    onDoubleClick={() => editNote(note, "sidebar")}
                  >
                    <span
                      className="w-1 shrink-0 rounded-full"
                      style={{ background: palette[note.color_id] }}
                    />
                    <span className="min-w-0 flex-1">
                      <span className={cn("block truncate font-medium", !note.visible && "text-muted-foreground")}>{note.title}</span>
                      {note.body && (
                        <FoldedText state={stateOf(note.id)} lines={1} className="mt-0.5 text-label text-muted-foreground">
                          {note.body}
                        </FoldedText>
                      )}
                    </span>
                  </button>
                )}
                {!editing && (
                  <IconButton size="row" label={t("common.edit")} onClick={() => editNote(note, "sidebar")}>
                    <Pencil />
                  </IconButton>
                )}
                <IconButton
                  size="row"
                  label={note.visible ? t("notes.hide") : t("notes.show")}
                  onClick={() => api.setNoteVisible(note.id, !note.visible).then(reload)}
                >
                  {note.visible ? <Eye /> : <EyeOff />}
                </IconButton>
                <IconButton size="row" isDestructive className={TO_EDGE} label={t("common.delete")} onClick={() => void deleteNote(note.id)}>
                  <Trash2 />
                </IconButton>
              </div>
              {editing && (
                <div data-note-form className="mt-2 space-y-2 pb-1">
                  <NoteBodyField
                    draft={draft}
                    editor="sidebar"
                    className="thin-scroll h-40 w-full resize-y rounded-md border bg-background px-3 py-2 text-body outline-none focus:ring-2 focus:ring-ring"
                  />
                  <div className="-ml-1.5 flex">
                    {COLOR_IDS.map((id, i) => (
                      <Swatch
                        key={id}
                        color={palette[id]}
                        label={t("tools.color", { n: i + 1 })}
                        isChosen={draft.colorId === id}
                        onClick={() => updateDraft({ colorId: id })}
                      />
                    ))}
                  </div>
                  <div className="flex justify-end gap-2">
                    <Button variant="outline" onClick={cancelDraft}>{t("common.cancel")}</Button>
                    <Button onClick={() => void saveDraft()}>{t("common.save")}</Button>
                  </div>
                </div>
              )}
            </div>
          )
        })}
      </div>
    </WidgetFrame>
  )
}
