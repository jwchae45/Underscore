import i18n from "i18next"
import { initReactI18next } from "react-i18next"
import { DEFAULT_LOCALE, LOCALES, isLocale } from "./locales"
import { loadPrefs, savePrefs } from "@/lib/prefs"

const stored = loadPrefs().language
const initial = isLocale(stored) ? stored : DEFAULT_LOCALE

i18n.use(initReactI18next).init({
  resources: Object.fromEntries(LOCALES.map((l) => [l.code, { translation: l.translation }])),
  lng: initial,
  fallbackLng: DEFAULT_LOCALE,
  interpolation: { escapeValue: false },
})

export function setLanguage(code: string): void {
  if (!isLocale(code)) return
  savePrefs({ language: code })
  void i18n.changeLanguage(code)
  document.documentElement.lang = code
}

document.documentElement.lang = initial

export default i18n
