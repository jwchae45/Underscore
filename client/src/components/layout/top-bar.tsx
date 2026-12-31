import { useTranslation } from "react-i18next"
import { Download, House, Plus, Settings } from "lucide-react"
import { SideBySideIcon } from "@/lib/icons"
import { IconButton } from "@/components/ui/icon-button"
import type { Project } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { usePaneStore, useReaderStore } from "@/stores/reader-store"
import { inOrder, splitWith } from "@/stores/tab-groups"
import { UpdateButton } from "@/components/update-button"
import { TabBar } from "./tab-bar"

export function TopBar({ project }: { project: Project }) {
  const { t } = useTranslation()
  const closeProject = useAppStore((s) => s.closeProject)
  const setIngestOpen = useAppStore((s) => s.setIngestOpen)
  const setExportOpen = useAppStore((s) => s.setExportOpen)
  const openSettings = useAppStore((s) => s.openSettings)
  const isPaperOpen = useReaderStore((s) => s.paper !== null)
  const tabs = useAppStore((s) => s.tabs)
  const rightTabId = usePaneStore((s) => s.rightTabId)
  const closeRight = usePaneStore((s) => s.closeRight)
  const active = tabs.find((tab) => tab.is_active)
  // The next tab, or the one before the last.
  const row = inOrder(tabs)
  const at = row.findIndex((tab) => tab === active)
  const beside = row[at + 1] ?? row[at - 1]

  return (
    <header className="flex h-11 shrink-0 items-center gap-1 border-b bg-muted/50 px-1.5">
      <IconButton onClick={closeProject} label={t("nav.home")}>
        <House />
      </IconButton>
      <TabBar project={project} />
      {tabs.length > 1 && (
        <IconButton
          aria-pressed={rightTabId !== null}
          onClick={() => (rightTabId ? closeRight() : void splitWith(beside.id))}
          label={t("nav.sideBySide")}
        >
          <SideBySideIcon />
        </IconButton>
      )}
      <IconButton onClick={() => setIngestOpen(true)} label={t("nav.addPaper")}>
        <Plus />
      </IconButton>
      <IconButton onClick={() => setExportOpen(true)} disabled={!isPaperOpen} label={t("nav.export")}>
        <Download />
      </IconButton>
      <UpdateButton />
      <IconButton label={t("nav.settings")} shortcut="settings" onClick={() => openSettings()}>
        <Settings />
      </IconButton>
    </header>
  )
}
