import type { Word } from "./types"

/** Whether a translation keeps its English. How it is said can stand behind the English then, for the particles after it. */
export const staysEnglish = ({ english, korean }: Word) => korean === english || (korean.startsWith(`${english} (`) && korean.endsWith(")"))

/** What a translation writes for it. */
export const writtenAs = (word: Word) => (staysEnglish(word) ? word.english : word.korean)

export const isSameWord = (a: Word, b: Word) => a.english === b.english && a.korean === b.korean
