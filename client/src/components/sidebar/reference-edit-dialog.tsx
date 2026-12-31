import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { Trash2, X } from "lucide-react"
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { FillIn } from "@/components/ingest/fill-in"
import { Button } from "@/components/ui/button"
import { IconButton } from "@/components/ui/icon-button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { TextArea } from "@/components/ui/text-area"
import * as api from "@/lib/api"
import { personName } from "@/lib/format"
import type { NotationCheck, ProjectReference } from "@/lib/types"

interface Props {
  reference: ProjectReference | null
  projectId: string
  paperKey: string
  pageCount: number
  onClose: () => void
  onSaved: () => Promise<void>
}

export function ReferenceEditDialog({ reference, projectId, paperKey, pageCount, onClose, onSaved }: Props) {
  const { t } = useTranslation()
  const [title, setTitle] = useState(reference?.title ?? "")
  const [authors, setAuthors] = useState(reference?.authors.map(({ name }) => personName(name)).join("\n") ?? "")
  const [year, setYear] = useState(reference?.year ? String(reference.year) : "")
  const [doi, setDoi] = useState(reference?.doi ?? "")
  /** The paper that it is linked to. */
  const [openalexId, setOpenalexId] = useState(reference?.openalex_id ?? null)
  const [notation, setNotation] = useState(reference?.page_notation ?? "")
  const [check, setCheck] = useState<NotationCheck | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    let alive = true
    api.referenceCheckNotation(notation, pageCount).then((c) => alive && setCheck(c)).catch(() => {})
    return () => {
      alive = false
    }
  }, [notation, pageCount])

  const yearValue = year.trim() ? Number(year) : null
  const yearBad = yearValue !== null && !(Number.isInteger(yearValue) && yearValue >= 1000 && yearValue <= 2200)
  const canSave = title.trim().length > 0 && (check?.ok ?? false) && !yearBad && !busy

  function parsedAuthors() {
    return authors
      .split("\n")
      .map((s) => s.trim())
      .filter(Boolean)
      .map((name, i, arr) => ({ name, position: i === 0 ? "first" : i === arr.length - 1 ? "last" : "middle" }))
  }

  async function save() {
    setBusy(true)
    setError(null)
    try {
      const shared = {
        title: title.trim(),
        authors: parsedAuthors(),
        year: yearValue,
        doi: doi.trim() || null,
        openalex_id: openalexId,
      }
      if (reference) {
        await api.referenceEdit(reference.id, shared)
        if (notation.trim() !== reference.page_notation) {
          await api.referenceSetPageNotation(reference.id, notation.trim(), pageCount)
        }
      } else {
        await api.referenceAdd({ project_id: projectId, paper_key: paperKey, page_notation: notation.trim(), ...shared })
      }
      await onSaved()
    } catch (err) {
      setError(api.errorMessage(err))
    } finally {
      setBusy(false)
    }
  }

  async function remove() {
    if (!reference) return
    setBusy(true)
    try {
      await api.referenceDelete(reference.id)
      await onSaved()
    } catch (err) {
      setError(api.errorMessage(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{reference ? t("references.editTitle") : t("references.addTitle")}</DialogTitle>
        </DialogHeader>
        <FillIn
          onFound={(found) => {
            const known = found.kind === "work" ? found.work : found.paper
            setTitle(known.title ?? "")
            setAuthors(known.authors.map((author) => personName(typeof author === "string" ? author : author.name)).join("\n"))
            setYear(known.year === null ? "" : String(known.year))
            setDoi(known.doi ?? "")
            setOpenalexId(found.kind === "work" ? found.work.openalex_id : null)
          }}
        />
        <div className="grid gap-3">
          <div className="grid gap-1.5">
            <Label htmlFor="ref-title">{t("references.fieldTitle")}</Label>
            <TextArea
              id="ref-title"
              autoFocus
              value={title}
              // A title is one line, however it was copied.
              onChange={(e) => setTitle(e.target.value.replace(/\s*\n\s*/g, " "))}
            />
          </div>
          <div className="grid gap-1.5">
            <Label htmlFor="ref-authors">{t("home.edit.fields.authors")}</Label>
            <TextArea id="ref-authors" value={authors} onChange={(e) => setAuthors(e.target.value)} className="min-h-20" />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="ref-year">{t("references.fieldYear")}</Label>
              <Input id="ref-year" value={year} onChange={(e) => setYear(e.target.value)} inputMode="numeric" aria-invalid={yearBad} />
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="ref-pages">{t("references.fieldPages")}</Label>
              <Input id="ref-pages" value={notation} onChange={(e) => setNotation(e.target.value)} placeholder={t("references.pagesPlaceholder")} aria-invalid={check ? !check.ok : false} />
            </div>
          </div>
          {yearBad && <p className="text-label text-destructive">{t("references.badYear")}</p>}
          {check && !check.ok && <p className="text-label text-destructive">{check.message ?? t("references.badNotation")}</p>}
          {check?.ok && check.display && notation.trim() && check.display !== notation.trim() && <p className="text-label text-muted-foreground">{t("references.pagesDisplay", { display: check.display })}</p>}
          <div className="grid gap-1.5">
            <Label htmlFor="ref-doi">DOI</Label>
            <Input id="ref-doi" value={doi} onChange={(e) => setDoi(e.target.value)} />
          </div>
          {openalexId && (
            <div className="flex items-center gap-1 text-label text-muted-foreground">
              {t("references.linked", { id: openalexId })}
              <IconButton size="row" label={t("references.unlink")} onClick={() => setOpenalexId(null)}>
                <X />
              </IconButton>
            </div>
          )}
          {error && <p className="text-label text-destructive">{error}</p>}
        </div>
        <DialogFooter>
          {reference && (
            <Button variant="destructive" onClick={() => void remove()} disabled={busy} className="sm:mr-auto">
              <Trash2 className="mr-1 size-icon" />
              {t("common.delete")}
            </Button>
          )}
          <Button variant="outline" onClick={onClose} disabled={busy}>{t("common.cancel")}</Button>
          <Button onClick={() => void save()} disabled={!canSave}>{t("common.save")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
