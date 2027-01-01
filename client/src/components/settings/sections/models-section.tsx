import { useEffect, type ComponentType } from "react"
import { useTranslation } from "react-i18next"
import { Languages, ScanText } from "lucide-react"
import { FormulasIcon, MeaningIcon } from "@/lib/icons"
import type { Task } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"
import { Part } from "./part"
import { TaskModels } from "./task-models"

const TASKS: { task: Task; icon: ComponentType<{ className?: string }> }[] = [
  { task: "translation", icon: Languages },
  { task: "formulas", icon: FormulasIcon },
  { task: "meanings", icon: MeaningIcon },
  { task: "scans", icon: ScanText },
]

/** What translates, reads and searches papers. */
export function ModelsSection() {
  const { t } = useTranslation()
  const part = useAppStore((s) => s.settingsPart)
  const askLicenses = useAppStore((s) => s.askLicenses)
  // Without a network they are asked for again the next time.
  useEffect(() => void askLicenses().catch(() => {}), [askLicenses])
  useEffect(() => {
    if (part) document.getElementById(part)?.scrollIntoView({ block: "start" })
  }, [part])
  return TASKS.map(({ task, icon }) => (
    <Part key={task} id={task} title={t(`models.kinds.${task}`)} icon={icon}>
      <TaskModels task={task} />
    </Part>
  ))
}
