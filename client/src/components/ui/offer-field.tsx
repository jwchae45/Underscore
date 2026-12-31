import type { ComponentProps, ReactElement } from "react"
import { Autocomplete } from "@base-ui/react/autocomplete"
import { Input } from "@/components/ui/input"
import { cn } from "@/lib/utils"

interface Props<Offer> extends Omit<ComponentProps<typeof Autocomplete.Input>, "value" | "onChange" | "render"> {
  value: string
  onChange: (value: string) => void
  offered: Offer[]
  textOf: (offer: Offer) => string
  detailOf?: (offer: Offer) => string | null
  onChoose: (offer: Offer) => void
  /** The one that `Enter` would choose. */
  onHighlight?: (offer: Offer | undefined) => void
  /** Offers something as soon as it is entered. */
  opensAtOnce?: boolean
  field?: ReactElement
  popupClassName?: string
}

/** A field where anything can be typed, with some of what it can be below it. */
export function OfferField<Offer>({
  value,
  onChange,
  offered,
  textOf,
  detailOf,
  onChoose,
  onHighlight,
  opensAtOnce = false,
  field = <Input />,
  popupClassName,
  ...input
}: Props<Offer>) {
  return (
    <Autocomplete.Root
      mode="none"
      items={offered}
      itemToStringValue={textOf}
      value={value}
      openOnInputClick={opensAtOnce}
      onValueChange={(next, { reason }) => reason !== "item-press" && onChange(next)}
      onItemHighlighted={onHighlight}
    >
      <Autocomplete.Input render={field} {...input} />
      <Autocomplete.Portal>
        <Autocomplete.Positioner data-overlay side="bottom" align="start" sideOffset={4} className="z-50">
          <Autocomplete.Popup
            className={cn(
              "thin-scroll max-h-72 w-(--anchor-width) max-w-(--available-width) overflow-y-auto rounded-xl border bg-popover p-1.5 text-body text-popover-foreground shadow-lg outline-none data-empty:hidden",
              popupClassName,
            )}
          >
            <Autocomplete.List>
              {(offer: Offer, i: number) => {
                const detail = detailOf?.(offer)
                return (
                  <Autocomplete.Item
                    key={i}
                    value={offer}
                    onClick={() => onChoose(offer)}
                    className="flex min-h-row-target cursor-default flex-col justify-center rounded-md px-2.5 py-1 outline-none data-highlighted:bg-accent"
                  >
                    <span className={cn("break-words", detailOf && "font-medium")}>{textOf(offer)}</span>
                    {detail && <span className="truncate text-label text-muted-foreground">{detail}</span>}
                  </Autocomplete.Item>
                )
              }}
            </Autocomplete.List>
          </Autocomplete.Popup>
        </Autocomplete.Positioner>
      </Autocomplete.Portal>
    </Autocomplete.Root>
  )
}
