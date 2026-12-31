import { useTranslation } from "react-i18next"
import { Check, CircleAlert, FileText, Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { fileName, pickPdf } from "@/lib/pdf-files"
import { useAddingStore, type Adding } from "@/stores/adding-store"

function nameOf({ wanted, work, title }: Adding): string {
  if (work) return work.title ?? work.openalex_id
  if (title) return title
  if (wanted.kind === "address") return wanted.address
  return wanted.kind === "file" ? fileName(wanted.path) : wanted.work.openalex_id
}

function StateIcon({ state }: Pick<Adding, "state">) {
  if (state === "working") return <Loader2 className="size-icon animate-spin" />
  if (state === "done") return <Check className="size-icon" />
  if (state === "failed") return <CircleAlert className="size-icon text-destructive" />
  return <span className="block size-icon" />
}

/** The papers that are added together, and what became of each. */
export function AddingList({ onOpen }: { onOpen: (projectId: string) => void }) {
  const { t } = useTranslation()
  const adding = useAddingStore((s) => s.adding)
  const addWithPdf = useAddingStore((s) => s.addWithPdf)
  if (adding.length === 0) return null

  async function choosePdf({ id, work }: Adding) {
    const path = await pickPdf()
    if (path && work) addWithPdf(id, work, path)
  }

  return (
    <section aria-label={t("ingest.several")} className="flex min-h-0 min-w-0 flex-col gap-2">
      <p role="status" className="text-label tabular-nums text-muted-foreground">
        {t("ingest.added", { done: adding.filter(({ state }) => state === "done").length, all: adding.length })}
      </p>
      <ul className="thin-scroll max-h-[40vh] divide-y overflow-y-auto rounded-lg border">
        {adding.map((one) => (
          <li key={one.id} className="flex min-h-target items-center gap-3 px-4 py-2" data-state={one.state}>
            <span className="shrink-0">
              <StateIcon state={one.state} />
            </span>
            <div className="min-w-0 flex-1">
              <p className={one.state === "waiting" ? "truncate text-muted-foreground" : "truncate"}>{nameOf(one)}</p>
              {one.state === "failed" && <Failure error={one.error} className="text-label" />}
            </div>
            {one.state === "failed" && one.work && (
              <Button variant="outline" size="sm" onClick={() => void choosePdf(one)}>
                <FileText />
                {t("fetch.openOwn")}
              </Button>
            )}
            {one.projectId && (
              <Button variant="outline" size="sm" onClick={() => onOpen(one.projectId!)}>
                {t("ingest.openProject")}
              </Button>
            )}
          </li>
        ))}
      </ul>
    </section>
  )
}
