import i18n from "@/i18n"
import type { Api, ApiKeys, ApiKind } from "./types"

/** In the order of every list. */
const API_KINDS: ApiKind[] = ["openai", "claude", "gemini", "openai_compatible", "deepl", "google", "papago", "openalex", "semantic_scholar"]

/** Each has a model to choose, and there can be several of one kind. */
export const LANGUAGE_MODELS: ApiKind[] = ["openai", "claude", "gemini", "openai_compatible"]

const NAMES: Record<Exclude<ApiKind, "openai_compatible">, string> = {
  openai: "OpenAI",
  claude: "Claude",
  gemini: "Gemini",
  deepl: "DeepL",
  google: "Google Cloud Translation",
  papago: "Papago",
  openalex: "OpenAlex",
  semantic_scholar: "Semantic Scholar",
}
export const nameOfKind = (kind: ApiKind) => (kind === "openai_compatible" ? i18n.t("apis.compatible") : NAMES[kind])

export const hasAddress = (kind: ApiKind) => kind === "openai_compatible" || kind === "openalex"

export const keysOf = (kind: ApiKind): (keyof ApiKeys)[] => (kind === "papago" ? ["id", "secret"] : ["key"])

const NEW_API = "new-api"
/** The part of the settings to open for adding an API, of a kind when one is needed. */
export const newApi = (kind?: ApiKind) => (kind ? `${NEW_API}:${kind}` : NEW_API)
/** Null for another part. */
export function asksNewApi(part: string | null): { kind?: ApiKind } | null {
  const [name, kind] = part?.split(":") ?? []
  return name === NEW_API ? { kind: kind as ApiKind | undefined } : null
}

/** The app itself asks them, so they always stand in the list, also without a key. There is one of each, with its kind as the id. */
const BUILT_IN = ["openalex", "semantic_scholar"] as const satisfies ApiKind[]
export const isBuiltIn = (kind: ApiKind) => (BUILT_IN as readonly ApiKind[]).includes(kind)

export const withBuiltIn = (apis: Api[]): Api[] => [
  ...apis.filter(({ kind }) => !isBuiltIn(kind)),
  ...BUILT_IN.map(
    (kind) => apis.find((api) => api.kind === kind) ?? { id: kind, kind, name: nameOfKind(kind), base_url: null, model: null, has_key: false, tasks: [], dimensions: null },
  ),
]

/** What can still be added. */
export const kindsToAdd = (apis: Api[]) =>
  API_KINDS.filter((kind) => !isBuiltIn(kind) && (LANGUAGE_MODELS.includes(kind) || !apis.some((api) => api.kind === kind)))
