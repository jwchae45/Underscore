import { useRef } from "react"
import { useTranslation } from "react-i18next"
import { OfferField } from "@/components/ui/offer-field"
import { TextArea } from "@/components/ui/text-area"
import { useOffers } from "@/hooks/use-offers"
import * as api from "@/lib/api"
import { isImeComposing } from "@/lib/keyboard"
import type { CalledWork } from "@/lib/types"

interface Props {
  id?: string
  value: string
  /** Whether papers are offered whose title begins like it. */
  isTitle: boolean
  autoFocus?: boolean
  disabled: boolean
  onChange: (value: string) => void
  onChoose: (work: CalledWork) => void
}

/** The title of a paper, or the addresses of some with one on each line. `Enter` sends the form that it stands in. */
export function PaperField({ value, isTitle, onChoose, ...field }: Props) {
  const { t } = useTranslation()
  const highlighted = useRef<CalledWork | undefined>(undefined)
  const offered = useOffers(isTitle ? value : "", api.worksTitledSo)
  return (
    <OfferField
      {...field}
      value={value}
      offered={offered}
      textOf={({ title }) => title}
      detailOf={({ authors }) => authors}
      onChoose={onChoose}
      onHighlight={(work) => {
        highlighted.current = work
      }}
      field={<TextArea />}
      placeholder={t("ingest.field")}
      aria-label={t("ingest.field")}
      onKeyDown={(e) => {
        if (e.key !== "Enter" || e.shiftKey || isImeComposing(e) || highlighted.current) return
        e.preventDefault()
        e.currentTarget.form?.requestSubmit()
      }}
    />
  )
}
