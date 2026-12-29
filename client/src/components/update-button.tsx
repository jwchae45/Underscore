import { useTranslation } from "react-i18next"
import { UpdateIcon } from "@/lib/icons"
import { IconButton } from "@/components/ui/icon-button"
import { isPending, useAddingStore } from "@/stores/adding-store"
import { useUpdateStore } from "@/stores/update-store"

/** Only there once a new version can be started. */
export function UpdateButton() {
  const { t } = useTranslation()
  const update = useUpdateStore((s) => s.update)
  const install = useUpdateStore((s) => s.install)
  const isAdding = useAddingStore((s) => s.adding.some(isPending))
  if (update.kind !== "ready") return null
  return (
    <IconButton label={t("update.restart", { version: update.version })} disabled={isAdding} onClick={() => void install()}>
      <UpdateIcon />
    </IconButton>
  )
}
