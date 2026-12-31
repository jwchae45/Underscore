import { useState } from "react"
import { useTranslation } from "react-i18next"
import { OfferField } from "@/components/ui/offer-field"
import { useOffers } from "@/hooks/use-offers"
import * as api from "@/lib/api"
import type { FoundVenue } from "@/lib/types"

const label = ({ short, name }: FoundVenue) => short ?? name ?? ""

interface Props {
  id?: string
  value: string
  /** The venue is null until one of the offered is chosen. */
  onChange: (value: string, venue: FoundVenue | null) => void
}

/** A conference or journal by its short or whole name. */
export function VenueField({ id, value, onChange }: Props) {
  const { t } = useTranslation()
  const [typed, setTyped] = useState("")
  const offered = useOffers(typed, api.venuesCalled)
  return (
    <OfferField
      id={id}
      value={value}
      onChange={(next) => {
        onChange(next, null)
        setTyped(next)
      }}
      offered={offered}
      textOf={label}
      detailOf={({ short, name }) => (short ? name : null)}
      onChoose={(venue) => onChange(label(venue), venue)}
      // With an id its name is written beside it.
      placeholder={id ? undefined : t("ingest.fields.venue")}
      aria-label={id ? undefined : t("ingest.fields.venue")}
      popupClassName="w-96"
    />
  )
}
