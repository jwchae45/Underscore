import { useTranslation } from "react-i18next"
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog"
import { useGlossaryStore } from "@/stores/glossary-store"
import { GlossaryPanel } from "./glossary-panel"

/** The glossary over the paper, as the settings are. */
export function GlossaryDialog() {
  const { t } = useTranslation()
  const { isOpen, setOpen } = useGlossaryStore()
  return (
    <Dialog open={isOpen} onOpenChange={setOpen}>
      <DialogContent className="flex h-[calc(100%-4rem)] max-h-180 flex-col gap-4 overflow-hidden pb-0 pr-0 sm:max-w-3xl">
        <DialogTitle>{t("glossary.title")}</DialogTitle>
        <div className="thin-scroll min-h-0 flex-1 overflow-y-auto pb-6 pr-[calc(--spacing(6)-var(--scrollbar-size))]">
          <GlossaryPanel />
        </div>
      </DialogContent>
    </Dialog>
  )
}
