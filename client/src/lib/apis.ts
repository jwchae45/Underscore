import i18n from "@/i18n"
import type { Api, ApiKeys, ApiKind, Task } from "./types"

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

const TASKS: Record<Task, ApiKind[]> = {
  translation: ["openai", "claude", "gemini", "openai_compatible", "deepl", "google", "papago"],
  formulas: LANGUAGE_MODELS,
  meanings: ["openai", "gemini", "openai_compatible"],
  scans: LANGUAGE_MODELS,
}

/** What can still be added, for one task or at all. */
export const kindsToAdd = (apis: Api[], task: Task | null) =>
  (task ? TASKS[task] : API_KINDS).filter((kind) => LANGUAGE_MODELS.includes(kind) || !apis.some((api) => api.kind === kind))
