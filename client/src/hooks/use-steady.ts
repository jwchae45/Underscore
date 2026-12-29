import { useRef, useState } from "react"

type Actions = Record<string, (...args: never[]) => unknown>

/** The same functions for as long as the component is there, which do what the latest ones do. For rows that are memoized. */
export function useSteady<T extends Actions>(actions: T): T {
  const latest = useRef(actions)
  latest.current = actions
  const [steady] = useState(() => {
    const call = (name: keyof T) => (...args: never[]) => latest.current[name](...args)
    return Object.fromEntries(Object.keys(actions).map((name) => [name, call(name)])) as T
  })
  return steady
}
