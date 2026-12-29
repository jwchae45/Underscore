import type { ProjectReference, ReferenceKind } from "./types"

/** In English in every language, as they stand in a list of references. */
const KIND_NAMES: Record<ReferenceKind, string> = {
  conference: "Conference",
  journal: "Journal",
  preprint: "Preprint",
  book: "Book",
  chapter: "Chapter",
  thesis: "Thesis",
  report: "Report",
  dataset: "Dataset",
  software: "Software",
  web: "Web",
}

type Described = Pick<ProjectReference, "kind" | "venue" | "venue_short">

/** Which conference or journal it is, and for everything else what it is. Null when neither is known. */
export function kindLabel({ kind, venue, venue_short }: Described): string | null {
  const place = venue_short ?? venue
  if (kind === null) return place
  return (kind === "conference" || kind === "journal") && place ? place : KIND_NAMES[kind]
}
