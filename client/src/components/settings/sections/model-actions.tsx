import { useTranslation } from "react-i18next"
import { Trash2, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import type { Presence } from "@/lib/types"

interface Props {
  state: Presence["state"]
  isDisabled?: boolean
  onFetch: () => void
  onStop: () => void
  onRemove: () => void
}

/** Brings a model onto this computer, or takes it away, at the end of its row. */
export function ModelActions({ state, isDisabled, onFetch, onStop, onRemove }: Props) {
  const { t } = useTranslation()
  if (state === "fetching") {
    return (
      <IconButton size="row" label={t("scans.stop")} onClick={onStop}>
        <X />
      </IconButton>
    )
  }
  if (state === "ready") {
    return (
      <IconButton size="row" isDestructive label={t("translator.remove")} disabled={isDisabled} onClick={onRemove}>
        <Trash2 />
      </IconButton>
    )
  }
  return (
    <Button variant="outline" size="sm" disabled={isDisabled} onClick={onFetch}>
      {t("translator.download")}
    </Button>
  )
}
