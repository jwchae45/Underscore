import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Loader2, ScanSearch } from "lucide-react"
import { Failure } from "@/components/failure"
import { FillIn } from "@/components/ingest/fill-in"
import { VenueField } from "@/components/ingest/venue-field"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { TextArea } from "@/components/ui/text-area"
import * as api from "@/lib/api"
import { personName } from "@/lib/format"
import type { FoundPaper, Project, ProjectDetails } from "@/lib/types"
import { useAppStore } from "@/stores/app-store"

/** What is typed, as text. */
interface Draft {
  title: string
  /** One name in each line, since a name can have a comma. */
  authors: string
  year: string
  venue: string
  doi: string
  arxivId: string
}

const ROWS = [["year", "venue"], ["doi", "arxivId"]] as const

const draftOf = ({ title, authors, year, venue, doi, arxiv_id }: ProjectDetails): Draft => ({
  title,
  authors: authors.map(personName).join("\n"),
  year: year === null ? "" : String(year),
  venue: venue ?? "",
  doi: doi ?? "",
  arxivId: arxiv_id ?? "",
})

type Doing = "loading" | "detecting" | "saving" | null
/** What a detection has said. */
type Answer = "found" | "nothing" | null

export function ProjectEditDialog() {
  const edited = useAppStore((s) => s.edited)
  const setEdited = useAppStore((s) => s.setEdited)
  return edited && <EditWindow key={edited.id} project={edited} onClose={() => setEdited(null)} />
}

function EditWindow({ project, onClose }: { project: Project; onClose: () => void }) {
  const { t } = useTranslation()
  const refreshProjects = useAppStore((s) => s.refreshProjects)
  const openProject = useAppStore((s) => s.openProject)
  /** What was stored or detected last. */
  const [details, setDetails] = useState<ProjectDetails | null>(null)
  const [draft, setDraft] = useState<Draft | null>(null)
  const [doing, setDoing] = useState<Doing>("loading")
  const [answer, setAnswer] = useState<Answer>(null)
  const [error, setError] = useState<unknown>(null)

  function show(read: ProjectDetails) {
    setDetails(read)
    setDraft(draftOf(read))
  }

  async function run(what: Doing, action: () => Promise<void>) {
    setDoing(what)
    setError(null)
    setAnswer(null)
    try {
      await action()
    } catch (err) {
      setError(err)
    } finally {
      setDoing(null)
    }
  }

  useEffect(() => void run("loading", async () => show(await api.projectDetails(project.id))), [project.id])

  /** An id that was typed says which paper it is. */
  function typedId(): string | null {
    if (!draft || !details) return null
    const known = draftOf(details)
    const typed = [draft.doi !== known.doi && draft.doi, draft.arxivId !== known.arxivId && draft.arxivId]
    return typed.map((id) => id && id.trim()).find(Boolean) || null
  }

  const detect = () =>
    run("detecting", async () => {
      const found = await api.projectDetect(project.id, typedId())
      if (found) show(found)
      setAnswer(found ? "found" : "nothing")
    })

  async function fill(found: FoundPaper) {
    if (found.kind === "work") {
      const known = await api.projectDetect(project.id, found.work.openalex_id)
      if (known) show(known)
    } else {
      const { title, authors, year, doi, arxiv_id } = found.paper
      setDraft((now) => now && { ...now, title: title ?? now.title, authors: authors.map(personName).join("\n"), year: year === null ? "" : String(year), doi: doi ?? "", arxivId: arxiv_id })
    }
    setAnswer("found")
  }

  const save = () =>
    run("saving", async () => {
      if (!draft || !details) return
      await api.projectEdit(project.id, {
        title: draft.title.trim(),
        authors: draft.authors
          .split("\n")
          .map((name) => name.trim())
          .filter(Boolean)
          // As it was stored, so that a name only counts as changed when it was.
          .map((name) => details.authors.find((stored) => personName(stored) === name) ?? name),
        year: draft.year.trim() ? Number(draft.year) : null,
        venue: draft.venue.trim() || null,
        doi: draft.doi.trim() || null,
        arxiv_id: draft.arxivId.trim() || null,
        openalex_id: details.openalex_id,
      })
      // The paper can have become another work, and then its tab is another one too.
      if (useAppStore.getState().project?.id === project.id) await openProject(project.id)
      else await refreshProjects()
      onClose()
    })

  return (
    <Dialog open onOpenChange={(open) => !open && doing !== "saving" && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("home.edit.title")}</DialogTitle>
        </DialogHeader>
        {draft && <FillIn onFound={fill} />}
        {draft && (
          <form
            id="project-edit"
            className="grid gap-4"
            onSubmit={(e) => {
              e.preventDefault()
              void save()
            }}
          >
            <div className="grid gap-1.5">
              <Label htmlFor="project-title">{t("home.edit.fields.title")}</Label>
              <Input id="project-title" autoFocus value={draft.title} onChange={(e) => setDraft({ ...draft, title: e.target.value })} />
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="project-authors">{t("home.edit.fields.authors")}</Label>
              <TextArea
                id="project-authors"
                value={draft.authors}
                onChange={(e) => setDraft({ ...draft, authors: e.target.value })}
                className="min-h-20"
              />
            </div>
            {ROWS.map((fields) => (
              <div key={fields[0]} className="grid grid-cols-2 gap-4">
                {fields.map((field) => (
                  <div key={field} className="grid gap-1.5">
                    <Label htmlFor={`project-${field}`}>{t(`home.edit.fields.${field}`)}</Label>
                    {field === "venue" ? (
                      <VenueField
                        id="project-venue"
                        value={draft.venue}
                        onChange={(venue, chosen) => setDraft({ ...draft, venue: chosen?.name ?? venue })}
                      />
                    ) : (
                      <Input
                        id={`project-${field}`}
                        inputMode={field === "year" ? "numeric" : undefined}
                        value={draft[field]}
                        onChange={(e) => setDraft({ ...draft, [field]: e.target.value })}
                      />
                    )}
                  </div>
                ))}
              </div>
            ))}
          </form>
        )}
        {error !== null && <Failure error={error} />}
        {answer && <p className="text-label text-muted-foreground">{t(`home.edit.${answer}`)}</p>}
        <DialogFooter>
          <Button
            variant="outline"
            className="sm:mr-auto"
            title={t("home.edit.detectHint")}
            disabled={!draft || doing !== null}
            onClick={() => void detect()}
          >
            {doing === "detecting" ? <Loader2 className="animate-spin" /> : <ScanSearch />}
            {t("home.edit.detect")}
          </Button>
          <Button variant="outline" disabled={doing === "saving"} onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form="project-edit" disabled={!draft?.title.trim() || doing !== null}>
            {t("common.save")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
