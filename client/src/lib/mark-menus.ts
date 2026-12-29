import type { TFunction } from "i18next"
import { Copy, Crosshair, Eye, EyeOff, Image, Pencil, Trash2 } from "lucide-react"
import { MemoIcon } from "@/lib/icons"
import { shapeBounds } from "@/components/reader/viewer-geometry"
import * as api from "@/lib/api"
import type { Capture, Highlight, StickyNote, TextBox } from "@/lib/types"
import { SEPARATOR, type MenuEntry } from "@/stores/context-menu-store"
import type { NoteDraft, ReaderStore } from "@/stores/reader-store"

async function andReload(reader: ReaderStore, change: Promise<void>) {
  await change
  await reader.getState().reloadMarks()
}

/** `words` are what a text highlight covers. */
export function highlightMenu(reader: ReaderStore, h: Highlight, words: string, t: TFunction): MenuEntry[] {
  return [
    { kind: "colors", chosen: h.color_id, choose: (id) => andReload(reader, api.setHighlightColor(h.id, id)) },
    SEPARATOR,
    {
      kind: "action",
      label: t(h.kind !== "text" ? "common.rename" : h.note_text ? "menu.editMemo" : "menu.addMemo"),
      icon: h.kind === "text" ? MemoIcon : Pencil,
      run: () => {
        reader.getState().jumpTo({ page: h.page, ...shapeBounds(h) })
        reader.getState().selectHighlight(h.id, true)
      },
    },
    ...(words
      ? [{ kind: "action", label: t("menu.copyText"), icon: Copy, run: () => navigator.clipboard.writeText(words) } as const]
      : []),
    SEPARATOR,
    { kind: "action", label: t("common.delete"), icon: Trash2, isDestructive: true, run: () => reader.getState().deleteHighlight(h.id) },
  ]
}

export function noteMenu(reader: ReaderStore, note: StickyNote, editor: NoteDraft["editor"], t: TFunction): MenuEntry[] {
  return [
    {
      kind: "colors",
      chosen: note.color_id,
      choose: (color_id) => andReload(reader, api.editNote(note.id, { title: note.title, body: note.body, color_id })),
    },
    SEPARATOR,
    { kind: "action", label: t("common.edit"), icon: Pencil, run: () => reader.getState().editNote(note, editor) },
    ...(note.body
      ? [{ kind: "action", label: t("menu.copyText"), icon: Copy, run: () => navigator.clipboard.writeText(note.body) } as const]
      : []),
    SEPARATOR,
    {
      kind: "action",
      label: t(note.visible ? "notes.hide" : "notes.show"),
      icon: note.visible ? EyeOff : Eye,
      run: () => andReload(reader, api.setNoteVisible(note.id, !note.visible)),
    },
    { kind: "action", label: t("common.delete"), icon: Trash2, isDestructive: true, run: () => reader.getState().deleteNote(note.id) },
  ]
}

export function textBoxMenu(reader: ReaderStore, box: TextBox, t: TFunction): MenuEntry[] {
  return [
    { kind: "textColors", chosen: box.color, choose: (color) => reader.getState().storeText({ ...box, color }) },
    SEPARATOR,
    {
      kind: "action",
      label: t("common.edit"),
      icon: Pencil,
      run: () => {
        reader.getState().jumpTo({ page: box.page, ...box.rect })
        reader.getState().writeText(box)
      },
    },
    { kind: "action", label: t(box.is_formula ? "formula.copy" : "menu.copyText"), icon: Copy, run: () => navigator.clipboard.writeText(box.text) },
    SEPARATOR,
    { kind: "action", label: t("common.delete"), icon: Trash2, isDestructive: true, run: () => reader.getState().deleteText(box.id) },
  ]
}

/** Device pixels per point of a copied image. */
const COPY_SCALE = 3

async function copyImage({ paper_key, page, region }: Capture) {
  const image = api.pdfRenderRegion(paper_key, page, region, COPY_SCALE)
  await navigator.clipboard.write([new ClipboardItem({ "image/png": image })])
}

/** `rename` is there where the name is shown. */
export function captureMenu(reader: ReaderStore, c: Capture, t: TFunction, rename?: () => void): MenuEntry[] {
  return [
    { kind: "action", label: t("menu.copyImage"), icon: Image, run: () => copyImage(c) },
    { kind: "action", label: t("menu.showOnPage"), icon: Crosshair, run: () => reader.getState().jumpTo({ page: c.page, ...c.region }) },
    ...(rename ? [{ kind: "action", label: t("common.rename"), icon: Pencil, run: rename } as const] : []),
    SEPARATOR,
    {
      kind: "action",
      label: t(c.visible ? "captures.hide" : "captures.show"),
      icon: c.visible ? EyeOff : Eye,
      run: () => andReload(reader, api.setCaptureVisible(c.id, !c.visible)),
    },
    { kind: "action", label: t("common.delete"), icon: Trash2, isDestructive: true, run: () => andReload(reader, api.deleteCapture(c.id)) },
  ]
}
