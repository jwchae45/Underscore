import type { ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { Check } from "lucide-react"
import { LanguageField } from "@/components/settings/sections/interface-fields"
import { cn } from "@/lib/utils"

/** What is asked at the first start, in this order. */
export const SETUP_STEPS = ["folder", "look", "palette", "services", "models"] as const
export type SetupStep = (typeof SETUP_STEPS)[number]
/** The steps that are a section of the settings have its name. */
export const STEP_NAMES = {
  folder: "setup.steps.folder",
  look: "setup.steps.look",
  palette: "settings.palette.title",
  services: "settings.categories.sources",
  models: "settings.categories.models",
} as const satisfies Record<SetupStep, string>

/** The buttons end where what is above them ends. */
const COLUMN = "mx-auto max-w-3xl"

interface Props {
  step: SetupStep
  /** Opens another step. Without it none can be opened yet. */
  onOpen?: (step: SetupStep) => void
  title: string
  about?: string
  children: ReactNode
  footer?: ReactNode
}

/** The window of the first start: all steps on the left, and the one that is open, always at the same place. */
export function SetupFrame({ step, onOpen, title, about, children, footer }: Props) {
  const { t } = useTranslation()
  const at = SETUP_STEPS.indexOf(step)
  return (
    <div className="flex h-full bg-background">
      <aside className="flex w-60 shrink-0 flex-col border-r bg-muted/40 px-3 py-10">
        <p className="px-3 text-title">Underscore</p>
        <ol className="mt-8 space-y-1">
          {SETUP_STEPS.map((name, i) => (
            <li key={name}>
              <button
                type="button"
                aria-current={name === step ? "step" : undefined}
                // The folder is chosen by then, and moved in the settings.
                disabled={!onOpen || name === "folder"}
                onClick={() => onOpen?.(name)}
                className={cn(
                  "flex h-target w-full items-center gap-3 rounded-md px-3 text-left text-body outline-none focus-visible:ring-2 focus-visible:ring-ring",
                  name === step ? "bg-foreground/12 font-medium" : "text-muted-foreground enabled:hover:bg-accent enabled:hover:text-foreground",
                )}
              >
                <span className="flex w-5 shrink-0 justify-center tabular-nums">{i < at ? <Check className="size-icon" /> : i + 1}</span>
                {t(STEP_NAMES[name])}
              </button>
            </li>
          ))}
        </ol>
        <div className="mt-auto px-3">
          <LanguageField />
        </div>
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <main className="thin-scroll min-h-0 flex-1 overflow-y-auto px-12 py-10" style={{ scrollbarGutter: "stable" }}>
          <div className={COLUMN}>
            <h1 className="text-title">{title}</h1>
            {about && <p className="mt-2 text-body text-muted-foreground">{about}</p>}
            <div className="mt-8">{children}</div>
          </div>
        </main>
        {footer && (
          <footer className="shrink-0 border-t py-4 pl-12 pr-[calc(--spacing(12)+var(--scrollbar-size))]">
            <div className={cn(COLUMN, "flex items-center gap-2")}>{footer}</div>
          </footer>
        )}
      </div>
    </div>
  )
}
