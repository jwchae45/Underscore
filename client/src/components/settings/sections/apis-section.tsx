import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { ChevronRight, Pencil, Trash2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { IconButton } from "@/components/ui/icon-button"
import * as api from "@/lib/api"
import { asksNewApi, isBuiltIn, kindsToAdd, withBuiltIn } from "@/lib/apis"
import type { Api, ApiKind } from "@/lib/types"
import { cn } from "@/lib/utils"
import { useAppDialog } from "@/stores/app-dialog-store"
import { useAppStore } from "@/stores/app-store"
import { ApiForm } from "./api-form"
import { ApiUses, OpenAlexUse, SemanticScholarUse } from "./api-use"
import { ReadyMark } from "./ready-mark"
import { AddButton } from "./task-table"

const COLUMNS = 4

export type BaseUrls = Partial<Record<ApiKind, string | null>>

/** All services that the app asks, with their keys. */
export function ApisSection() {
  const { t } = useTranslation()
  const appDialog = useAppDialog()
  const apis = useAppStore((s) => s.apis)
  const refreshApis = useAppStore((s) => s.refreshApis)
  const [baseUrls, setBaseUrls] = useState<BaseUrls>({})
  useEffect(() => void api.apiBaseUrls().then(setBaseUrls, () => {}), [apis])
  /** The id of the one that is changed, or a new one. */
  const [open, setOpen] = useState<string | null>(null)
  /** The id of the one whose use is shown. */
  const [shown, setShown] = useState<string | null>(null)
  const part = useAppStore((s) => s.settingsPart)
  const [error, setError] = useState<unknown>(null)
  useEffect(() => void refreshApis().catch(setError), [refreshApis])
  useEffect(() => {
    const asked = asksNewApi(part)
    if (!asked) return
    // One that is there has a key that was refused.
    const stored = useAppStore.getState().apis.find(({ kind }) => kind === asked.kind)
    setOpen(stored?.id ?? (asked.kind && isBuiltIn(asked.kind) ? asked.kind : "new"))
  }, [part])
  const turn = (id: string) => {
    setShown(null)
    setOpen(open === id ? null : id)
  }
  const show = (id: string) => {
    setOpen(null)
    setShown(shown === id ? null : id)
  }

  async function remove({ id, kind, name }: Api) {
    const isSure = await appDialog.confirm({ title: t(isBuiltIn(kind) ? "apis.removeKey" : "apis.remove"), message: name, confirmLabel: t("common.delete"), variant: "destructive" })
    if (!isSure) return
    setError(null)
    try {
      await api.apiRemove(id)
      await refreshApis()
    } catch (err) {
      setError(err)
    }
  }

  return (
    <div className="space-y-2">
      <table className="w-full table-fixed border-separate border-spacing-0 rounded-md border text-body">
        <colgroup>
          <col className="w-[30%]" />
          <col />
          <col />
          <col className="w-24" />
        </colgroup>
        <thead className="text-left text-label text-muted-foreground">
          <tr className="[&>th]:border-b [&>th]:px-4 [&>th]:py-2 [&>th]:font-normal">
            <th>Name</th>
            <th>Model</th>
            <th>Base URL</th>
            <th />
          </tr>
        </thead>
        <tbody className="[&>tr:not(:last-child)>td]:border-b">
          {withBuiltIn(apis).map((one) => (
            <ApiRows key={one.id} api={one} isStored={apis.includes(one)} baseUrls={baseUrls} isOpen={open === one.id} isShown={shown === one.id} onTurn={() => turn(one.id)} onShow={() => show(one.id)} onRemove={() => void remove(one)} />
          ))}
          {open === "new" && (
            <tr>
              <td colSpan={COLUMNS}>
                <ApiForm wanted={asksNewApi(part)?.kind} baseUrls={baseUrls} onEnd={() => setOpen(null)} />
              </td>
            </tr>
          )}
          {kindsToAdd(apis).length > 0 && (
            <tr>
              <td colSpan={COLUMNS} className="px-2 py-1.5">
                <AddButton label={t("apis.add")} isOpen={open === "new"} onClick={() => turn("new")} />
              </td>
            </tr>
          )}
        </tbody>
      </table>
      {error !== null && <Failure error={error} className="text-body" />}
    </div>
  )
}

interface RowProps {
  api: Api
  /** One that the app always asks can be without a key. */
  isStored: boolean
  baseUrls: BaseUrls
  isOpen: boolean
  isShown: boolean
  onTurn: () => void
  onShow: () => void
  onRemove: () => void
}

function ApiRows({ api: one, isStored, baseUrls, isOpen, isShown, onTurn, onShow, onRemove }: RowProps) {
  const { t } = useTranslation()
  const baseUrl = one.base_url ?? baseUrls[one.kind] ?? undefined
  return (
    <>
      <tr
        onClick={(e) => {
          // The buttons of the row do something else.
          if (!(e.target as Element).closest("button")) onShow()
        }}
        className={cn("cursor-pointer hover:[&>td]:bg-muted/50 [&>td]:px-4 [&>td]:py-2", (isOpen || isShown) && "[&>td]:bg-muted/50")}
      >
        <td className="pl-2!">
          <div className="flex items-center gap-2">
            <button
              type="button"
              aria-label={one.name}
              aria-expanded={isShown}
              onClick={onShow}
              className="shrink-0 rounded-md p-1 text-muted-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              <ChevronRight className={cn("size-4 transition-transform", isShown && "rotate-90")} />
            </button>
            <span className={cn("truncate font-medium", !isStored && "opacity-50")} title={one.name}>
              {one.name}
            </span>
            {one.has_key && <ReadyMark label={t("translator.connected")} />}
          </div>
        </td>
        <td className="truncate" title={one.model ?? undefined}>
          {one.model}
        </td>
        <td className="truncate text-muted-foreground" title={baseUrl}>
          <span className={cn(!isStored && "opacity-50")}>{baseUrl}</span>
        </td>
        <td className="px-2!">
          <div className="flex justify-end">
            <IconButton size="row" label={t("common.edit")} aria-expanded={isOpen} onClick={onTurn}>
              <Pencil />
            </IconButton>
            <IconButton size="row" isDestructive label={t("common.delete")} onClick={onRemove} className={cn(!isStored && "invisible")}>
              <Trash2 />
            </IconButton>
          </div>
        </td>
      </tr>
      {isOpen && (
        <tr>
          <td colSpan={COLUMNS}>
            <ApiForm stored={isStored ? one : undefined} wanted={one.kind} baseUrls={baseUrls} onEnd={onTurn} />
          </td>
        </tr>
      )}
      {isShown && (
        <tr>
          <td colSpan={COLUMNS} className="bg-muted/50 p-4 [&_dl]:bg-background">
            {one.kind === "openalex" ? <OpenAlexUse /> : one.kind === "semantic_scholar" ? <SemanticScholarUse /> : <ApiUses api={one} />}
          </td>
        </tr>
      )}
    </>
  )
}
