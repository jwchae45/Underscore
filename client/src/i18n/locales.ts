import en from "./en.json"
import ko from "./ko.json"

export interface Locale {
  code: string
  label: string
  translation: Record<string, unknown>
}

export const LOCALES: Locale[] = [
  { code: "en", label: "English", translation: en },
  { code: "ko", label: "한국어", translation: ko },
]

export const DEFAULT_LOCALE = "en"

export function isLocale(code: string): boolean {
  return LOCALES.some((l) => l.code === code)
}
