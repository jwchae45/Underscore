import { useEffect, useState } from "react"

/** How often a model that is fetched is asked how far it is. */
const PROGRESS_MS = 300

/** Runs what is done with models, and looks at them again and again while one is on its way. */
export function useFetching(look: () => Promise<void>, isOnItsWay: boolean) {
  const [error, setError] = useState<unknown>(null)
  /** A fetching shows up in the models only a moment after it was asked for. */
  const [isWorking, setWorking] = useState(false)
  const isBusy = isWorking || isOnItsWay

  useEffect(() => void look().catch(setError), [look])
  useEffect(() => {
    if (!isBusy) return
    const timer = setInterval(() => void look().catch(setError), PROGRESS_MS)
    return () => clearInterval(timer)
  }, [isBusy, look])

  async function run(action: () => Promise<void>) {
    setError(null)
    setWorking(true)
    try {
      await action()
    } catch (err) {
      setError(err)
    } finally {
      setWorking(false)
      await look().catch(setError)
    }
  }

  return { isBusy, error, setError, run }
}
