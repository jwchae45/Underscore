import { create } from "zustand"
import * as api from "./api"

const EVERY_MS = 5000
const MOST = 60

export interface MemorySample {
  at: number
  bytes: number
}

/** What the app took lately, the oldest first. */
export const useMemoryHistory = create<{ samples: MemorySample[] }>(() => ({ samples: [] }))

/** For how long a sample is kept. */
export const HISTORY_MS = EVERY_MS * MOST

async function look() {
  const { memory } = await api.resourceState()
  if (!memory) return
  useMemoryHistory.setState((s) => ({ samples: [...s.samples, { at: Date.now(), bytes: memory.now }].slice(-MOST) }))
}

/** Looks until the returned function is called. */
export function watchMemory(): () => void {
  const again = () => void look().catch(() => {})
  again()
  const timer = setInterval(again, EVERY_MS)
  return () => clearInterval(timer)
}
