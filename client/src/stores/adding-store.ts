import { create } from "zustand"
import * as api from "@/lib/api"
import { isWorkId } from "@/lib/format"
import { fetchPdf } from "@/lib/pdf-files"
import type { WorkSummary } from "@/lib/types"
import { useAppStore } from "./app-store"

/** What is known of a paper before its PDF is there. */
export type Known = Pick<WorkSummary, "openalex_id" | "title">

export type Wanted =
  | { kind: "address"; address: string }
  | { kind: "work"; work: Known }
  /** `work` when it is known whose PDF it is. */
  | { kind: "file"; path: string; work: Known | null }

export type Step = "find" | "fetch" | "import" | "start"

export interface Adding {
  id: number
  wanted: Wanted
  state: "waiting" | "working" | "done" | "failed"
  /** The paper that was asked for, as soon as it is found. */
  work: Known | null
  /** That of a paper that only arXiv knows, as soon as it is found. */
  title: string | null
  error: unknown
  projectId: string | null
}

interface AddingStore {
  adding: Adding[]
  /** Makes a project of each, one after the other, and opens none. */
  add: (wanted: Wanted[]) => void
  /** Tries one that failed again with a PDF of the user. */
  addWithPdf: (id: number, work: Known, path: string) => void
  /** Forgets what is through, whether it was added or not. */
  clear: () => void
}

export const isPending = ({ state }: Adding) => state === "waiting" || state === "working"

/** Brings the PDF of a paper into the folder and gives the key of the paper. */
export async function hold(wanted: Wanted, onStep: (step: Step) => void, onFound: (found: Partial<Pick<Adding, "work" | "title">>) => void): Promise<string> {
  if (wanted.kind === "file") {
    onStep("import")
    const { path, work } = wanted
    const paper = work ? await api.importPdfAs(path, work.openalex_id) : (await api.importLocalPdf(path)).paper
    return paper.paper_key
  }
  if (wanted.kind === "address") onStep("find")
  const found = wanted.kind === "work" ? wanted : await api.paperAt(wanted.address)
  if (found.kind === "arxiv") {
    onFound({ title: found.paper.title })
    onStep("fetch")
    return (await api.arxivFetch(found.paper.arxiv_id)).paper_key
  }
  const { work } = found
  onFound({ work })
  onStep("fetch")
  await fetchPdf(work.openalex_id)
  return work.openalex_id
}

let lastId = 0
let isRunning = false

export const useAddingStore = create<AddingStore>()((set, get) => {
  const change = (id: number, patch: Partial<Adding>) =>
    set((s) => ({ adding: s.adding.map((one) => (one.id === id ? { ...one, ...patch } : one)) }))

  async function run() {
    if (isRunning) return
    isRunning = true
    const { identify, refreshProjects } = useAppStore.getState()
    // Beside the copying, but one after the other.
    let lookups = Promise.resolve()
    for (let next = first(); next; next = first()) {
      const { id, wanted } = next
      change(id, { state: "working" })
      try {
        const paperKey = await hold(wanted, () => {}, (found) => change(id, found))
        const project = await api.projectStart(paperKey)
        change(id, { state: "done", projectId: project.id })
        if (!isWorkId(paperKey)) lookups = lookups.then(() => identify(paperKey, Promise.resolve()))
        await refreshProjects().catch(() => {})
      } catch (error) {
        change(id, { state: "failed", error })
      }
    }
    isRunning = false
    // Nobody looks at the list, so only what needs the user stays in it.
    if (!useAppStore.getState().ingestOpen) set((s) => ({ adding: s.adding.filter(({ state }) => state !== "done") }))
    void api.readTexts().catch(() => {})
  }

  const first = () => get().adding.find(({ state }) => state === "waiting")

  return {
    adding: [],

    add: (wanted) => {
      const fresh = wanted.map((one): Adding => ({
        id: ++lastId,
        wanted: one,
        state: "waiting",
        work: one.kind === "address" ? null : one.work,
        title: null,
        error: null,
        projectId: null,
      }))
      set((s) => ({ adding: [...s.adding, ...fresh] }))
      void run()
    },

    addWithPdf: (id, work, path) => {
      change(id, { wanted: { kind: "file", path, work }, state: "waiting", error: null })
      void run()
    },

    clear: () => set((s) => ({ adding: s.adding.filter(isPending) })),
  }
})
