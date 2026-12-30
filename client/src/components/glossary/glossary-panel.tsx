import { useEffect, useState } from "react"
import { useTranslation } from "react-i18next"
import { open, save } from "@tauri-apps/plugin-dialog"
import { FilePlus, FileSymlink, FileText, Plus, Unlink } from "lucide-react"
import { Failure } from "@/components/failure"
import { Button } from "@/components/ui/button"
import { Dropdown } from "@/components/ui/dropdown"
import { Input } from "@/components/ui/input"
import * as api from "@/lib/api"
import { fileName } from "@/lib/pdf-files"
import type { VocabularyConflict } from "@/lib/types"
import { allTerms, isSought, useGlossaryStore } from "@/stores/glossary-store"
import { TermList } from "./term-list"
import { WordConflictsDialog } from "./word-conflicts-dialog"
import { WordDialog } from "./word-dialog"

const TEXT_ONLY = [{ name: "Text", extensions: ["txt"] }]

/** Every term that translations know, and the file that those of the user are kept in. */
export function GlossaryPanel() {
  const { t } = useTranslation()
  const { vocabulary, listed, error, read, run, put } = useGlossaryStore()
  const [sought, setSought] = useState("")
  const [isAdding, setAdding] = useState(false)
  const [taken, setTaken] = useState<{ path: string; conflicts: VocabularyConflict[] } | null>(null)
  const { link } = vocabulary
  const name = link && fileName(link.path)
  useEffect(() => void read(), [read])

  async function exportTo() {
    const path = await save({ defaultPath: "glossary.txt", filters: TEXT_ONLY })
    if (path) return api.vocabularyLink(path)
  }

  async function takeFrom(path: string | null) {
    if (!path) return
    const conflicts = await api.vocabularyConflicts(path)
    if (conflicts.length === 0) return api.vocabularyTake(path, [])
    setTaken({ path, conflicts })
  }

  const terms = allTerms(vocabulary, listed).filter((word) => isSought(word, sought))
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-2">
        <Input type="search" value={sought} onChange={(e) => setSought(e.target.value)} aria-label={t("glossary.seek")} placeholder={t("glossary.seek")} />
        <Button variant="outline" className="shrink-0" onClick={() => setAdding(true)}>
          <Plus />
          {t("glossary.add")}
        </Button>
        <Dropdown
          label={t("glossary.file")}
          hasNoArrow
          className="h-target text-muted-foreground [&_svg]:size-icon"
          sections={[
            [
              { label: t("glossary.export"), icon: FileSymlink, run: () => run(exportTo) },
              { label: t("glossary.take"), icon: FilePlus, run: () => run(async () => takeFrom(await open({ multiple: false, filters: TEXT_ONLY }))) },
            ],
            link ? [{ label: t("glossary.unlink"), icon: Unlink, run: () => run(api.vocabularyUnlink) }] : [],
          ]}
        >
          <FileText />
        </Dropdown>
      </div>
      {error !== null && <Failure error={error} />}
      {link?.state === "same" && <p className="break-words text-label text-muted-foreground">{t("glossary.linked", { name })}</p>}
      {link && link.state !== "same" && (
        <div className="grid gap-2 text-body">
          <p className="break-words">{t(`glossary.${link.state}`, { name })}</p>
          <div className="flex flex-wrap gap-2">
            {link.state === "differs" && (
              <Button variant="outline" onClick={() => void run(() => takeFrom(link.path))}>{t("glossary.takeLinked")}</Button>
            )}
            <Button variant="outline" onClick={() => void run(() => api.vocabularyLink(link.path))}>
              {t(link.state === "differs" ? "glossary.writeLinked" : "glossary.writeAgain")}
            </Button>
          </div>
        </div>
      )}
      {terms.length > 0 ? (
        <TermList terms={terms} className="not-last:border-b" endClassName="-mr-1.75" />
      ) : (
        listed.length > 0 && <p className="text-muted-foreground">{t("glossary.none")}</p>
      )}
      {isAdding && <WordDialog word={null} onSave={(word) => put(word, null)} onClose={() => setAdding(false)} />}
      {taken && (
        <WordConflictsDialog
          conflicts={taken.conflicts}
          onDecide={(decided) => run(() => api.vocabularyTake(taken.path, decided))}
          onClose={() => setTaken(null)}
        />
      )}
    </div>
  )
}
