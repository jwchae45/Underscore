const NAMES: Record<string, string> = { "apache-2.0": "Apache 2.0", mit: "MIT" }

/** A licence as it writes its own name, from the way Hugging Face writes it. */
export function licenseName(id: string): string {
  const creative = /^cc-(.+)-(\d\.\d)$/.exec(id)
  return creative ? `CC ${creative[1].toUpperCase()} ${creative[2]}` : (NAMES[id] ?? id)
}
