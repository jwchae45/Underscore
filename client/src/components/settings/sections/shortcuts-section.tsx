import { useTranslation } from "react-i18next"
import { keysOf, SHORTCUT_NAMES } from "@/lib/shortcuts"
import { Rows } from "./rows"

export function ShortcutsSection() {
  const { t } = useTranslation()
  return <Rows rows={SHORTCUT_NAMES.map((name) => [t(`shortcuts.${name}`), keysOf(name)])} />
}
