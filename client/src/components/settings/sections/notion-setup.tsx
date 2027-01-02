import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { openUrl } from "@tauri-apps/plugin-opener"
import { Loader2, Plus } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Dropdown } from "@/components/ui/dropdown"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import * as api from "@/lib/api"
import { BrowserIcon } from "@/lib/icons"
import type { NotionField, NotionPage, Workspace } from "@/lib/types"

const TOKENS_PAGE = "https://www.notion.so/developers/tokens"
/** Names of columns in a database of the user, so they are the same in every language of the app. */
const COLUMNS: Record<NotionField, string> = {
  status: "Status",
  title: "Title",
  url: "URL",
  file: "File",
  tags: "Tags",
  venue: "Venue",
  year: "Year",
  authors: "Author(s)",
}
const FIELDS = Object.keys(COLUMNS) as NotionField[]
/** Without them there is no paper in a row. */
const NEEDED: NotionField[] = ["title", "file"]

interface Props {
  workspaces: Workspace[]
  /** Papers are in another database already, some perhaps only there. */
  hasDatabase: boolean
  onDone: () => void
}

/** From a token to a database on an empty page. */
export function NotionSetup({ workspaces, hasDatabase, onDone }: Props) {
  const { t } = useTranslation()
  const [known, setKnown] = useState(workspaces)
  const [workspace, setWorkspace] = useState<Workspace | null>(workspaces[0] ?? null)
  const [token, setToken] = useState("")
  const [pages, setPages] = useState<NotionPage[] | null>(null)
  /** Null for one that the app makes. */
  const [page, setPage] = useState<NotionPage | null>(null)
  const [isEmpty, setEmpty] = useState<boolean | null>(null)
  const [name, setName] = useState("Underscore")
  const [columns, setColumns] = useState<Partial<Record<NotionField, string>>>(COLUMNS)
  const [isBusy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>(null)

  async function attempt(action: () => Promise<void>) {
    setBusy(true)
    setError(null)
    try {
      await action()
    } catch (err) {
      setError(err)
    } finally {
      setBusy(false)
    }
  }

  const readPages = (of: Workspace) => attempt(async () => setPages(await api.notionPages(of.id, "")))
  useEffect(() => {
    setPages(null)
    setPage(null)
    if (workspace) void readPages(workspace)
  }, [workspace])

  const choosePage = (chosen: NotionPage) => {
    setPage(chosen)
    setEmpty(null)
    void attempt(async () => setEmpty(await api.notionIsPageEmpty(workspace!.id, chosen.id)))
  }

  const names = Object.values(columns).map((column) => column.trim())
  const areNamesGood = names.every(Boolean) && new Set(names).size === names.length

  return (
    <div className="space-y-5 rounded-md border p-4">
      <form
        className="space-y-2"
        onSubmit={(e) => {
          e.preventDefault()
          void attempt(async () => {
            const added = await api.notionAddWorkspace(token)
            setToken("")
            setKnown([...known.filter(({ id }) => id !== added.id), added])
            setWorkspace(added)
          })
        }}
      >
        <div className="flex items-center justify-between">
          <Label htmlFor="notion-token">{t("notion.token")}</Label>
          <Button type="button" variant="ghost" size="sm" onClick={() => void openUrl(TOKENS_PAGE).catch(setError)}>
            <BrowserIcon />
            {t("notion.makeToken")}
          </Button>
        </div>
        <div className="flex gap-2">
          <Input id="notion-token" type="password" autoComplete="off" value={token} onChange={(e) => setToken(e.target.value)} disabled={isBusy} />
          <Button type="submit" disabled={isBusy || !token.trim()}>
            {t("notion.connect")}
          </Button>
        </div>
      </form>
      {workspace && (
        <div className="grid grid-cols-2 gap-4">
          <div className="space-y-2">
            <Label>{t("notion.workspace")}</Label>
            {/* The open menu adds to what stands beside its button. */}
            <div>
              <Dropdown
                label={t("notion.workspace")}
                className="h-target w-full justify-between"
                sections={[known.map((one) => ({ label: one.name, isChosen: one.id === workspace.id, run: () => setWorkspace(one) }))]}
              >
                {workspace.name}
              </Dropdown>
            </div>
          </div>
          <div className="space-y-2">
            <Label>{t("notion.page")}</Label>
            <div>
              <Dropdown
                label={t("notion.page")}
                className="h-target w-full justify-between"
                onOpen={() => void readPages(workspace)}
                sections={[
                  [{ label: t("notion.newPage"), icon: Plus, isChosen: page === null, run: () => setPage(null) }],
                  (pages ?? []).map((one) => ({ label: one.title || t("notion.untitled"), isChosen: one.id === page?.id, run: () => choosePage(one) })),
                  pages === null && isBusy ? [{ label: t("common.loading"), isDisabled: true, run: () => {} }] : [],
                ]}
              >
                {page ? page.title || t("notion.untitled") : t("notion.newPage")}
              </Dropdown>
            </div>
          </div>
        </div>
      )}
      {page && isEmpty === false && (
        <div className="flex items-center gap-3">
          <p className="flex-1 text-destructive">{t("notion.notEmpty")}</p>
          <Button variant="outline" size="sm" disabled={isBusy} onClick={() => choosePage(page)}>
            {t("notion.checkAgain")}
          </Button>
        </div>
      )}
      {workspace && (page === null || isEmpty) && (
        <>
          <div className="space-y-2">
            <Label htmlFor="notion-name">{t("notion.name")}</Label>
            <Input id="notion-name" value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="space-y-2">
            <Label>{t("notion.columns")}</Label>
            <div className="divide-y rounded-md border">
              {FIELDS.map((field) => {
                const label = t(`notion.fields.${field}`)
                const isOn = columns[field] !== undefined
                return (
                  <div key={field} className="flex items-center gap-3 px-3 py-1.5">
                    <Checkbox
                      label={label}
                      checked={isOn}
                      disabled={NEEDED.includes(field)}
                      onChange={() => {
                        const { [field]: _, ...others } = columns
                        setColumns(isOn ? others : { ...columns, [field]: COLUMNS[field] })
                      }}
                    />
                    <span className="w-32 shrink-0">{label}</span>
                    <Input aria-label={label} value={columns[field] ?? ""} disabled={!isOn} onChange={(e) => setColumns({ ...columns, [field]: e.target.value })} />
                  </div>
                )
              })}
            </div>
          </div>
          <Button disabled={isBusy || !name.trim() || !areNamesGood} onClick={() => void attempt(async () => {
            await api.notionConnect(workspace.id, page?.id ?? null, name.trim(), columns)
            onDone()
          })}>
            {t("notion.make")}
          </Button>
        </>
      )}
      {isBusy && <Loader2 className="size-icon animate-spin text-muted-foreground" />}
      {error !== null &&
        // The columns are looked at above, so this is the only thing left that the core refuses.
        (hasDatabase && api.errorCode(error) === "invalid_input" ? (
          <p className="text-destructive">{t("notion.onlyInOther")}</p>
        ) : (
          <Failure error={error} keySection="storage" />
        ))}
    </div>
  )
}
