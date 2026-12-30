import katex from "katex"

/** Null for LaTeX that cannot be drawn. Without the MathML that nobody sees, whose layout takes as long as that of the rest. */
export function drawFormula(latex: string, displayMode: boolean): string | null {
  try {
    return katex.renderToString(latex, { displayMode, output: "html" })
  } catch {
    return null
  }
}

/** Without spaces and the commands for them. `\\` before a space is the end of a line and stays. */
const squeezed = (latex: string) => latex.replace(/(\\\\)|\\[,:;! ]|\s+/g, "$1")

/** Whether what is typed stands in a formula, wherever the reading put spaces. */
export function hasLatex(latex: string | null, typed: string): boolean {
  const wanted = squeezed(typed)
  return latex !== null && wanted !== "" && squeezed(latex).includes(wanted)
}

/** As the text of a note has it. */
export const inMarkdown = (latex: string, isDisplay: boolean) => (isDisplay ? `$$${latex}$$` : `$${latex}$`)
