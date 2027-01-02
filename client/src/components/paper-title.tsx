import { Fragment } from "react"
import { Formula } from "./formula"

/** As Pandoc reads dollars: no blank inside of them and no digit after them, so that two prices are not a formula. */
const MATH = /\$\$([^$]+)\$\$|\$(?!\s)([^$]*[^$\s])\$(?!\d)/g

/** The title of a paper, in which OpenAlex and arXiv write formulas as LaTeX. */
export function PaperTitle({ text }: { text: string }) {
  const parts = []
  let end = 0
  for (const found of text.matchAll(MATH)) {
    parts.push(text.slice(end, found.index), <Formula latex={found[1] ?? found[2]} undrawn={found[0]} />)
    end = found.index + found[0].length
  }
  parts.push(text.slice(end))
  return parts.map((part, i) => <Fragment key={i}>{part}</Fragment>)
}
