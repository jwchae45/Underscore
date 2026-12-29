import { useCallback, useEffect, useState } from "react"
import * as api from "./api"
import type { ResourceState } from "./types"

/** Nothing tells when a model comes into memory or leaves it. */
const LOOK_EVERY_MS = 1000

/** What is in memory, for as long as somebody looks at it. */
export function useResources(): { resources: ResourceState | null; look: () => Promise<void> } {
  const [resources, setResources] = useState<ResourceState | null>(null)
  const look = useCallback(() => api.resourceState().then(setResources, () => {}), [])
  useEffect(() => {
    void look()
    const timer = setInterval(() => void look(), LOOK_EVERY_MS)
    return () => clearInterval(timer)
  }, [look])
  return { resources, look }
}

/** As the task manager counts: 1 GB is 1024 MB. */
export function inUnits(bytes: number): string {
  const megabytes = bytes / 1024 ** 2
  return megabytes < 1024 ? `${Math.round(megabytes)} MB` : `${(megabytes / 1024).toFixed(1)} GB`
}
