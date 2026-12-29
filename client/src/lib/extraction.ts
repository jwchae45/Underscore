import type { ExtractionOutputs, PaperView } from "./types"

const NOTHING_READ: ExtractionOutputs = {
  bibliography: [],
  citation_locations: [],
  sections: [],
  figures: [],
  links: [],
  floats: [],
}

/** What was read from the PDF. Empty lists while it is not read yet. */
export const outputsOf = (paper: PaperView | null) => paper?.extraction?.outputs ?? NOTHING_READ
