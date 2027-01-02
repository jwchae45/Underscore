import { useEffect, useRef, useState, type PointerEvent } from "react"
import { useTranslation } from "react-i18next"
import { Copy, FilePen, Pencil, ScanText, SpellCheck, Undo2, X } from "lucide-react"
import { NameInput } from "@/components/name-input"
import { SideBySideIcon } from "@/lib/icons"
import { openMenu, SEPARATOR, type MenuEntry } from "@/stores/context-menu-store"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { isMainTab, tabName } from "@/lib/tab-name"
import type { Project, ProjectTab } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { shortcutOf } from "@/lib/shortcuts"
import { cn } from "@/lib/utils"
import { usePaneStore, useReader, useReaderStore, type Pane } from "@/stores/reader-store"
import { spotAt, useTabDragStore } from "@/stores/tab-drag-store"
import { closeTab, inOrder, isKeptLeft, putTab, showTab } from "@/stores/tab-groups"
import { PaperTitle } from "@/components/paper-title"
import { WaitingDots } from "@/components/waiting-dots"
import { OpeningTab } from "./opening-tab"

const DRAG_PX = 5

/** The open papers. The first is the main one of the project: it carries the name of the project and stays. */
export function TabBar({ project }: { project: Project }) {
  const { t } = useTranslation()
  const tabs = useAppStore((s) => s.tabs)
  const setTabs = useAppStore((s) => s.setTabs)
  const openings = useAppStore((s) => s.openings)
  const identifying = useAppStore((s) => s.identifying)
  const ocrModels = useAppStore((s) => s.ocrModels)
  const refreshOcrModels = useAppStore((s) => s.refreshOcrModels)
  const modelsAbout = useAppStore((s) => s.modelsAbout)
  const scanApi = useAppStore((s) => s.apis.find(({ id }) => id === s.taskChoices.scans))
  const scanReaders = [
    ...ocrModels.filter(({ state }) => state === "ready").map(({ model }) => ({ model, name: modelsAbout?.[model].name ?? "" })),
    ...(scanApi ? [{ model: null, name: scanApi.model ?? scanApi.name }] : []),
  ]
  const reader = useReader()
  const isScan = useReaderStore((s) => s.scanned.length > 0)
  const isInstead = useReaderStore((s) => s.scanned.some((page) => page.is_instead))
  const hasLetters = useReaderStore((s) => s.paper !== null && s.scanned.length < s.paper.pages.length)
  useEffect(() => {
    if (isScan) void refreshOcrModels().catch(() => {})
  }, [isScan, refreshOcrModels])
  const renameProject = useAppStore((s) => s.renameProject)
  const setEdited = useAppStore((s) => s.setEdited)
  const [renamingId, setRenamingId] = useState<string | null>(null)
  const dragged = useTabDragStore((s) => s.tabId)
  const spot = useTabDragStore((s) => s.spot)

  const focused = usePaneStore((s) => s.focused)
  const rightTabId = usePaneStore((s) => s.rightTabId)
  const rightIds = usePaneStore((s) => s.rightIds)
  // Which tab stands first depends on it.
  usePaneStore((s) => s.mainOnLeft)
  const closeRight = usePaneStore((s) => s.closeRight)
  const pressed = useRef<{ x: number; y: number } | null>(null)

  const drag = (tab: ProjectTab) => ({
    onPointerDown: (e: PointerEvent<HTMLDivElement>) => {
      if (e.button !== 0 || (e.target instanceof Element && e.target.closest("button"))) return
      e.currentTarget.setPointerCapture(e.pointerId)
      pressed.current = { x: e.clientX, y: e.clientY }
    },
    onPointerMove: (e: PointerEvent<HTMLDivElement>) => {
      const from = pressed.current
      if (!from) return
      const isDragged = useTabDragStore.getState().tabId === tab.id
      if (!isDragged && Math.hypot(e.clientX - from.x, e.clientY - from.y) < DRAG_PX) return
      const spot = spotAt(e.clientX, e.clientY)
      const isAllowed = !isKeptLeft(tab) || (spot?.pane === "left" && spot.before === undefined)
      useTabDragStore.setState({ tabId: tab.id, spot: isAllowed ? spot : null })
    },
    onPointerUp: () => {
      const { tabId, spot } = useTabDragStore.getState()
      if (!pressed.current) return
      pressed.current = null
      useTabDragStore.setState({ tabId: null, spot: null })
      if (tabId === null) void showTab(tab.id)
      else if (spot) void putTab(tab.id, spot)
    },
    onPointerCancel: () => {
      pressed.current = null
      useTabDragStore.setState({ tabId: null, spot: null })
    },
  })

  async function close(closing: ProjectTab[]) {
    for (const tab of closing) await closeTab(tab.id)
  }

  const isShown = (tab: ProjectTab) => tab.is_active || tab.id === rightTabId
  const isFocused = (tab: ProjectTab) => (focused === "right" ? tab.id === rightTabId : tab.is_active)
  const isMain = (tab: ProjectTab) => isMainTab(project, tab)
  const ordered = inOrder(tabs)
  const groups: { pane: Pane; tabs: ProjectTab[] }[] = rightTabId
    ? [
        { pane: "left", tabs: ordered.filter((tab) => !rightIds.includes(tab.id)) },
        { pane: "right", tabs: ordered.filter((tab) => rightIds.includes(tab.id)) },
      ]
    : [{ pane: "left", tabs: ordered }]

  const nameOf = (tab: ProjectTab) => tabName(project, tab)

  /** An empty name gives a paper its own title back. */
  async function rename(tab: ProjectTab, name: string) {
    if (isMain(tab)) return renameProject(project.id, name)
    setTabs(await api.projectRenameTab(project.id, tab.id, name))
  }

  // With many tabs some are out of view.
  const current = useRef<HTMLDivElement>(null)
  const currentId = ordered.find(isFocused)?.id
  useEffect(() => {
    current.current?.scrollIntoView({ block: "nearest", inline: "nearest" })
  }, [currentId, tabs.length])

  const onKey = useRef((_: KeyboardEvent) => {})
  onKey.current = (e) => {
    const shortcut = shortcutOf(e)
    if (shortcut === undefined || document.querySelector("[role=dialog]")) return
    const at = ordered.findIndex(isFocused)
    const ring = groups.find(({ tabs }) => tabs.some(isFocused))?.tabs ?? []
    if ((shortcut === "nextTab" || shortcut === "previousTab") && ring.length > 1) {
      e.preventDefault()
      const from = ring.findIndex(isFocused)
      void showTab(ring[(from + (shortcut === "previousTab" ? -1 : 1) + ring.length) % ring.length].id)
    }
    if (shortcut === "closeTab") {
      e.preventDefault()
      if (at >= 0 && !isMain(ordered[at])) void close([ordered[at]])
    }
  }
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => onKey.current(e)
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [])

  function menuOf(tab: ProjectTab): MenuEntry[] {
    const others = ordered.filter((other) => other.id !== tab.id && !isMain(other))
    return [
      { kind: "action", label: t("common.rename"), icon: Pencil, run: () => setRenamingId(tab.id) },
      ...(isMain(tab) ? [{ kind: "action", label: t("home.edit.open"), icon: FilePen, run: () => setEdited(project) } as const] : []),
      ...(tab.title !== null && nameOf(tab) !== tab.title
        ? [{ kind: "action", label: t("menu.originalTitle"), icon: Undo2, run: () => rename(tab, "") } as const]
        : []),
      ...(!isMain(tab) ? [{ kind: "action", label: t("reader.closeTab"), icon: X, run: () => close([tab]) } as const] : []),
      ...(isScan && isFocused(tab)
        ? [true, false].map((isCorrected) => ({
            kind: "action" as const,
            label: t(isCorrected ? "correction.useCorrectedInPaper" : "correction.useReadInPaper"),
            icon: SpellCheck,
            run: () => reader.getState().correctScan(null, isCorrected),
          }))
        : []),
      ...(isScan && isFocused(tab)
        ? scanReaders.map(({ model, name }) => ({
            kind: "action" as const,
            label: t("menu.readAgain", { model: name }),
            icon: ScanText,
            run: () => reader.getState().readScanAgain(model),
          }))
        : []),
      ...(hasLetters && isFocused(tab)
        ? [{ kind: "action", label: t("menu.readInstead"), icon: ScanText, run: () => reader.getState().readInstead() } as const]
        : []),
      ...(isInstead && isFocused(tab)
        ? [{ kind: "action", label: t("menu.takePrinted"), icon: Undo2, run: () => reader.getState().takePrinted() } as const]
        : []),
      { kind: "action", label: t("menu.closeOthers"), isDisabled: others.length === 0, run: () => close(others) },
      SEPARATOR,
      tab.id === rightTabId
        ? { kind: "action", label: t("menu.closeSplit"), icon: SideBySideIcon, run: closeRight }
        : {
            kind: "action",
            label: t("menu.showOnRight"),
            icon: SideBySideIcon,
            isDisabled: tabs.length < 2 || isKeptLeft(tab),
            run: () => putTab(tab.id, { pane: "right" }),
          },
      { kind: "action", label: t("menu.copyTitle"), icon: Copy, run: () => navigator.clipboard.writeText(nameOf(tab)) },
    ]
  }

  function tabOf(tab: ProjectTab) {
    if (tab.id === renamingId) {
      return (
        <div key={tab.id} className="flex w-80 shrink-0 items-center border-r px-1.5">
          <NameInput
            name={nameOf(tab)}
            onDone={(name) => {
              setRenamingId(null)
              if (name) void rename(tab, name)
            }}
            className="h-row-target w-full text-body"
          />
        </div>
      )
    }
    return (
      <div
        key={tab.id}
        role="tab"
        data-tab={tab.id}
        data-kept={isKeptLeft(tab) || undefined}
        aria-selected={isShown(tab)}
        ref={isFocused(tab) ? current : undefined}
        {...drag(tab)}
        onDoubleClick={() => setRenamingId(tab.id)}
        // The last one in view widens out of it, and its button to close with it.
        onTransitionEnd={(e) => {
          if (e.target === e.currentTarget && !dragged && e.currentTarget.matches(":hover")) e.currentTarget.scrollIntoView({ block: "nearest", inline: "nearest" })
        }}
        onContextMenu={(e) => openMenu(e, menuOf(tab))}
        className={cn(
          "relative flex min-w-44 max-w-72 cursor-pointer select-none items-center gap-1 border-r border-t-2 pb-0.5 pl-4 pr-1.5 text-body transition-[max-width] duration-200",
          // What moves under the pointer while a tab is dragged would move the place to drop it.
          !dragged && "hover:max-w-max hover:shrink-0 hover:delay-300",
          isMain(tab) && "pr-4 font-semibold",
          isShown(tab)
            ? cn("bg-background text-foreground", isFocused(tab) ? "border-t-primary" : "border-t-primary/30")
            : "border-t-transparent text-muted-foreground hover:bg-accent",
          dragged === tab.id && "opacity-50",
        )}
      >
        {spot?.before === tab.id && <DropLine />}
        <span className="min-w-0 flex-1 truncate">{identifying.includes(tab.paper_key) ? <WaitingDots /> : <PaperTitle text={nameOf(tab)} />}</span>
        {!isMain(tab) && (
          <IconButton
            size="row"
            label={t("reader.closeTab")}
            onClick={(e) => {
              e.stopPropagation()
              void close([tab])
            }}
          >
            <X />
          </IconButton>
        )}
      </div>
    )
  }

  return (
    <div className="flex min-w-0 flex-1 self-stretch">
      {groups.map(({ pane, tabs }) => (
        <div
          key={pane}
          data-tab-row={pane}
          role="tablist"
          className={cn("thin-tabs flex min-w-0 flex-1 basis-0 items-stretch overflow-x-auto border-l", pane === "right" && "border-l-4")}
          // Chromium scrolls sideways by itself only with Shift or a touchpad.
          onWheel={(e) => {
            if (e.deltaX === 0 && !e.shiftKey) e.currentTarget.scrollLeft += e.deltaY
          }}
        >
          {tabs.map(tabOf)}
          {spot?.pane === pane && spot.before === null && (
            <div className="relative">
              <DropLine />
            </div>
          )}
          {openings
            .filter((opening) => groups.length === 1 || opening.pane === pane)
            .map((opening) => (
              <OpeningTab key={`${opening.workId}:${opening.title}`} opening={opening} />
            ))}
        </div>
      ))}
    </div>
  )
}

/** Where a dragged tab would be put into the row. */
const DropLine = () => <div className="absolute inset-y-1 -left-0.5 z-10 w-1 rounded-full bg-primary" />
