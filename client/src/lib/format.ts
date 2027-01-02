import type { Author } from "./types"

export function isWorkId(key: string): boolean {
  return /^W\d+$/.test(key)
}

export function isProvisional(key: string): boolean {
  return key.startsWith("local-")
}

const SUFFIX = /^(?:jr|sr|[ivx]+)\.?$/i

/** `Razin, Noam` as `Noam Razin`. In a list with commas nobody could tell where such a name ends. */
export function personName(name: string): string {
  const parts = name.split(",").map((part) => part.trim())
  return parts.length === 2 && parts[1] && !SUFFIX.test(parts[1]) ? `${parts[1]} ${parts[0]}` : name
}

const personNames = (authors: Author[] | string[]) =>
  authors.map((a) => personName(typeof a === "string" ? a : a.name)).filter(Boolean)

/** The first authors, or all of them. */
export function authorLine(authors: Author[] | string[], max = 3): string {
  const names = personNames(authors)
  return names.length <= max ? names.join(", ") : `${names.slice(0, max).join(", ")} et al.`
}

/** Who wrote it and when, as far as it is known. */
export function creditLine(authors: Author[] | string[], year: number | null | undefined): string {
  return [authorLine(authors), year ? `(${year})` : ""].filter(Boolean).join(" ")
}

export function shortKey(key: string): string {
  return isProvisional(key) ? `local-${key.slice(6, 14)}` : key
}

export function formatDate(iso: string): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  return d.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" })
}

/** A moment as `2026-12-27 03:20`, in the time zone of this computer. */
export function localTime(iso: string): string {
  const at = new Date(iso)
  const two = (n: number) => String(n).padStart(2, "0")
  return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())} ${two(at.getHours())}:${two(at.getMinutes())}`
}

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 86400],
  ["month", 30 * 86400],
  ["day", 86400],
  ["hour", 3600],
  ["minute", 60],
]

/** How long ago something was, in the largest unit that fits. */
export function sinceThen(iso: string, language: string): string {
  const seconds = (Date.now() - new Date(iso).getTime()) / 1000
  const format = new Intl.RelativeTimeFormat(language, { numeric: "auto", style: "narrow" })
  const unit = UNITS.find(([, length]) => seconds >= length)
  return unit ? format.format(-Math.floor(seconds / unit[1]), unit[0]) : format.format(0, "second")
}

/** As the sizes of files are given: 1 MB is a million bytes. */
export const megabytes = (bytes: number) => `${bytes < 1e7 ? (bytes / 1e6).toFixed(1) : Math.round(bytes / 1e6)} MB`

const MONTH = new Intl.DateTimeFormat("en", { month: "short", timeZone: "UTC" })

/** `2026 Feb` for `2026-02`, and a year as it is. */
export function yearAndMonth(date: string | null): string | null {
  if (date === null || !date.includes("-")) return date
  return `${date.slice(0, 4)} ${MONTH.format(new Date(date))}`
}
