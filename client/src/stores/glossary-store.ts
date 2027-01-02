import { create } from "zustand"
import * as api from "@/lib/api"
import type { Vocabulary, Word } from "@/lib/types"
import { isSameWord, writtenAs } from "@/lib/words"

interface GlossaryStore {
  /** The terms of the user, and the file they are kept the same with. */
  vocabulary: Vocabulary
  /** The terms that come with the app. */
  listed: Word[]
  /** The glossary stands over the app. */
  isOpen: boolean
  error: unknown
  setOpen: (isOpen: boolean) => void
  /** Reads both, as another program may have changed the file. */
  read: () => Promise<void>
  /** Shows what a change leaves behind, or why it failed. */
  run: (action: () => Promise<Vocabulary | void>) => Promise<void>
  /** Writes a term in the place of the one of the user that it was before. */
  put: (word: Word, before: Word | null) => Promise<void>
  remove: (word: Word) => Promise<void>
}

export const useGlossaryStore = create<GlossaryStore>((set, get) => ({
  vocabulary: { words: [], link: null },
  listed: [],
  isOpen: false,
  error: null,
  setOpen: (isOpen) => set({ isOpen }),
  read: () =>
    get().run(async () => {
      if (get().listed.length === 0) set({ listed: await api.vocabularyListed() })
      return api.vocabulary()
    }),
  run: async (action) => {
    set({ error: null })
    try {
      const vocabulary = await action()
      if (vocabulary) set({ vocabulary })
    } catch (error) {
      set({ error })
    }
  },
  put: async (word, before) => set({ vocabulary: await api.vocabularyPut(word, before && ownOf(before, get().vocabulary.words)) }),
  remove: async (word) => {
    const own = ownOf(word, get().vocabulary.words)
    if (own) set({ vocabulary: await api.vocabularyRemove(own) })
  },
}))

/** The term of the user that counts before one of the app. */
export const ownOf = (word: Word, words: readonly Word[]): Word | null =>
  words.find((own) => isSameWord(own, word)) ?? words.find((own) => own.english.toLowerCase() === word.english.toLowerCase()) ?? null

/** Every term once, by the alphabet, with those of the user in the place of those of the app. */
export function allTerms({ words }: Vocabulary, listed: readonly Word[]): Word[] {
  const own = new Set(words.map(({ english }) => english.toLowerCase()))
  const all = [...words, ...listed.filter(({ english }) => !own.has(english.toLowerCase()))]
  return all.sort((a, b) => a.english.localeCompare(b.english, "en", { sensitivity: "base" }))
}

export const isSought = (word: Word, sought: string) => `${word.english} ${writtenAs(word)}`.toLowerCase().includes(sought.trim().toLowerCase())
