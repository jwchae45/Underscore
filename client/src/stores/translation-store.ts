import { create } from "zustand"
import * as api from "@/lib/api"
import type { PageArea } from "@/lib/types"
import { useAppStore } from "./app-store"

export interface Term {
  at: number
  english: string
  korean: string
}

interface TranslationStore {
  /** Text is translated as soon as it is selected. */
  isOn: boolean
  isLoading: boolean
  /** What is translated last, and where its last line stands. */
  paperKey: string | null
  place: PageArea | null
  korean: string
  /** In the order of the text. */
  terms: Term[]
  isWriting: boolean
  error: unknown
  toggle: () => Promise<void>
  translate: (paperKey: string, lines: string[], place: PageArea) => Promise<void>
  /** Closes the text. The terms stay beside the paper. */
  close: () => void
}

const NOTHING = { paperKey: null, place: null, korean: "", terms: [], isWriting: false, error: null }
let latest = 0

export const useTranslationStore = create<TranslationStore>((set, get) => ({
  isOn: false,
  isLoading: false,
  ...NOTHING,

  toggle: async () => {
    const { rightPanel, setRightPanel } = useAppStore.getState()
    if (get().isOn) {
      latest++
      set({ isOn: false, isLoading: false, ...NOTHING })
      if (rightPanel === "translation") setRightPanel(null)
      return api.translationEnd()
    }
    set({ isOn: true, isLoading: true, ...NOTHING })
    setRightPanel("translation")
    try {
      await api.translationStart()
    } catch (error) {
      set({ isOn: false, error })
    } finally {
      set({ isLoading: false })
    }
  },

  translate: async (paperKey, lines, place) => {
    const run = ++latest
    const isCurrent = () => run === latest
    set({ paperKey, place, korean: "", terms: [], isWriting: true, error: null })
    try {
      const text = await api.runningText(paperKey, lines)
      if (!isCurrent()) return
      await api.translate(text, (known) => {
        if (!isCurrent()) return
        if (known.kind === "text") return set({ korean: known.text })
        const { at, english, korean } = known
        set((s) => ({ terms: [...s.terms, { at, english, korean }].sort((a, b) => a.at - b.at) }))
      })
    } catch (error) {
      if (isCurrent()) set({ error })
    } finally {
      if (isCurrent()) set({ isWriting: false })
    }
  },

  close: () => set({ place: null }),
}))
