import type { Word } from "./types"

/** The Korean of a term, and whether a translation keeps its English, which is then written before the Korean. */
export function readKorean({ english, korean }: Word): { korean: string; stays: boolean } {
  const stays = korean.startsWith(`${english} (`) && korean.endsWith(")")
  return { korean: stays ? korean.slice(english.length + 2, -1) : korean, stays }
}

export const writeKorean = (english: string, korean: string, stays: boolean) => (stays ? `${english} (${korean})` : korean)

export const isSameWord = (a: Word, b: Word) => a.english === b.english && a.korean === b.korean
