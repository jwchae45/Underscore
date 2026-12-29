import { useTranslation } from "react-i18next"
import { Settings } from "lucide-react"
import { UpdateButton } from "@/components/update-button"
import { IconButton } from "@/components/ui/icon-button"
import { useAppStore } from "@/stores/app-store"
import { McpPanel } from "./mcp-panel"

/** What the app shows when it was installed without the viewer. */
export function McpScreen() {
  const { t } = useTranslation()
  const openSettings = useAppStore((s) => s.openSettings)
  return (
    <div className="thin-scroll h-full overflow-y-auto bg-background px-6 py-8 text-body">
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-6">
        <header className="flex items-center gap-2">
          <h1 className="flex-1 text-display">Underscore MCP</h1>
          <UpdateButton />
          <IconButton label={t("nav.settings")} onClick={() => openSettings()}>
            <Settings />
          </IconButton>
        </header>
        <McpPanel />
      </div>
    </div>
  )
}
