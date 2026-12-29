import { useState } from "react"
import { useTranslation } from "react-i18next"
import { Failure } from "@/components/failure"
import { draftOf, storeDraft, type DraftProps } from "@/components/settings/settings-draft"
import { InvertField, ThemeField, ZoomField } from "@/components/settings/sections/interface-fields"
import { LocalModels } from "@/components/settings/sections/local-models"
import { PaletteField } from "@/components/settings/sections/palette-field"
import { ScansSection } from "@/components/settings/sections/scans-section"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import { resolvedTheme } from "@/lib/theme"
import { useAppStore, useSettings } from "@/stores/app-store"
import { useZoomStore } from "@/stores/zoom-store"
import { LookPreview, PalettePreview } from "./look-preview"
import { ServiceCard } from "./service-card"

const KEY_PAGES = {
  openalex: "https://openalex.org/settings/api-key",
  semanticScholar: "https://www.semanticscholar.org/product/api",
}

const STEPS = ["look", "palette", "services", "scans"] as const

/** What the user may set before the first paper, one thing after the other. Every step can be left as it is. */
export function SetupScreen() {
  const { t } = useTranslation()
  const settings = useSettings()
  const setSettings = useAppStore((s) => s.setSettings)
  const setSetupOpen = useAppStore((s) => s.setSetupOpen)
  const isTranslatedHere = useAppStore((s) => !s.translationChoice?.service)
  const [at, setAt] = useState(0)
  const [draft, setDraft] = useState(() => draftOf(settings))
  const [error, setError] = useState<unknown>(null)
  const step = STEPS[at]
  const isLast = at === STEPS.length - 1

  const draftProps: DraftProps = {
    draft,
    edit: (patch) => {
      // The screen itself shows the scale at once, as it does the theme.
      if (patch.zoomLevel) useZoomStore.getState().setLevel(patch.zoomLevel)
      setDraft((d) => ({ ...d, ...patch }))
    },
  }

  async function leaveTo(next: number | null) {
    setError(null)
    try {
      setSettings(await storeDraft(draft))
      if (next === null) setSetupOpen(false)
      else setAt(next)
    } catch (err) {
      setError(err)
    }
  }

  return (
    <div className="flex h-full flex-col bg-background">
      <div className="thin-scroll flex min-h-0 flex-1 overflow-y-auto px-8 py-10" style={{ scrollbarGutter: "stable both-edges" }}>
        <div className="m-auto w-full max-w-5xl">
          <p className="text-label tabular-nums text-muted-foreground">
            {at + 1} / {STEPS.length}
          </p>
          <h1 className="mb-6 mt-1 text-title">{t(`setup.steps.${step}`)}</h1>
          {step === "look" && (
            <div className="flex items-start gap-10">
              <div className="w-72 shrink-0 space-y-6">
                <ThemeField {...draftProps} />
                <ZoomField {...draftProps} />
                <InvertField {...draftProps} />
              </div>
              <div className="min-w-0 flex-1">
                <LookPreview theme={resolvedTheme(draft.theme)} isInverted={draft.paperInverted} />
              </div>
            </div>
          )}
          {step === "palette" && (
            <div className="flex items-start gap-10">
              <div className="w-72 shrink-0 space-y-6">
                <PaletteField {...draftProps} />
              </div>
              <div className="min-w-0 flex-1">
                <PalettePreview palette={draft.palette} />
              </div>
            </div>
          )}
          {step === "services" && <Services />}
          {step === "scans" && (
            <div className="max-w-3xl space-y-6">
              <ScansSection />
              <LocalModels isUsed={isTranslatedHere} onUse={async () => {}} />
            </div>
          )}
          {error !== null && <Failure error={error} className="mt-6 text-body" />}
        </div>
      </div>
      <footer className="flex shrink-0 items-center gap-2 border-t px-8 py-4">
        <Button variant="outline" onClick={() => void leaveTo(at - 1)} disabled={at === 0}>
          {t("setup.back")}
        </Button>
        <div className="flex-1" />
        {!isLast && (
          <Button variant="ghost" onClick={() => void leaveTo(null)}>
            {t("setup.skip")}
          </Button>
        )}
        <Button onClick={() => void leaveTo(isLast ? null : at + 1)}>{isLast ? t("setup.start") : t("setup.next")}</Button>
      </footer>
    </div>
  )
}

function Services() {
  const keyStored = useAppStore((s) => s.keyStored)
  return (
    <div className="grid max-w-lg gap-4">
      <ServiceCard
        name="OpenAlex"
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
