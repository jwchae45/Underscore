import { useState } from "react"
import { useTranslation } from "react-i18next"
import { FilePen, Loader2 } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import * as api from "@/lib/api"
import { isWorkId } from "@/lib/format"
import { ReferencesIcon } from "@/lib/icons"
import { useAppStore } from "@/stores/app-store"
import { useReaderStore } from "@/stores/reader-store"
import { EmptyWidget } from "./widget-frame"

type Asking = { kind: "idle" } | { kind: "asking" } | { kind: "nothing" } | { kind: "failed"; error: unknown }

/** For a PDF without citation links: the list that OpenAlex has of the paper, if it is known which paper it is. */
export function MissingReferences({ projectId, paperKey }: { projectId: string; paperKey: string }) {
  const { t } = useTranslation()
  const reload = useReaderStore((s) => s.reloadReferences)
  const project = useAppStore((s) => s.project)
  const setEdited = useAppStore((s) => s.setEdited)
  const [state, setState] = useState<Asking>({ kind: "idle" })

  async function ask() {
    setState({ kind: "asking" })
    try {
      const found = await api.referencesFromOpenalex(projectId, paperKey)
      await reload()
      setState({ kind: found.length > 0 ? "idle" : "nothing" })
    } catch (error) {
      setState({ kind: "failed", error })
    }
  }

  return (
    <>
      <EmptyWidget>{t("references.noList")}</EmptyWidget>
      {isWorkId(paperKey) ? (
        <div className="space-y-2 px-4 pt-1">
          <Button variant="outline" disabled={state.kind === "asking"} onClick={() => void ask()}>
            {state.kind === "asking" ? <Loader2 className="animate-spin" /> : <ReferencesIcon />}
            {t("references.fromOpenalex")}
          </Button>
          {state.kind === "nothing" && <p className="text-label text-muted-foreground">{t("references.openalexHasNone")}</p>}
          {state.kind === "failed" && <Failure error={state.error} className="text-label" />}
        </div>
      ) : (
        <>
          <EmptyWidget>{t("references.unknownPaper")}</EmptyWidget>
          {project?.root_paper_key === paperKey && (
            <Button variant="outline" className="mx-4 mt-1" onClick={() => setEdited(project)}>
              <FilePen />
              {t("home.edit.open")}
            </Button>
          )}
        </>
      )}
    </>
  )
}
