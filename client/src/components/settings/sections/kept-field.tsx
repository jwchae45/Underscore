import { useEffect, useRef, useState } from "react"
import { useTranslation } from "react-i18next"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { OfferField } from "@/components/ui/offer-field"
import { TextArea } from "@/components/ui/text-area"
import { cn } from "@/lib/utils"

interface Props {
  id: string
  label: string
  value: string
  placeholder?: string
  isLong?: boolean
  /** An empty text brings back what the app was made with. */
  hasDefault?: boolean
  /** Some of what it can be, asked for when it is entered. One that is chosen is stored. */
  offers?: () => Promise<string[]>
  onKeep: (value: string) => Promise<void>
}

/** A text that is stored with its own button, as half of it would be wrong. */
export function KeptField({ id, label, value, placeholder, isLong, hasDefault, offers, onKeep }: Props) {
  const { t } = useTranslation()
  const [typed, setTyped] = useState(value)
  const latest = useRef(value)
  latest.current = value
  useEffect(() => setTyped(value), [value])
  const [offered, setOffered] = useState<string[]>([])
  const [isTyping, setTyping] = useState(false)
  return (
    <form
      className="space-y-2"
      onSubmit={(e) => {
        e.preventDefault()
        void onKeep(typed)
      }}
    >
      <Label htmlFor={id}>{label}</Label>
      <div className={cn("flex gap-2", isLong && "flex-col")}>
        {isLong ? (
          <TextArea id={id} value={typed} onChange={(e) => setTyped(e.target.value)} spellCheck={false} className="max-h-80" />
        ) : offers ? (
          <OfferField
            id={id}
            value={typed}
            placeholder={placeholder}
            spellCheck={false}
            opensAtOnce
            offered={isTyping ? offered.filter((one) => one.toLowerCase().includes(typed.trim().toLowerCase())) : offered}
            textOf={(one) => one}
            onFocus={() => {
              setTyping(false)
              // It can still be typed where nothing answers.
              offers().then(setOffered, () => setOffered([]))
            }}
            onChange={(next) => {
              setTyping(true)
              setTyped(next)
            }}
            onChoose={(one) => {
              setTyped(one)
              void onKeep(one)
            }}
          />
        ) : (
          <Input id={id} value={typed} placeholder={placeholder} onChange={(e) => setTyped(e.target.value)} spellCheck={false} />
        )}
        <div className="flex shrink-0 justify-end gap-2">
          {hasDefault && <Button type="button" variant="outline" onClick={() => void onKeep("").then(() => setTyped(latest.current))}>{t("translator.reset")}</Button>}
          <Button type="submit" disabled={(hasDefault && !typed.trim()) || typed === value}>{t("common.save")}</Button>
        </div>
      </div>
    </form>
  )
}
