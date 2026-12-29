import { createContext, useContext } from "react"

export interface Printing {
  paperKey: string
  /** What has to be done before the page is whole. Said in an effect of the first drawing. */
  await: (drawn: Promise<unknown>) => void
}

/** Set around notes that are printed. A window that nobody sees tells no page what is near or how large it is. */
export const PrintingContext = createContext<Printing | null>(null)
export const usePrinting = () => useContext(PrintingContext)
