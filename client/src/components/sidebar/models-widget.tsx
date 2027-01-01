import { useState } from "react"
import { CircleStop, Loader2, Play } from "lucide-react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { megabytes } from "@/lib/format"
import type { ModelInMemory } from "@/lib/types"
import { inUnits, useResources } from "@/lib/use-resources"
import { cn } from "@/lib/utils"
import { useAppStore } from "@/stores/app-store"
import { useTranslationStore } from "@/stores/translation-store"
import { ROW, TO_EDGE, WidgetFrame } from "./widget-frame"

/** Which models are in memory, and how much of it the app takes. */
export function ModelsWidget() {
  const { t } = useTranslation()
  const { resources, look } = useResources()
  const isTranslating = useTranslationStore((s) => s.isOn)
  const toggleTranslation = useTranslationStore((s) => s.toggle)
  const isTranslatedHere = useAppStore((s) => s.taskChoices.translation === null)
  const [error, setError] = useState<unknown>(null)

  async function run(work: () => Promise<void>) {
    setError(null)
    await work().catch(setError)
    await look()
  }

  /** The tool for it goes off with the model, since the next translation would load it again. */
  const free = ({ kind }: ModelInMemory) => run(() => (kind === "translation" && isTranslating ? toggleTranslation() : api.modelFree(kind)))

  return (
    <WidgetFrame widget="models">
      {resources?.memory && (
        <dl className="mx-4 mb-2 grid grid-cols-2 rounded-md border py-2.5 text-center tabular-nums">
          {(["now", "peak"] as const).map((which) => (
            <div key={which} className="flex flex-col-reverse last:border-l">
              <dt className="text-label text-muted-foreground">{t(`models.${which}`)}</dt>
              <dd className="text-title">{inUnits(resources.memory![which])}</dd>
            </div>
          ))}
        </dl>
      )}
      {error !== null && <Failure error={error} className="px-4 py-2" />}
      {resources?.models.map((model) => (
        <div key={model.kind} className={cn(ROW, "flex items-center gap-2 py-3")}>
          <span className={cn("size-2 shrink-0 rounded-full", model.state === "no" ? "bg-muted-foreground/30" : "bg-emerald-500")} />
          <div className="min-w-0 flex-1 text-body">
            <p className="font-medium">{t(`models.kinds.${model.kind}`)}</p>
            <p className="text-label tabular-nums text-muted-foreground">
              {t(`models.${model.state}`)}
              {model.bytes > 0 && `, ${t("models.files", { size: megabytes(model.bytes) })}`}
            </p>
          </div>
          {model.state === "working" && <Loader2 className="size-icon shrink-0 animate-spin text-muted-foreground" />}
          {model.state === "yes" && (
            <IconButton size="row" label={t("models.free")} onClick={() => void free(model)} className={TO_EDGE}>
              <CircleStop />
            </IconButton>
          )}
          {model.state === "no" && model.kind === "translation" && isTranslatedHere && !isTranslating && (
            <IconButton size="row" label={t("models.load")} onClick={() => void run(toggleTranslation)} className={TO_EDGE}>
              <Play />
            </IconButton>
          )}
        </div>
      ))}
    </WidgetFrame>
  )
}
