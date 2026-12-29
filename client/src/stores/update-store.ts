import { create } from "zustand"
import * as api from "@/lib/api"
import { isPending, useAddingStore } from "./adding-store"
import { storeWhatIsWritten } from "./reader-store"

type Update =
  | { kind: "unknown" }
  | { kind: "looking" }
  | { kind: "none" }
  /** Its installer is here. */
  | { kind: "ready"; version: string }
  | { kind: "failed"; error: unknown }

interface UpdateState {
  update: Update
  /** Looks for a newer version and fetches it. */
  look: () => Promise<void>
  /** Ends the app and starts it again as the new version. */
  install: () => Promise<void>
}

export const useUpdateStore = create<UpdateState>((set, get) => ({
  update: { kind: "unknown" },
  look: async () => {
    if (get().update.kind === "looking") return
    set({ update: { kind: "looking" } })
    try {
      const version = await api.updateFetch()
      set({ update: version ? { kind: "ready", version } : { kind: "none" } })
    } catch (error) {
      set({ update: { kind: "failed", error } })
    }
  },
  install: async () => {
    // It would be cut off in the middle.
    if (useAddingStore.getState().adding.some(isPending)) return
    try {
      await storeWhatIsWritten()
      await api.updateInstall()
    } catch (error) {
      set({ update: { kind: "failed", error } })
    }
  },
}))
