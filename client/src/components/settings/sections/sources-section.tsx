import type { DraftProps } from "../settings-draft"
import { OpenAlexSection } from "./openalex-section"
import { Part } from "./part"
import { SemanticScholarSection } from "./semantic-scholar-section"

/** The services that know about papers. */
export function SourcesSection(props: DraftProps) {
  return (
    <>
      <Part title="OpenAlex">
        <OpenAlexSection {...props} />
      </Part>
      <Part title="Semantic Scholar">
        <SemanticScholarSection />
      </Part>
    </>
  )
}
