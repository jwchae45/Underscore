import { PaperTitle } from "@/components/paper-title"
import { megabytes } from "@/lib/format"
import type { StoredPaper } from "@/lib/types"

export function PaperSizes({ papers }: { papers: StoredPaper[] }) {
  return (
    <ul className="thin-scroll max-h-48 space-y-1 overflow-y-auto text-label">
      {papers.map((paper) => (
        <li key={paper.paper_key} className="flex gap-3">
          <span className="min-w-0 flex-1 truncate" title={paper.title}>
            <PaperTitle text={paper.title} />
          </span>
          <span className="shrink-0 tabular-nums text-muted-foreground">{megabytes(paper.bytes)}</span>
        </li>
      ))}
    </ul>
  )
}
