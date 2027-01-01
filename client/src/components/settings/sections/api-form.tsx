import { useEffect, useId, useRef, useState, type ReactNode } from "react"
import { useTranslation } from "react-i18next"
import { ChevronDown, Loader2 } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Dropdown } from "@/components/ui/dropdown"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { OfferField } from "@/components/ui/offer-field"
import * as api from "@/lib/api"
import { hasAddress, keysOf, kindsToAdd, LANGUAGE_MODELS, nameOfKind } from "@/lib/apis"
import type { Api, ApiKeys, ApiKind } from "@/lib/types"
import { isImeComposing } from "@/lib/keyboard"
import { useAppStore } from "@/stores/app-store"

/** Where Ollama and LM Studio answer unless they are told otherwise. */
const USUAL_SERVERS = ["http://localhost:11434/v1", "http://localhost:1234/v1"]
const KEY_LABELS: Record<keyof ApiKeys, string> = { key: "API Key", id: "Client ID", secret: "Client Secret" }

interface Props {
  /** Left out for a new one. */
  stored?: Api
  /** What else there is to know about it. */
  children?: ReactNode
  onEnd: () => void
}

/** Everything about one API. It is stored as a whole. */
export function ApiForm({ stored, children, onEnd }: Props) {
  const { t } = useTranslation()
  const id = useId()
  const apis = useAppStore((s) => s.apis)
  const refreshApis = useAppStore((s) => s.refreshApis)
  const keyStored = useAppStore((s) => s.keyStored)
  const kinds = kindsToAdd(apis)
  const [kind, setKind] = useState<ApiKind>(stored?.kind ?? kinds[0])
  const [name, setName] = useState(stored?.name ?? "")
  const [address, setAddress] = useState(stored?.base_url ?? "")
  const [model, setModel] = useState(stored?.model ?? "")
  const [keys, setKeys] = useState<ApiKeys>({})
  const [models, setModels] = useState<string[]>([])
  /** What the models were last asked with. */
  const asked = useRef<string | null>(null)
  const [isNarrowed, setNarrowed] = useState(false)
  const [isLooking, setLooking] = useState(false)
  const [isBusy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  const hasModel = LANGUAGE_MODELS.includes(kind)
  const needsKey = kind !== "openai_compatible" && !stored?.has_key
  const typedKey = keys.key?.trim() || null
  const isWhole =
    (!hasModel || model.trim() !== "") &&
    (kind !== "openai_compatible" || address.trim() !== "") &&
    (!needsKey || keysOf(kind).every((key) => keys[key]?.trim()))
  const canAskModels = kind === "openai_compatible" ? address.trim() !== "" : typedKey !== null || Boolean(stored?.has_key)

  function choose(next: ApiKind) {
    setKind(next)
    setAddress("")
    setModel("")
    setKeys({})
    setModels([])
    asked.current = null
    setLooking(false)
    setError(null)
  }

  async function look() {
    const asking = JSON.stringify([kind, address.trim(), typedKey])
    if (!hasModel || !canAskModels || asked.current === asking) return
    asked.current = asking
    setLooking(true)
    setModels([])
    try {
      const found = await api.apiModels(kind, hasAddress(kind) ? address.trim() : null, typedKey, stored?.id ?? null)
      if (asked.current !== asking) return
      setModels(found)
      setError(null)
    } catch (err) {
      if (asked.current !== asking) return
      // The name of a model can still be typed, and the next time it may answer.
      asked.current = null
      setError(err)
    }
    setLooking(false)
  }

  async function store() {
    setBusy(true)
    setError(null)
    try {
      const typed = Object.fromEntries(Object.entries(keys).filter(([, key]) => key?.trim())) as ApiKeys
      const draft = {
        id: stored?.id ?? null,
        kind,
        name: name.trim() || nameOfKind(kind),
        base_url: hasAddress(kind) ? address.trim() : null,
        model: hasModel ? model.trim() : null,
      }
      await api.apiPut(draft, typed)
      await refreshApis()
      // Papers that were added without a key are looked up now.
      if (kind === "openalex" || kind === "semantic_scholar") void keyStored()
      onEnd()
    } catch (err) {
      setError(err)
      setBusy(false)
    }
  }

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const isListOpen = document.querySelector("[role=option], [role=menu], [role=alertdialog]") !== null
      if (e.key !== "Escape" || isListOpen || isImeComposing(e)) return
      // The settings around it would close too, with all that is typed.
      e.stopImmediatePropagation()
      onEnd()
    }
    window.addEventListener("keydown", onKeyDown, true)
    return () => window.removeEventListener("keydown", onKeyDown, true)
  }, [onEnd])

  const typedModel = model.trim().toLowerCase()
  return (
    <form
      className="space-y-4 bg-muted/50 p-4 [&_input]:bg-background"
      onSubmit={(e) => {
        e.preventDefault()
        if (isWhole && !isBusy) void store()
      }}
    >
      <div className="grid grid-cols-2 gap-4">
        {!stored && (
          <Field label={t("apis.kind")}>
            <Dropdown
              label={t("apis.kind")}
              className="h-target w-full justify-between"
              sections={[kinds.map((one) => ({ label: nameOfKind(one), isChosen: one === kind, run: () => choose(one) }))]}
            >
              {nameOfKind(kind)}
            </Dropdown>
          </Field>
        )}
        {hasModel && (
          <Field label={t("apis.name")} id={`${id}-name`}>
            <Input id={`${id}-name`} value={name} onChange={(e) => setName(e.target.value)} spellCheck={false} />
          </Field>
        )}
        {hasAddress(kind) && (
          <Field label="Base URL" id={`${id}-url`} isWide>
            <OfferField
              id={`${id}-url`}
              value={address}
              onChange={setAddress}
              offered={kind === "openai_compatible" ? USUAL_SERVERS.filter((one) => one.includes(address.trim())) : []}
              textOf={(one) => one}
              onChoose={setAddress}
              onBlur={() => void look()}
              opensAtOnce
              spellCheck={false}
            />
          </Field>
        )}
        {keysOf(kind).map((key) => (
          <Field key={key} label={KEY_LABELS[key]} id={`${id}-${key}`} isWide={key === "key"}>
            <Input
              id={`${id}-${key}`}
              type="password"
              autoComplete="off"
              value={keys[key] ?? ""}
              placeholder={stored?.has_key ? "••••••••••••" : undefined}
              onChange={(e) => setKeys({ ...keys, [key]: e.target.value })}
              onBlur={() => void look()}
            />
          </Field>
        ))}
        {hasModel && (
          <Field label="Model" id={`${id}-model`} isWide>
            <span className="relative block">
              <OfferField
                id={`${id}-model`}
                value={model}
                disabled={!canAskModels}
                onFocus={() => {
                  setNarrowed(false)
                  void look()
                }}
                onChange={(next) => {
                  setNarrowed(true)
                  setModel(next)
                }}
                offered={isNarrowed ? models.filter((one) => one.toLowerCase().includes(typedModel)) : models}
                textOf={(one) => one}
                onChoose={(next) => {
                  setNarrowed(false)
                  setModel(next)
                }}
                opensAtOnce
                spellCheck={false}
                className="pr-10"
              />
              <span className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-muted-foreground">
                {isLooking ? <Loader2 className="size-5 animate-spin" /> : <ChevronDown className="size-4" />}
              </span>
            </span>
          </Field>
        )}
      </div>
      {children}
      {error !== null && <p className="break-words text-body text-destructive">{api.errorMessage(error)}</p>}
      <div className="flex justify-end gap-2">
        <Button type="button" variant="outline" onClick={onEnd}>
          {t("common.cancel")}
        </Button>
        <Button type="submit" disabled={!isWhole || isBusy}>
          {isBusy && <Loader2 className="animate-spin" />}
          {t(stored ? "common.save" : "apis.put")}
        </Button>
      </div>
    </form>
  )
}

interface FieldProps {
  label: string
  id?: string
  isWide?: boolean
  children: ReactNode
}

function Field({ label, id, isWide, children }: FieldProps) {
  return (
    <div className={isWide ? "col-span-2 space-y-1.5" : "space-y-1.5"}>
      <Label htmlFor={id}>{label}</Label>
      {children}
    </div>
  )
}
