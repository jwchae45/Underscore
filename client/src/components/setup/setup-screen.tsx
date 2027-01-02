import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { draftOf, storeDraft, type DraftProps } from "@/components/settings/settings-draft"
import { InvertField, ThemeField, ZoomField } from "@/components/settings/sections/interface-fields"
import { GpuField } from "@/components/settings/sections/gpu-field"
import { PaletteField } from "@/components/settings/sections/palette-field"
import { FormulaModel, MeaningModel } from "@/components/settings/sections/fetched-models"
import { NotionPart } from "@/components/settings/sections/notion-part"
import { PapersFolderSection } from "@/components/settings/sections/papers-folder-section"
import { Part } from "@/components/settings/sections/part"
import { TaskModels } from "@/components/settings/sections/task-models"
import { TranslationModel } from "@/components/settings/sections/translation-model"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import { resolvedTheme } from "@/lib/theme"
import { useAppStore, useSettings } from "@/stores/app-store"
import { useZoomStore } from "@/stores/zoom-store"
import { LookPreview, PalettePreview } from "./look-preview"
import { ServiceCard } from "./service-card"
import { SETUP_STEPS, SetupFrame, type SetupStep } from "./setup-frame"

const KEY_PAGES = {
  openalex: "https://openalex.org/settings/api-key",
  semanticScholar: "https://www.semanticscholar.org/product/api",
}

/** What the user may set before the first paper, one thing after the other. Every step can be left as it is. */
export function SetupScreen({ from }: { from: SetupStep }) {
  const { t } = useTranslation()
  const settings = useSettings()
  const setSettings = useAppStore((s) => s.setSettings)
  const closeSetup = useAppStore((s) => s.closeSetup)
  const [step, setStep] = useState<SetupStep>(from)
  const [draft, setDraft] = useState(() => draftOf(settings))
  const [error, setError] = useState<unknown>(null)
  const [isMoving, setMoving] = useState(false)
  const at = SETUP_STEPS.indexOf(step)
  const isLast = at === SETUP_STEPS.length - 1

  const draftProps: DraftProps = {
    draft,
    edit: (patch) => {
      // The screen itself shows the scale at once, as it does the theme.
      if (patch.zoomLevel) useZoomStore.getState().setLevel(patch.zoomLevel)
      setDraft((d) => ({ ...d, ...patch }))
    },
  }

  async function leaveTo(next: SetupStep | null) {
    setError(null)
    try {
      setSettings(await storeDraft(draft))
      if (next === null) closeSetup()
      else setStep(next)
    } catch (err) {
      setError(err)
    }
  }

  return (
    <div className="h-full" inert={isMoving}>
      <SetupFrame
        step={step}
        onOpen={(step) => void leaveTo(step)}
        footer={
          <>
            {at > 0 && (
              <Button variant="outline" onClick={() => void leaveTo(SETUP_STEPS[at - 1])}>
                {t("setup.back")}
              </Button>
            )}
            <div className="flex-1" />
            {!isLast && (
              <Button variant="ghost" onClick={() => void leaveTo(null)}>
                {t("setup.skip")}
              </Button>
            )}
            <Button onClick={() => void leaveTo(isLast ? null : SETUP_STEPS[at + 1])}>{isLast ? t("setup.start") : t("setup.next")}</Button>
          </>
        }
      >
        {step === "folder" && (
          <div className="space-y-6">
            <Part title={t("storage.computer")}>
              <p className="text-body text-muted-foreground">{t("folder.description")}</p>
              <PapersFolderSection onMoving={setMoving} isNamed={false} />
            </Part>
            <NotionPart />
          </div>
        )}
        {step === "look" && (
          <div className="space-y-6">
            <div className="flex flex-wrap items-end gap-x-10 gap-y-6">
              <ThemeField {...draftProps} />
              <ZoomField {...draftProps} />
              <div className="flex h-target items-center">
                <InvertField {...draftProps} />
              </div>
            </div>
            <LookPreview theme={resolvedTheme(draft.theme)} isInverted={draft.paperInverted} />
          </div>
        )}
        {step === "palette" && (
          <div className="space-y-6">
            <PaletteField {...draftProps} isNamed={false} />
            <PalettePreview palette={draft.palette} />
          </div>
        )}
        {step === "services" && <Services />}
        {step === "models" && <Models />}
        {error !== null && <Failure error={error} className="mt-6 text-body" />}
      </SetupFrame>
    </div>
  )
}

function Models() {
  const { t } = useTranslation()
  const [device, setDevice] = useState<string | null>(null)
  const [error, setError] = useState<unknown>(null)
  return (
    <div className="space-y-3">
      <TranslationModel isMeasured />
      <FormulaModel isMeasured />
      <MeaningModel isMeasured />
      <Part title={t("setup.scans")}>
        <TaskModels task="scans" isLocalOnly device={device} />
        <GpuField onError={setError} onDevice={setDevice} isCheckbox />
        {error !== null && <Failure error={error} className="text-body" />}
      </Part>
    </div>
  )
}

function Services() {
  const { t } = useTranslation()
  const keyStored = useAppStore((s) => s.keyStored)
  return (
    <div className="grid gap-3">
      <ServiceCard
        name="OpenAlex"
        about={t("setup.about.openalex")}
        isOpenAtFirst
        keyPage={KEY_PAGES.openalex}
        readStatus={api.openalexKeyStatus}
        check={api.openalexCheckKey}
        store={async (key) => {
          await api.openalexSetKey(key)
          void keyStored()
        }}
        clear={api.openalexClearKey}
      />
      <ServiceCard
        name="Semantic Scholar"
        about={t("setup.about.semanticScholar")}
        keyPage={KEY_PAGES.semanticScholar}
        readStatus={api.semanticScholarKeyStatus}
        check={api.checkSemanticScholarKey}
        store={async (key) => {
          await api.setSemanticScholarKey(key)
          void keyStored()
        }}
        clear={api.clearSemanticScholarKey}
      />
    </div>
  )
}
