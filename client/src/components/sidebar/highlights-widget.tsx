import { memo, useEffect, useMemo, useState, type MouseEvent } from "react"
import { useTranslation } from "react-i18next"
import { Pencil, PenLine, Plus, Square, Trash2 } from "lucide-react"
import { HighlightIcon } from "@/lib/icons"
import { highlightMenu } from "@/lib/mark-menus"
import { openMenu } from "@/stores/context-menu-store"
import { wordsIn } from "@/components/reader/page-text"
import { shapeBounds } from "@/components/reader/viewer-geometry"
import { NameInput } from "@/components/name-input"
import { Dropdown } from "@/components/ui/dropdown"
import { IconButton } from "@/components/ui/icon-button"
import { useSteady } from "@/hooks/use-steady"
import * as api from "@/lib/api"
import { isTextInput } from "@/lib/keyboard"
import { COLOR_IDS, type Highlight, type ScannedPage } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { useReader, useReaderStore } from "@/stores/reader-store"
import { cn } from "@/lib/utils"
import { FoldedText } from "./fold"
import { useUnfolding, type FoldState } from "./use-unfolding"
import { EmptyWidget, ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

interface ReadWords {
  text: string
  /** What its page was then, when it has no letters of its own. */
  scan: ScannedPage | undefined
}
type Words = ReadonlyMap<string, ReadWords>
const NO_WORDS: Words = new Map()

/** The highlighted words by highlight, as far as they are read. A page is let go again once its words are found. */
function useWords(paperKey: string | undefined, highlights: Highlight[]): Words {
  const [read, setRead] = useState<{ paperKey?: string; words: Words }>({ words: NO_WORDS })
  const words = read.paperKey === paperKey ? read.words : NO_WORDS
  const scanned = useReaderStore((s) => s.scanned)
  const scans = new Map(scanned.map((scan) => [scan.page, scan]))
  const isRead = ({ id, page }: Highlight) => words.has(id) && words.get(id)?.scan === scans.get(page)
  const missing = highlights.flatMap((h) => (h.kind === "text" && !isRead(h) ? [h] : []))
  useEffect(() => {
    if (!paperKey || missing.length === 0) return
    let isCurrent = true
    const pages = [...new Set(missing.map((h) => h.page))]
    void Promise.all(
      pages.map(async (page) => {
        const lines = await api.pdfTextLines(paperKey, page)
        return missing.filter((h) => h.page === page).map((h) => [h.id, { text: wordsIn(lines, h.quads), scan: scans.get(page) }] as const)
      }),
    )
      .then((added) => {
        if (isCurrent) setRead({ paperKey, words: new Map([...words, ...added.flat()]) })
      })
      .catch(() => {})
    return () => {
      isCurrent = false
    }
  }, [paperKey, scanned, missing.map((h) => h.id).join()])
  return words
}

type HighlightActions = {
  show: (highlight: Highlight) => void
  startRenaming: (highlight: Highlight) => void
  rename: (id: string, name: string | null) => void
  remove: (highlight: Highlight) => void
  openMenu: (event: MouseEvent, highlight: Highlight) => void
}

interface RowProps {
  highlight: Highlight
  text: string
  color: string
  isActive: boolean
  /** On the paper, with all of its color. */
  isHidden: boolean
  isRenaming: boolean
  fold: FoldState
  /** The same for as long as the list is there, so that a row is only rendered again when something of it changes. */
  actions: HighlightActions
}

const HighlightRow = memo(function HighlightRow({ highlight: h, text, color, isActive, isHidden, isRenaming, fold, actions }: RowProps) {
  const { t } = useTranslation()
  return (
    <div
      onContextMenu={(e) => !isTextInput(e.target) && actions.openMenu(e, h)}
      className={cn(ROW, "flex items-start gap-1 py-2", isActive && "bg-accent", isHidden && "opacity-40")}
    >
      {isRenaming ? (
        <NameInput name={text} onDone={(name) => actions.rename(h.id, name)} className="h-row-target flex-1 text-body" />
      ) : (
        <button
          type="button"
          onDoubleClick={() => h.kind !== "text" && actions.startRenaming(h)}
          className="flex min-w-0 flex-1 gap-3 self-stretch rounded-md py-1.5 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring"
          onClick={() => actions.show(h)}
        >
          <span className="w-1 shrink-0 rounded-full" style={{ background: color }} />
          <span className="min-w-0 flex-1">
            <FoldedText state={fold} lines={2}>{text}</FoldedText>
            {h.note_text && <span className="mt-1 block text-label text-muted-foreground">{h.note_text}</span>}
          </span>
        </button>
      )}
      {h.kind !== "text" && (
        <IconButton size="row" label={t("common.rename")} onClick={() => actions.startRenaming(h)}>
          <Pencil />
        </IconButton>
      )}
      <IconButton size="row" isDestructive className={TO_EDGE} label={t("common.delete")} onClick={() => actions.remove(h)}>
        <Trash2 />
      </IconButton>
    </div>
  )
})

export function HighlightsWidget() {
  const { t } = useTranslation()
  const reader = useReader()
  const palette = useAppStore((s) => s.settings?.palette)
  const paperKey = useReaderStore((s) => s.paper?.paper_key)
  const highlights = useReaderStore((s) => s.highlights)
  const skipped = useReaderStore((s) => s.skippedHighlights)
  const hidden = useReaderStore((s) => s.hiddenColors)
  const toggle = useReaderStore((s) => s.toggleHiddenColor)
  const jumpTo = useReaderStore((s) => s.jumpTo)
  const takeUp = useReaderStore((s) => s.takeUp)
  const pointedId = useReaderStore((s) => (s.pointed?.from === "paper" ? s.pointed.id : null))
  const selectHighlight = useReaderStore((s) => s.selectHighlight)
  const selectedId = useReaderStore((s) => s.selectedHighlightId)
  const deleteHighlight = useReaderStore((s) => s.deleteHighlight)
  const words = useWords(paperKey, highlights)
  const reloadMarks = useReaderStore((s) => s.reloadMarks)
  const [renamingId, setRenamingId] = useState<string | null>(null)
  const sorted = useMemo(
    () => [...highlights].sort((a, b) => a.page - b.page || a.created_at.localeCompare(b.created_at)),
    [highlights],
  )
  const point = useReaderStore((s) => s.point)
  const { listProps, stateOf } = useUnfolding(sorted.map(({ id }) => id), (id) => point("list", id))
  const actions = useSteady<HighlightActions>({
    show: (h) => {
      jumpTo({ page: h.page, ...shapeBounds(h) })
      selectHighlight(h.id)
    },
    startRenaming: (h) => setRenamingId(h.id),
    rename: (id, name) => void rename(id, name),
    remove: (h) => void deleteHighlight(h.id),
    openMenu: (e, h) => openMenu(e, highlightMenu(reader, h, words.get(h.id)?.text ?? "", t)),
  })
  if (!palette) return null

  async function rename(id: string, name: string | null) {
    setRenamingId(null)
    if (name === null) return
    await api.renameHighlight(id, name)
    await reloadMarks()
  }

  function describe(h: Highlight): string {
    if (h.kind !== "text") return h.name ?? t(h.kind === "area" ? "highlights.kindArea" : "highlights.kindFreeform")
    return words.get(h.id)?.text || t("highlights.kindText")
  }

  return (
    <WidgetFrame
      widget="highlights"
      actions={
        <div className="mr-1 flex">
          {COLOR_IDS.map((id) => {
            const label = hidden.has(id) ? t("highlights.show") : t("highlights.hide")
            return (
              <button
                key={id}
                type="button"
                onClick={() => toggle(id)}
                aria-pressed={!hidden.has(id)}
                aria-label={label}
                title={label}
                className="flex h-row-target w-8 items-center justify-center rounded-md outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
              >
                <span
                  className="size-icon rounded-full border-2"
                  style={{ borderColor: palette[id], background: hidden.has(id) ? "transparent" : palette[id] }}
                />
              </button>
            )
          })}
        </div>
      }
      add={
        <Dropdown
          label={t("highlights.add")}
          className="h-target w-full justify-center"
          sections={[
            [
              { label: t("tools.text"), icon: HighlightIcon, run: () => takeUp("text") },
              { label: t("tools.area"), icon: Square, run: () => takeUp("area") },
              { label: t("tools.freeform"), icon: PenLine, run: () => takeUp("freeform") },
            ],
          ]}
        >
          <span className="flex items-center gap-2 font-medium">
            <Plus className="size-icon" />
            {t("highlights.add")}
          </span>
        </Dropdown>
      }
    >
      {skipped > 0 && (
        <p className="px-4 pb-2 text-label text-amber-700 dark:text-amber-400">{t("highlights.skipped", { count: skipped })}</p>
      )}
      {sorted.length === 0 && <EmptyWidget>{t("highlights.none")}</EmptyWidget>}
      <div {...listProps}>
        {sorted.map((h) => (
          <HighlightRow
            key={h.id}
            highlight={h}
            text={describe(h)}
            color={palette[h.color_id]}
            isActive={selectedId === h.id || pointedId === h.id}
            isHidden={hidden.has(h.color_id)}
            isRenaming={renamingId === h.id}
            fold={stateOf(h.id)}
            actions={actions}
          />
        ))}
      </div>
    </WidgetFrame>
  )
}
