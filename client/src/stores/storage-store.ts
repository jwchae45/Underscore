import { create } from "zustand"
import * as api from "@/lib/api"
import type { BackupProgress, StorageEvent, StorageState } from "@/lib/types"

/** What the user hears of beside the settings, until they close it. */
export type StorageNotice = Exclude<StorageEvent, { kind: "changed" } | { kind: "progress" }>

interface StorageStore {
  state: StorageState | null
  progress: BackupProgress | null
  /** The user has closed the progress of the backup that runs now. */
  isProgressHidden: boolean
  notice: StorageNotice | null
  refresh: () => Promise<void>
  hideProgress: () => void
  closeNotice: () => void
  /** Removes a paper from this computer and goes on where room was missing. */
  makeRoom: (paperKey: string, losesIt: boolean) => Promise<void>
}

export const useStorageStore = create<StorageStore>((set, get) => ({
  state: null,
  progress: null,
  isProgressHidden: false,
  notice: null,
  refresh: async () => set({ state: await api.storageState() }),
  hideProgress: () => set({ isProgressHidden: true }),
  closeNotice: () => set({ notice: null }),
  makeRoom: async (paperKey, losesIt) => {
    await api.storageRemove(paperKey, losesIt)
    set({ notice: null })
    void get().refresh().catch(() => {})
    void api.storageBackUp()
  },
}))

/** Every run fails the same way while there is no connection, which is said once. */
let toldFailure: string | null = null

void api.onStorage((event) => {
  const { refresh } = useStorageStore.getState()
  switch (event.kind) {
    case "progress": {
      const isSamePaper = useStorageStore.getState().progress?.papers_done === event.papers_done
      useStorageStore.setState({ progress: event })
      if (isSamePaper) return
      break
    }
    case "failed":
      useStorageStore.setState({ progress: null, isProgressHidden: false })
      if (toldFailure !== event.error.code) useStorageStore.setState({ notice: event })
      toldFailure = event.error.code
      break
    case "backed_up":
      toldFailure = null
      useStorageStore.setState({ progress: null, isProgressHidden: false, ...(event.refused.length > 0 && { notice: event }) })
      break
    case "full":
      useStorageStore.setState({ notice: event })
  }
  void refresh().catch(() => {})
})
