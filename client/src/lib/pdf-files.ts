import { open } from "@tauri-apps/plugin-dialog"
import i18n from "@/i18n"
import * as api from "./api"

const PDF_ONLY = [{ name: "PDF", extensions: ["pdf"] }]

/** The PDF the user chooses, or null when they choose none. */
export function pickPdf(): Promise<string | null> {
  return open({ multiple: false, filters: PDF_ONLY })
}

/** All the PDFs the user chooses. */
export async function pickPdfs(): Promise<string[]> {
  return (await open({ multiple: true, filters: PDF_ONLY })) ?? []
}

export const fileName = (path: string) => path.replace(/^.*[\\/]/, "")

/** Gets the open-access PDF of a work unless it is held. Throws the reason when it cannot. */
export async function fetchPdf(workId: string): Promise<void> {
  const outcome = await api.fetchReference(workId)
  switch (outcome.kind) {
    case "already_held":
    case "fetched":
      return
    case "in_flight":
      throw new Error(i18n.t("fetch.in_flight"))
    case "no_oa":
      throw new Error(i18n.t(`fetch.noOa.${outcome.reason}`))
    case "failed":
      throw new Error(outcome.why ? i18n.t(`fetch.why.${outcome.why.kind}`, { ...outcome.why }) : i18n.t("fetch.failed"))
  }
}
