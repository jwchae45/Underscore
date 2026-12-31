import { useState } from "react"
import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import { OfferField } from "@/components/ui/offer-field"
import { useOffers } from "@/hooks/use-offers"
import * as api from "@/lib/api"
import { megabytes } from "@/lib/format"
import { BrowserIcon } from "@/lib/icons"
import type { ModelChoice, ModelOffers } from "@/lib/types"

interface Props {
  /** Null while the model the app was made with is in use. */
  chosen: ModelChoice | null
  isBusy: boolean
  onChoose: (choice: ModelChoice) => void
  /** Goes back to the model the app was made with. Absent where both are in a list. */
  onReset?: () => void
}

/** Takes a model of the user's choice from Hugging Face. */
export function ModelPicker({ chosen, isBusy, onChoose, onReset }: Props) {
  const { t } = useTranslation()
  const [typed, setTyped] = useState(chosen?.repository ?? "")
  const [offers, setOffers] = useState<ModelOffers | null>(null)
  const [isLooking, setLooking] = useState(false)
  const [error, setError] = useState<unknown>(null)

  const [sought, setSought] = useState("")
  const offered = useOffers(sought, api.modelRepositories)

  async function look(repository: string) {
    setLooking(true)
    setError(null)
    setOffers(null)
    try {
      setOffers(await api.modelOffers(repository))
    } catch (err) {
      setError(err)
    } finally {
      setLooking(false)
    }
  }

  return (
    <div className="space-y-3 border-t px-3 py-3">
      <form
        className="flex gap-2"
        onSubmit={(e) => {
          e.preventDefault()
          if (typed.trim() && !isLooking) void look(typed.trim())
        }}
      >
        <OfferField
          value={typed}
          onChange={(next) => {
            setTyped(next)
            setSought(next)
          }}
          offered={offered}
          textOf={(repository) => repository}
          onChoose={(repository) => {
            setTyped(repository)
            void look(repository)
          }}
          aria-label={t("models.repository")}
          placeholder={t("models.repository")}
          spellCheck={false}
        />
        <Button type="submit" variant="outline" disabled={!typed.trim() || isLooking}>
          {isLooking && <Loader2 className="animate-spin" />}
          {t("models.look")}
        </Button>
      </form>
      {error !== null && <Failure error={error} />}
      {offers && (
        <div className="space-y-1.5">
          <div className="flex items-center gap-1 text-label text-muted-foreground">
            <span className="min-w-0 flex-1 truncate">
              {offers.repository}, {offers.license ? t("models.license", { name: offers.license }) : t("models.noLicense")}
            </span>
            <IconButton size="row" label={t("models.page")} onClick={() => void openUrl(`https://huggingface.co/${offers.repository}`).catch(setError)}>
              <BrowserIcon />
            </IconButton>
          </div>
          <ul className="thin-scroll max-h-60 divide-y overflow-y-auto rounded-md border">
            {offers.models.map(({ file, bytes }) => {
              const isChosen = chosen?.repository === offers.repository && chosen.file === file
              return (
                <li key={file} className="flex items-center gap-3 px-3 py-1.5">
                  <span className="min-w-0 flex-1 truncate" title={file}>
                    {file}
                  </span>
                  <span className="shrink-0 tabular-nums text-muted-foreground">{megabytes(bytes)}</span>
                  <Button size="sm" variant="outline" disabled={isBusy || isChosen} onClick={() => onChoose({ repository: offers.repository, file })}>
                    {t(isChosen ? "models.inUse" : "models.use")}
                  </Button>
                </li>
              )
            })}
          </ul>
        </div>
      )}
      {chosen && onReset && (
        <Button variant="outline" disabled={isBusy} onClick={onReset}>
          {t("models.reset")}
        </Button>
      )}
    </div>
  )
}
