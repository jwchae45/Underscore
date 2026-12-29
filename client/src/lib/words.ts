import type { Word } from "./types"

/** The Korean of a term, and whether a translation keeps its English. That is written before the Korean then, which can be empty. */
export function readKorean({ english, korean }: Word): { korean: string; stays: boolean } {
  if (korean === english) return { korean: "", stays: true }
  const stays = korean.startsWith(`${english} (`) && korean.endsWith(")")
  return { korean: stays ? korean.slice(english.length + 2, -1) : korean, stays }
}

export const writeKorean = (english: string, korean: string, stays: boolean) => (!stays ? korean : korean ? `${english} (${korean})` : english)

export const isSameWord = (a: Word, b: Word) => a.english === b.english && a.korean === b.korean
