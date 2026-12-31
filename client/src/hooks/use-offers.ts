import { useEffect, useRef, useState } from "react"

/** Long enough that a word typed at once is asked for once. */
const PAUSE_MS = 200

/** What `ask` answers to a text while it is typed. None for an empty one, and where asking fails. */
export function useOffers<Offer>(typed: string, ask: (typed: string) => Promise<Offer[]>): Offer[] {
  const [offered, setOffered] = useState<Offer[]>([])
  const latest = useRef(ask)
  latest.current = ask
  useEffect(() => {
    if (typed.trim() === "") return setOffered([])
    let isCurrent = true
    const timer = setTimeout(() => {
      latest.current(typed).catch(() => []).then((offers) => isCurrent && setOffered(offers))
    }, PAUSE_MS)
    return () => {
      isCurrent = false
      clearTimeout(timer)
    }
  }, [typed])
  return offered
}
