import { createContext, useContext } from "react"
import { create, createStore, useStore, type StoreApi } from "zustand"
import { GUTTER } from "@/components/reader/viewer-geometry"
import i18n from "@/i18n"
import * as api from "@/lib/api"
import { outputsOf } from "@/lib/extraction"
import { isWorkId } from "@/lib/format"
import { isSame } from "@/lib/figure-regions"
import { stepBetween, type Step } from "@/lib/mark-history"
import { fetchKeptPicture } from "@/lib/page-picture"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import type {
  Bounds,
  Capture,
  ColorId,
  ExtractionView,
  FigureEdit,
  Formula,
  Highlight,
  MarkChanges,
  NewHighlight,
  NewTextBox,
  OcrModel,
  PageArea,
  PageRead,
  PaperView,
  Passage,
  ProjectReference,
  ProjectTab,
  ScannedPage,
  Section,
  StickyNote,
  TextBox,
} from "@/lib/types"
import { useAppDialogStore } from "./app-dialog-store"
import { useAppStore } from "./app-store"

export type Tool = "text" | "area" | "freeform" | "note" | "capture" | "crop" | "figure" | "correction" | "formula" | "textbox" | "formulabox"

/** A text on the page while it is written. Without an id it is new. */
export type TextDraft = Omit<NewTextBox, "paper_key"> & { id: string | null }

export const INITIAL_SCALE = 1.5
export const ZOOM_STEP = 1.25
export const MIN_SCALE = 0.5
export const MAX_SCALE = 4
export const PEN_WEIGHTS = [1.5, 3, 6, 12] as const

/** More than anybody goes back, and little to keep. */
const MAX_STEPS = 100
/** How often the references that were found so far are looked at. */
const SO_FAR_MS = 700

export interface NoteDraft {
  id: string
  title: string
  body: string
  colorId: ColorId
  /** Where it is typed. The card shows a draft typed in the sidebar as rendered text. */
  editor: "card" | "sidebar"
}

/** A place to scroll to, in points of its page, or of the whole column without a page. */
export interface JumpTarget {
  page?: number
  y: number
  /** Without a width the view only moves up or down. */
  x?: number
  w?: number
  h?: number
  /** To the top of the view when it is absent. The nearest does not move what is seen already. */
  align?: "center" | "nearest"
  /** One of many in a row, as when a search goes from one match to the next. */
  isStep?: boolean
}

/** A height of a page, in points. */
export interface Place {
  page: number
  y: number
}

/** A highlight, note or capture under the pointer. It is shown where the pointer is not. */
export interface Pointed {
  id: string
  from: "list" | "paper"
}

/** A part of a page that is being cut out, for a new capture or, with an `id`, for one that is there. */
export interface Cut {
  id: string | null
  page: number
  region: Bounds
}

/** The region of an image that is being adjusted, or drawn when it has neither an `original` nor an `edit`. */
export interface Fixing {
  page: number
  original: Bounds | null
  edit: FigureEdit | null
  /** Where it began, null when it is new. */
  before: Bounds | null
  region: Bounds
}

/** One place where a reference is cited. */
export interface Found {
  referenceId: string
  page: number
  sequence: number
}

/** Where a text that is searched for stands in the paper. */
export interface Matches {
  text: string
  /** How often on each page. */
  counts: number[]
  /** Where it is looked for: in the text, in the LaTeX of the formulas, or by what the passages mean. */
  kind: "text" | "latex" | "meaning"
  /** Those that are close in meaning, the closest first. */
  passages: Passage[]
  /** The one that is looked at: its page, and which of those on it. */
  current: { page: number; nth: number } | null
}

/** What belongs to one tab and goes with it. */
interface OpenTab {
  projectId: string | null
  tabId: string | null
  /** Null while it loads and when it cannot be opened. */
  paper: PaperView | null
  loadError: unknown
  highlights: Highlight[]
  skippedHighlights: number
  notes: StickyNote[]
  captures: Capture[]
  figureEdits: FigureEdit[]
  textBoxes: TextBox[]
  textDraft: TextDraft | null
  /** Another number for each text that is begun, also while the one before is still being stored. */
  textDraftNumber: number
  references: ProjectReference[]
  /** The contents of a paper that is read for the first time, which are there long before the rest. */
  firstSections: Section[] | null
  /** The pages without letters in the PDF, which are read one by one while the paper is open. A page is a new object
   * when its text has changed. */
  scanned: ScannedPage[]
  /** Why their reading ended early. */
  scanError: unknown
  /** The formulas of the pages that were searched for them. */
  formulas: ReadonlyMap<number, Formula[]>
  /** Why their reading ended early. */
  formulaError: unknown
  currentPage: number
  /** What is at the top of the view, and at its end once nothing is left to scroll. */
  place: { top: Place; end: Place | null }
  /** Where to scroll, once for every new object. */
  jump: JumpTarget | null
  selectedHighlightId: string | null
  pointed: Pointed | null
  cut: Cut | null
  fixing: Fixing | null
  found: Found | null
  matches: Matches | null
  /** What can be undone, the last change at the end, and what was undone. */
  done: Step[]
  undone: Step[]
  noteDraft: NoteDraft | null
  /** The notes that were brought to the front, the last one on top. */
  raisedNotes: string[]
}

const NOTHING_OPEN: OpenTab = {
  projectId: null,
  tabId: null,
  paper: null,
  loadError: null,
  highlights: [],
  skippedHighlights: 0,
  notes: [],
  captures: [],
  figureEdits: [],
  textBoxes: [],
  textDraft: null,
  textDraftNumber: 0,
  references: [],
  firstSections: null,
  scanned: [],
  scanError: null,
  formulas: new Map(),
  formulaError: null,
  currentPage: 1,
  place: { top: { page: 1, y: 0 }, end: null },
  jump: null,
  selectedHighlightId: null,
  pointed: null,
  cut: null,
  fixing: null,
  found: null,
  matches: null,
  done: [],
  undone: [],
  noteDraft: null,
  raisedNotes: [],
}

interface ReaderState extends OpenTab {
  isWritingMemo: boolean
  /** How thick the pen draws, in points. */
  penWeight: number
  isFitWanted: boolean
  tool: Tool | null
  colorId: ColorId
  hiddenColors: Set<ColorId>
  scale: number
  /** How often the search was asked for. */
  findAsked: number
  askToFind: () => void
  /** The color that was pressed for what is selected now, a new object each time. */
  colorAsked: { color: ColorId } | null
  viewportWidth: number

  /** Reads a tab. For the tab that is open already, the page, selection and draft stay. */
  load: (tab: ProjectTab) => Promise<void>
  clear: () => void
  /** Stores what is typed into the paper that is open. When that fails, the user says whether to try again. */
  storeDrafts: () => Promise<void>
  /** Reads all pages without letters again, with a model on this computer or with null for the API that is chosen. */
  readScanAgain: (model: OcrModel | null) => Promise<void>
  /** Has a paper that has letters read from its pictures in the background. */
  readInstead: () => Promise<void>
  /** Takes the letters of the PDF again wherever it has some. */
  takePrinted: () => Promise<void>
  /** Lets the corrected words of an area count, or of the whole paper, or those the model read. */
  correctScan: (place: PageArea | null, isCorrected: boolean) => Promise<void>
  /** Shows what was read in the background when it is of this paper. */
  showRead: (read: PageRead) => Promise<void>
  /** The LaTeX of a formula or of any other area, before what waits to be read. */
  readFormula: (page: number, area: Bounds) => Promise<string>
  /** Reads the marks after the user changed them, so that the change can be undone. */
  reloadMarks: () => Promise<void>
  /** Reads the marks that another program may have changed. */
  refreshMarks: () => Promise<void>
  undo: () => Promise<void>
  redo: () => Promise<void>
  reloadReferences: () => Promise<void>
  /** Puts a tool in the hand, or down when it is there already. */
  setTool: (tool: Tool | null) => void
  /** Puts a tool in the hand, whatever was there. */
  takeUp: (tool: Tool) => void
  /** For what is marked from now on, and for the text that is selected. */
  setColor: (colorId: ColorId) => void
  setPenWeight: (weight: number) => void
  toggleHiddenColor: (colorId: ColorId) => void
  setScale: (update: number | ((s: number) => number)) => void
  setCurrentPage: (page: number) => void
  setPlace: (top: Place, end: Place | null) => void
  jumpTo: (target: JumpTarget) => void
  /** `isWriting` opens the memo of the highlight at once. */
  selectHighlight: (id: string | null, isWriting?: boolean) => void
  setWritingMemo: (isWriting: boolean) => void
  setCut: (cut: Cut | null) => void
  setFixing: (fixing: Fixing | null) => void
  /** Stores the region that is adjusted, or that there is no image when `rect` is null. */
  finishFixing: (rect: Bounds | null) => Promise<void>
  /** Gives the region that is adjusted back what was read from the PDF. */
  resetFixing: () => Promise<void>
  setFound: (found: Found | null) => void
  setMatches: (matches: Matches | null) => void
  /** Without an id, nothing is under the pointer there any more. */
  point: (from: Pointed["from"], id: string | null) => void
  createHighlights: (inputs: NewHighlight[]) => Promise<void>
  deleteHighlight: (id: string) => Promise<void>
  /** Starts editing a note, or takes over its draft from the other editor. */
  editNote: (note: StickyNote, editor: NoteDraft["editor"]) => void
  updateNoteDraft: (patch: Partial<NoteDraft>) => void
  saveNoteDraft: () => Promise<void>
  cancelNoteDraft: () => void
  deleteNote: (id: string) => Promise<void>
  /** Starts writing a text box, or a new one at a place, after the one before is stored. */
  writeText: (box: TextBox | Pick<TextBox, "page" | "rect" | "is_formula">) => void
  updateText: (patch: Partial<TextDraft>) => void
  /** Stores what is written. Without any text the box goes. */
  finishText: () => Promise<void>
  storeText: (box: TextBox) => Promise<void>
  /** Without an id, the new one that is not stored yet. */
  deleteText: (id: string | null) => Promise<void>
  raiseNote: (id: string) => void
  setViewportWidth: (width: number) => void
  fitWidth: () => void
  /** While it is wanted, every change of the width fits the pages again. Zooming ends it. */
  setFitWanted: (isWanted: boolean) => void
}

/** What the next text box begins with. */
let lastLook: Pick<TextDraft, "size_pt" | "color"> = { size_pt: 11, color: null }

const widestPage = (paper: PaperView | null) => Math.max(0, ...(paper?.pages.map((page) => page.width) ?? []))

async function marksOf(projectId: string, paperKey: string) {
  const [highlights, notes, captures, figureEdits, textBoxes] = await Promise.all([
    api.highlights(paperKey),
    api.notes(paperKey),
    api.captures(projectId, paperKey),
    api.figureEdits(paperKey),
    api.textBoxes(paperKey),
  ])
  return { highlights: highlights.items, skippedHighlights: highlights.skipped, notes, captures, figureEdits, textBoxes }
}

/** With the page where it was left, for a reader that shows it anew at a scale. */
const readPaper = ({ project_id, paper_key, place }: ProjectTab, scale: number | null) =>
  Promise.all([
    api.paperOpen(paper_key),
    marksOf(project_id, paper_key),
    api.referencesList(project_id, paper_key),
    scale !== null && fetchKeptPicture(paper_key, place?.page ?? 1, scale * devicePixelRatio).catch(() => {}),
  ])

let ahead: { tab: ProjectTab; paper: ReturnType<typeof readPaper> } | null = null

/** Reads a tab that the left reader is about to load, while that reader is still being put on the screen. */
export function readAhead(tab: ProjectTab) {
  ahead = { tab, paper: readPaper(tab, STORES.left.getState().scale) }
  // The reader hears of a failure.
  ahead.paper.catch(() => {})
}

function takeAhead(tab: ProjectTab) {
  const taken = ahead
  ahead = null
  return taken?.tab === tab ? taken.paper : null
}

const NO_CHANGES: MarkChanges = {
  highlights: [],
  notes: [],
  captures: [],
  figure_edits: [],
  deleted_highlights: [],
  deleted_notes: [],
  deleted_captures: [],
  deleted_figure_edits: [],
  text_boxes: [],
  deleted_text_boxes: [],
}

const raised = (notes: string[], id: string) => [...notes.filter((other) => other !== id), id]

export type Pane = "left" | "right"
export type ReaderStore = StoreApi<ReaderState>

const unreadable = (error: unknown): ExtractionView => ({
  outputs: outputsOf(null),
  error: api.errorMessage(error),
  resolution: "not_attempted",
  resolution_error_code: null,
  needs_resolution: false,
})

/** Names and memos are stored when their field is left, which one that is taken away never is. */
function leaveField() {
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
}

/** Whether `writing` or a later `write` has stored the text. Otherwise the user lets go of it. */
async function untilStored(writing: Promise<unknown>, write: () => Promise<unknown>) {
  for (;;) {
    try {
      await writing
      return true
    } catch (error) {
      const isLetGo = await useAppDialogStore.getState().confirm({
        title: i18n.t("notes.notStored"),
        message: api.errorMessage(error),
        confirmLabel: i18n.t("notes.discard"),
        // Also what the Escape key answers.
        cancelLabel: i18n.t("common.retry"),
        variant: "destructive",
      })
      if (isLetGo) return false
      writing = write()
    }
  }
}

const writeNote = ({ id, title, body, colorId }: NoteDraft) => api.editNote(id, { title, body, color_id: colorId })

function createReaderStore(): ReaderStore {
  let latestLoad = 0
  let latestScan = 0
  let latestShown = 0
  let lastWalk = Promise.resolve()
  return createStore<ReaderState>((set, get) => {
    /** Null when another paper is open by the time they are read. */
    async function readMarks() {
      const { paper, projectId } = get()
      if (!paper || !projectId) return null
      const marks = await marksOf(projectId, paper.paper_key)
      return get().paper?.paper_key === paper.paper_key ? marks : null
    }

    let finishing: { draft: TextDraft; written: Promise<void>; done: Promise<void> } | null = null
    async function writeTextBox(textDraft: TextDraft, paper_key: string) {
      const { textBoxes } = get()
      const { id, ...written } = textDraft
      const old = textBoxes.find((box) => box.id === id)
      const isSame = old && old.text === written.text && old.size_pt === written.size_pt && old.color === written.color
      if (written.text.trim() === "") {
        if (id) await api.deleteTextBox(id)
      } else if (id) {
        if (!isSame) await api.editTextBox(id, { paper_key, ...written })
      } else await api.createTextBox({ paper_key, ...written })
    }
    async function finish(textDraft: TextDraft, written: Promise<void>) {
      await written
      await get().reloadMarks()
      // Only now, so that the text does not vanish for a moment.
      set((s) => (s.textDraft === textDraft ? { textDraft: null } : s))
    }

    /** What is typed is taken at once, so another paper can be opened before this is done. */
    async function storeDrafts() {
      leaveField()
      const { textDraft, noteDraft, paper } = get()
      /** When the paper stays open, what is stored takes the place of its draft. */
      const settle = async (key: "textDraft" | "noteDraft", draft: TextDraft | NoteDraft, stored: Promise<boolean>) => {
        const isStored = await stored
        if (isStored && get()[key] === draft) await get().reloadMarks().catch(() => {})
        if (get()[key] === draft) set({ [key]: null })
      }
      const storing: Promise<void>[] = []
      if (textDraft && paper) {
        // Only the writing counts: a new box that is stored but not shown yet would be made twice.
        void get().finishText().catch(() => {})
        const write = () => writeTextBox(textDraft, paper.paper_key)
        storing.push(settle("textDraft", textDraft, untilStored(finishing!.written, write)))
      }
      if (noteDraft) {
        const write = () => writeNote(noteDraft)
        storing.push(settle("noteDraft", noteDraft, untilStored(write(), write)))
      }
      await Promise.all(storing)
    }

    /** One after the other, because a key that is held asks for the next step before this one is stored. */
    function walk(direction: "back" | "forth"): Promise<void> {
      const walked = lastWalk.then(async () => {
        const { done, undone, paper } = get()
        const step = direction === "back" ? done[done.length - 1] : undone[undone.length - 1]
        if (!step) return
        await api.putMarks(step[direction])
        const marks = await readMarks()
        if (!marks || get().paper?.paper_key !== paper?.paper_key) return
        const { noteDraft } = get()
        const isDraftKept = marks.notes.some((note) => note.id === noteDraft?.id)
        const moved =
          direction === "back"
            ? { done: done.slice(0, -1), undone: [...undone, step] }
            : { done: [...done, step], undone: undone.slice(0, -1) }
        set({ ...marks, ...moved, selectedHighlightId: null, fixing: null, noteDraft: isDraftKept ? noteDraft : null })
      })
      lastWalk = walked.catch(() => {})
      return walked
    }

    /** The region stays as it is shown until what is stored takes its place. */
    async function storeFigureEdit(changes: Partial<MarkChanges>, fixing: Fixing) {
      try {
        await api.putFigureEdit({ ...NO_CHANGES, ...changes }, fixing.edit?.id ?? changes.figure_edits![0].id)
        await get().reloadMarks()
      } finally {
        if (get().fixing === fixing) set({ fixing: null })
      }
    }

    /** Nothing changes when `isWanted` says no by the time everything is read. */
    async function showReferences(projectId: string, paperKey: string, extraction: ExtractionView, isWanted = () => true) {
      const references = await api.referencesList(projectId, paperKey)
      if (!isWanted()) return
      set((s) => (s.paper?.paper_key === paperKey ? { paper: { ...s.paper, extraction, needs_reading: false }, references } : s))
    }

    /** What is found shows up while the rest is still asked for. */
    async function identifyReferences(projectId: string, paperKey: string) {
      let isAsking = true
      const showSoFar = async () => {
        while (isAsking) {
          await new Promise((resolve) => setTimeout(resolve, SO_FAR_MS))
          const extraction = await api.extractionView(paperKey)
          await showReferences(projectId, paperKey, extraction, () => isAsking)
        }
      }
      void showSoFar().catch(() => {})
      try {
        // What was found before a failure is kept, so there is something to show either way.
        const extraction = await api.openalexResolveReferences(paperKey).catch(() => api.extractionView(paperKey))
        isAsking = false
        await showReferences(projectId, paperKey, extraction)
      } finally {
        isAsking = false
      }
    }

    const isOpen = (paperKey: string) => get().paper?.paper_key === paperKey

    /** A page stays the same object unless it was read, as its words are fetched for each new one. */
    async function showScan(paperKey: string, read?: number) {
      const shown = ++latestShown
      const pages = await api.ocrPages(paperKey)
      if (shown !== latestShown || !isOpen(paperKey)) return
      set((s) => {
        const before = new Map(s.scanned.map((page) => [page.page, page]))
        const isSame = ({ page, model }: ScannedPage) => page !== read && before.get(page)?.model === model
        return { scanned: pages.map((page) => (isSame(page) ? before.get(page.page)! : page)) }
      })
    }

    async function changeLetters(change: (paperKey: string) => Promise<void>) {
      const paperKey = get().paper?.paper_key
      if (!paperKey) return
      // What an earlier reading would still write is not wanted any more.
      latestScan++
      set({ scanError: null })
      try {
        await change(paperKey)
        await showScan(paperKey)
      } catch (scanError) {
        if (isOpen(paperKey)) set({ scanError })
      }
    }

    const askedFormulas = new Map<number, number>()

    async function showFormulas(paperKey: string) {
      const kept = await api.formulaPages(paperKey)
      // What was shown in the meantime is newer.
      if (isOpen(paperKey)) set((s) => ({ formulas: new Map([...kept.map(({ page, formulas }) => [page, formulas] as const), ...s.formulas]) }))
    }

    return {
      ...NOTHING_OPEN,
      tool: null,
      colorId: "H1",
      hiddenColors: new Set(),
      isWritingMemo: false,
      penWeight: PEN_WEIGHTS[1],
      isFitWanted: false,
      scale: INITIAL_SCALE,
      findAsked: 0,
      colorAsked: null,
      viewportWidth: 0,

      load: async (tab) => {
        const { id: tabId, project_id: projectId, paper_key: paperKey } = tab
        const load = ++latestLoad
        const isNew = get().tabId !== tabId
        try {
          if (isNew) {
            const stored = storeDrafts()
            set({ ...NOTHING_OPEN, projectId, tabId })
            await stored
          }
          const [paper, marks, references] = await (takeAhead(tab) ?? readPaper(tab, isNew ? get().scale : null))
          if (load !== latestLoad) return
          set({ paper, references, loadError: null, scanError: null, formulaError: null, ...marks })
          void api.backgroundLook(paperKey, get().currentPage)
          if (get().isFitWanted) get().fitWidth()
          let { extraction } = paper
          if (paper.needs_reading) {
            if (!paper.extraction) {
              // What fails here fails in the reading too, which says why.
              const show = (firstSections: Section[]) => load === latestLoad && set({ firstSections })
              void api.contents(paperKey).then(show, () => {})
            }
            // The pages can be read all the same, and what an earlier reading found is still good.
            extraction = await api.extractionView(paperKey).catch((error) => paper.extraction ?? unreadable(error))
            await showReferences(projectId, paperKey, extraction, () => load === latestLoad)
            if (load !== latestLoad) return
          }
          void showScan(paperKey).catch((scanError) => isOpen(paperKey) && set({ scanError }))
          void showFormulas(paperKey).catch((formulaError) => isOpen(paperKey) && set({ formulaError }))
          if (extraction?.needs_resolution) void identifyReferences(projectId, paperKey)
        } catch (error) {
          if (load === latestLoad) set({ paper: null, loadError: error })
        }
      },

      clear: () => {
        latestLoad++
        void storeDrafts()
        set(NOTHING_OPEN)
      },
      storeDrafts,

      readScanAgain: async (model) => {
        const paperKey = get().paper?.paper_key
        if (!paperKey) return
        const scan = ++latestScan
        const isCurrent = () => scan === latestScan && isOpen(paperKey)
        const waiting = get().scanned.map(({ page }) => page)
        set({ scanError: null })
        try {
          while (waiting.length > 0 && isCurrent()) {
            const distance = (page: number) => Math.abs(page - get().currentPage)
            const next = waiting.reduce((a, b) => (distance(b) < distance(a) ? b : a))
            waiting.splice(waiting.indexOf(next), 1)
            await api.ocrRead(paperKey, next, model)
            if (isCurrent()) await showScan(paperKey, next)
          }
        } catch (scanError) {
          if (isCurrent()) set({ scanError })
        }
      },

      readInstead: () => changeLetters(api.ocrReadInstead),
      takePrinted: () => changeLetters(api.ocrTakePrinted),

      correctScan: async (place, isCorrected) => {
        const { paper } = get()
        if (!paper) return
        await api.ocrCorrect(paper.paper_key, place, isCorrected)
        if (get().paper?.paper_key !== paper.paper_key) return
        const isChanged = ({ page }: ScannedPage) => !place || page === place.page
        set((s) => ({ scanned: s.scanned.map((page) => (isChanged(page) ? { ...page } : page)) }))
      },

      showRead: async ({ paper_key, page, kind, error }) => {
        if (kind === "meanings" || !isOpen(paper_key)) return
        if (error) return set(kind === "scan" ? { scanError: error } : { formulaError: error })
        if (kind === "scan") return showScan(paper_key, page)
        // Told of each formula, so that one answer can be overtaken by the next.
        const asked = (askedFormulas.get(page) ?? 0) + 1
        askedFormulas.set(page, asked)
        const found = await api.formulaFind(paper_key, page)
        if (isOpen(paper_key) && askedFormulas.get(page) === asked) set((s) => ({ formulas: new Map(s.formulas).set(page, found) }))
      },

      // The core serves its callers in turn, and the reading in the background asks for one formula at a time.
      readFormula: async (page, area) => {
        const paperKey = get().paper?.paper_key
        if (!paperKey) return ""
        const latex = await api.formulaRead(paperKey, page, area)
        const isAsked = ({ bounds: { x, y, w, h } }: Formula) => x === area.x && y === area.y && w === area.w && h === area.h
        const found = get().formulas.get(page)
        if (found?.some(isAsked) && get().paper?.paper_key === paperKey) {
          const formulas = found.map((formula) => (isAsked(formula) ? { ...formula, latex } : formula))
          set((s) => ({ formulas: new Map(s.formulas).set(page, formulas) }))
        }
        return latex
      },

      reloadMarks: async () => {
        const changed = api.takeChangedMarks()
        const marks = await readMarks()
        if (!marks) return
        const { highlights, notes, captures, figureEdits, textBoxes, done } = get()
        const step = stepBetween({ highlights, notes, captures, figureEdits, textBoxes }, marks, changed)
        set(step ? { ...marks, done: [...done, step].slice(-MAX_STEPS), undone: [] } : marks)
      },
      refreshMarks: async () => set((await readMarks()) ?? {}),
      undo: () => walk("back"),
      redo: () => walk("forth"),

      reloadReferences: async () => {
        const { paper, projectId } = get()
        if (!paper || !projectId) return
        const references = await api.referencesList(projectId, paper.paper_key)
        if (get().paper?.paper_key === paper.paper_key) set({ references })
      },

      setTool: (tool) => inBoth({ tool: get().tool === tool ? null : tool }),
      takeUp: (tool) => inBoth({ tool }),
      setColor: (colorId) => inBoth({ colorId, colorAsked: { color: colorId } }),
      setPenWeight: (penWeight) => inBoth({ penWeight }),
      toggleHiddenColor: (colorId) => {
        const hiddenColors = new Set(get().hiddenColors)
        if (!hiddenColors.delete(colorId)) hiddenColors.add(colorId)
        inBoth({ hiddenColors })
      },
      askToFind: () => set((s) => ({ findAsked: s.findAsked + 1 })),
      setScale: (update) =>
        set((s) => {
          const raw = typeof update === "function" ? update(s.scale) : update
          return { scale: Math.min(MAX_SCALE, Math.max(MIN_SCALE, raw)) }
        }),
      setCurrentPage: (currentPage) => {
        const { paper, currentPage: before } = get()
        if (currentPage === before) return
        set({ currentPage })
        if (paper) void api.backgroundLook(paper.paper_key, currentPage)
      },
      setPlace: (top, end) => set({ place: { top, end } }),
      jumpTo: (target) => set({ jump: { ...target } }),
      selectHighlight: (selectedHighlightId, isWriting = false) => set({ selectedHighlightId, isWritingMemo: isWriting }),
      setWritingMemo: (isWritingMemo) => set({ isWritingMemo }),
      setCut: (cut) => set({ cut }),
      setFixing: (fixing) => set({ fixing }),
      finishFixing: async (rect) => {
        const { fixing, paper } = get()
        if (!fixing || !paper) return
        const { page, original, edit, before } = fixing
        if (rect && before && isSame(rect, before)) return set({ fixing: null })
        if (!rect && !original) return get().resetFixing()
        const made = { id: edit?.id ?? crypto.randomUUID(), created_at: edit?.created_at ?? new Date().toISOString() }
        await storeFigureEdit({ figure_edits: [{ ...made, paper_key: paper.paper_key, page, original, rect }] }, fixing)
      },
      resetFixing: async () => {
        const { fixing } = get()
        if (!fixing?.edit) return set({ fixing: null })
        await storeFigureEdit({ deleted_figure_edits: [fixing.edit.id] }, fixing)
      },
      setFound: (found) => set({ found }),
      setMatches: (matches) => set({ matches }),
      point: (from, id) => {
        const now = get().pointed
        if (id === null ? now?.from === from : now?.id !== id || now.from !== from) set({ pointed: id === null ? null : { id, from } })
      },

      createHighlights: async (inputs) => {
        for (const input of inputs) await api.createHighlight(input)
        await get().reloadMarks()
      },
      deleteHighlight: async (id) => {
        await api.deleteHighlight(id)
        set((s) => (s.selectedHighlightId === id ? { selectedHighlightId: null } : s))
        await get().reloadMarks()
      },

      editNote: (note, editor) =>
        set(({ noteDraft, raisedNotes }) => ({
          noteDraft:
            noteDraft?.id === note.id
              ? { ...noteDraft, editor }
              : { id: note.id, title: note.title, body: note.body, colorId: note.color_id, editor },
          raisedNotes: raised(raisedNotes, note.id),
        })),
      updateNoteDraft: (patch) => set((s) => (s.noteDraft ? { noteDraft: { ...s.noteDraft, ...patch } } : s)),
      saveNoteDraft: async () => {
        const draft = get().noteDraft
        if (!draft) return
        await writeNote(draft)
        await get().reloadMarks()
        // What was typed while it was stored is not stored yet.
        set((s) => (s.noteDraft === draft ? { noteDraft: null } : s))
      },
      cancelNoteDraft: () => set({ noteDraft: null }),
      deleteNote: async (id) => {
        await api.deleteNote(id)
        set((s) => (s.noteDraft?.id === id ? { noteDraft: null } : s))
        await get().reloadMarks()
      },
      writeText: (box) => {
        void get().finishText()
        const { id, page, rect, text, is_formula, size_pt, color } = { id: null, text: "", ...lastLook, ...box }
        set((s) => ({ tool: null, textDraft: { id, page, rect, text, is_formula, size_pt, color }, textDraftNumber: s.textDraftNumber + 1 }))
      },
      updateText: (patch) => {
        const { textDraft } = get()
        if (!textDraft) return
        const next = { ...textDraft, ...patch }
        lastLook = { size_pt: next.size_pt, color: next.color }
        set({ textDraft: next })
      },
      finishText: () => {
        const { textDraft, paper } = get()
        if (!textDraft || !paper) return Promise.resolve()
        // It is left and finished by a button in the same moment, and a new one would be made twice.
        if (finishing?.draft !== textDraft) {
          const written = writeTextBox(textDraft, paper.paper_key)
          const done = finish(textDraft, written).finally(() => (finishing = null))
          finishing = { draft: textDraft, written, done }
        }
        return finishing.done
      },
      storeText: async ({ id, created_at: _, updated_at: __, ...box }) => {
        await api.editTextBox(id, box)
        await get().reloadMarks()
      },
      deleteText: async (id) => {
        set((s) => (s.textDraft?.id === id ? { textDraft: null } : s))
        if (!id) return
        await api.deleteTextBox(id)
        await get().reloadMarks()
      },
      raiseNote: (id) => set((s) => ({ raisedNotes: raised(s.raisedNotes, id) })),
      setViewportWidth: (viewportWidth) => {
        if (get().viewportWidth !== viewportWidth) set({ viewportWidth })
        if (get().isFitWanted) get().fitWidth()
      },
      fitWidth: () => {
        const { paper, viewportWidth } = get()
        const columnWidth = widestPage(paper)
        if (columnWidth > 0 && viewportWidth > 0) get().setScale((viewportWidth - GUTTER * 2) / columnWidth)
      },
      setFitWanted: (isFitWanted) => set({ isFitWanted }),
    }
  })
}

const STORES: Record<Pane, ReaderStore> = { left: createReaderStore(), right: createReaderStore() }

/** What is typed on the left, before another tab is shown there. */
export const storeLeftDrafts = () => STORES.left.getState().storeDrafts()

/** Before the app ends by itself: what is typed in either pane, and the places that are read. */
export async function storeWhatIsWritten() {
  for (const store of Object.values(STORES)) {
    const { storeDrafts, tabId, paper, place } = store.getState()
    await storeDrafts()
    if (tabId && paper) await useAppStore.getState().leaveAt(tabId, place.top)
  }
}

void api.onBackgroundRead((read) => {
  for (const store of Object.values(STORES)) void store.getState().showRead(read).catch(() => {})
  // The first page says which work a paper is.
  if (read.kind === "scan" && read.page === 1 && !read.error && !isWorkId(read.paper_key)) {
    void useAppStore.getState().identify(read.paper_key, Promise.resolve())
  }
})

/** The tools are held over both papers. */
function inBoth(patch: Partial<Pick<ReaderState, "tool" | "colorId" | "colorAsked" | "penWeight" | "hiddenColors">>) {
  for (const store of Object.values(STORES)) store.setState(patch)
}

interface PaneState {
  /** The pane that was used last. What is not inside of a pane is about its paper. */
  focused: Pane
  /** The tab on the right, null while there is only one paper to see. The active tab of the project is on the left. */
  rightTabId: string | null
  /** The tabs that belong to the right side, that one too. */
  rightIds: string[]
  /** Whether the main paper never leaves the left side. */
  mainOnLeft: boolean
  setMainOnLeft: (mainOnLeft: boolean) => void
  focus: (pane: Pane) => void
  setRight: (right: { ids: string[]; shown: string } | null, focused: Pane) => void
  /** Goes there too unless another pane is named. */
  showOnRight: (tabId: string, focused?: Pane) => void
  closeRight: () => void
}

export const usePaneStore = create<PaneState>((set, get) => ({
  focused: "left",
  rightTabId: null,
  rightIds: [],
  mainOnLeft: loadPrefs().mainOnLeft,
  setMainOnLeft: (mainOnLeft) => {
    savePrefs({ mainOnLeft })
    set({ mainOnLeft })
  },
  focus: (focused) => {
    if (get().focused !== focused) set({ focused })
  },
  setRight: (right, focused) => {
    if (right && get().rightTabId === null) for (const store of Object.values(STORES)) store.getState().setFitWanted(true)
    set({ rightTabId: right?.shown ?? null, rightIds: right?.ids ?? [], focused })
  },
  showOnRight: (shown, focused = "right") => {
    const { rightIds, setRight } = get()
    setRight({ ids: rightIds.includes(shown) ? rightIds : [...rightIds, shown], shown }, focused)
  },
  closeRight: () => get().setRight(null, "left"),
}))

/** Whether two papers as wide as the one that is read fit into the window at 100 %, with the panels beside them closed. */
export function hasRoomForTwo(): boolean {
  const { paper } = STORES[usePaneStore.getState().focused].getState()
  const room = document.querySelector("[data-workspace]")?.clientWidth ?? 0
  return paper !== null && room / 2 - GUTTER * 2 >= widestPage(paper)
}

/** Where another paper is opened while two are seen, so that the one that is read stays. */
export const otherPane = (pane: Pane): Pane => (pane === "left" ? "right" : "left")

const PaneContext = createContext<Pane | null>(null)
export const PaneProvider = PaneContext.Provider

/** The pane around a component, or else the one that was used last. */
export function usePane(): Pane {
  const focused = usePaneStore((s) => s.focused)
  return useContext(PaneContext) ?? focused
}

export const useReader = (): ReaderStore => STORES[usePane()]

export function useReaderStore<T>(selector: (state: ReaderState) => T): T {
  return useStore(useReader(), selector)
}
