import { Channel, invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import i18n from "@/i18n"
import type * as T from "./types"

export function isErrorDto(value: unknown): value is T.ErrorDto {
  return typeof value === "object" && value !== null && "code" in value && "message" in value
}

/** The app's own sentence for an error code that has one, else what the core says. */
export function errorMessage(err: unknown): string {
  if (isErrorDto(err)) return i18n.t(`errors.${err.code}`, { ...err.values, defaultValue: err.message })
  if (err instanceof Error) return err.message
  return String(err)
}

export function errorCode(err: unknown): string | null {
  return isErrorDto(err) ? err.code : null
}

const call = <R>(cmd: string, args?: Record<string, unknown>) => invoke<R>(cmd, args)

export const appInfo = () => call<T.AppInfo>("app_info")
/** Fetches a newer version in the background. Gives its number, or null when there is none. */
export const updateFetch = () => call<string | null>("update_fetch")
/** Ends the app, installs the version that was fetched and starts it again. */
export const updateInstall = () => call<void>("update_install")
export const windowLookKeep = (look: { background: number[]; theme: "light" | "dark" | null }) => call<void>("window_look_keep", { look })
export const location = () => call<T.Location>("location")
/** One that need not be there yet, or null when all that come into question are synchronized. */
export const suggestedFolder = () => call<string | null>("suggested_folder")
export const inspectFolder = (path: string) => call<T.FolderInspection>("inspect_folder", { path })
export const choosePapersFolder = (path: string) => call<T.FolderChoice>("choose_papers_folder", { path })
export const reopenPapersFolder = () => call<T.Location>("reopen_papers_folder")
export const resumePapersMove = () => call<T.Location>("resume_papers_move")
export const abandonPapersMove = () => call<T.Location>("abandon_papers_move")

export const heldKeys = () => call<string[]>("held_keys")
export const paperOpen = (paper_key: string) => call<T.PaperView>("paper_open", { paper_key })
export const importLocalPdf = (source: string) => call<T.ImportedPaper>("import_local_pdf", { source })
export const importPdfAs = (source: string, paper_key: string) =>
  call<T.LocalPaper>("import_pdf_as", { source, paper_key })
export const paperForget = (paper_key: string) => call<void>("paper_forget", { paper_key })

export const projectsList = () => call<T.Project[]>("projects_list")
export const projectGet = (id: string) => call<T.Project | null>("project_get", { id })
export const projectStart = (root_paper_key: string) => call<T.Project>("project_start", { root_paper_key })
/** Draws the page that the project will show first, `scale` pixels to a point, and keeps it for a while. */
export const projectPrepare = (id: string, scale: number) => call<void>("project_prepare", { id, scale })
export const projectOpen = (id: string) => call<T.OpenedProject>("project_open", { id })
export const projectSetStatus = (id: string, status: T.ProjectStatus) => call<void>("project_set_status", { id, status })
export const projectRename = (id: string, name: string) => call<void>("project_rename", { id, name })
export const projectDetails = (id: string) => call<T.ProjectDetails>("project_details", { id })
/** The project comes back, as its root paper can have another key now. */
export const projectEdit = (id: string, details: T.ProjectDetails) => call<T.Project>("project_edit", { id, details })
/** Changes nothing. Null when nothing is found. */
export const projectDetect = (id: string, address: string | null) =>
  call<T.ProjectDetails | null>("project_detect", { id, address })
export const projectSetTags = (id: string, tag_ids: string[]) => call<void>("project_set_tags", { id, tag_ids })
export const projectSetPlace = (tab_id: string, page: number, y: number) =>
  call<void>("project_set_place", { tab_id, page, y })
export const projectRenameTab = (project_id: string, tab_id: string, name: string) =>
  call<T.ProjectTab[]>("project_rename_tab", { project_id, tab_id, name })
export const tags = () => call<T.Tag[]>("tags")
export const tagCreate = (name: string) => call<T.Tag>("tag_create", { name })
export const tagRename = (id: string, name: string) => call<void>("tag_rename", { id, name })
export const tagDelete = (id: string) => call<void>("tag_delete", { id })
export const projectDelete = (id: string) => call<void>("project_delete", { id })
/** All tabs of the project in their new order. */
export const projectOrderTabs = (project_id: string, tab_ids: string[]) =>
  call<T.ProjectTab[]>("project_order_tabs", { project_id, tab_ids })
export const projectTabs = (project_id: string) => call<T.ProjectTab[]>("project_tabs", { project_id })
export const projectOpenTab = (project_id: string, paper_key: string) =>
  call<T.ProjectTab[]>("project_open_tab", { project_id, paper_key })
export const projectActivateTab = (project_id: string, tab_id: string) =>
  call<void>("project_activate_tab", { project_id, tab_id })
export const projectCloseTab = (project_id: string, tab_id: string) =>
  call<T.ProjectTab[]>("project_close_tab", { project_id, tab_id })

/** A page as QOI. */
export const pdfRenderPage = (paper_key: string, page: number, scale: number) =>
  call<ArrayBuffer>("pdf_render_page", { paper_key, page, scale })
/** The same, without a byte when the page would have to be drawn. */
export const pdfKeptPage = (paper_key: string, page: number, scale: number) =>
  call<ArrayBuffer>("pdf_kept_page", { paper_key, page, scale })
/** Answers when the picture was sent, which the event `sharedbufferreceived` brings with the same `id`. */
export const pdfRenderPageShared = (paper_key: string, page: number, scale: number, id: number) =>
  call<void>("pdf_render_page_shared", { paper_key, page, scale, id })
export const pdfRenderRegionShared = (paper_key: string, page: number, region: T.Bounds, scale: number, id: number) =>
  call<void>("pdf_render_region_shared", { paper_key, page, region, scale, id })
/** A part of a page as QOI. */
export const pdfRegionPicture = (paper_key: string, page: number, region: T.Bounds, scale: number) =>
  call<ArrayBuffer>("pdf_region_picture", { paper_key, page, region, scale })
/** A part of a page as PNG. */
export async function pdfRenderRegion(
  paper_key: string,
  page: number,
  region: T.Bounds,
  scale: number,
): Promise<Blob> {
  const bytes = await invoke<ArrayBuffer>("pdf_render_region", { paper_key, page, region, scale })
  return new Blob([bytes], { type: "image/png" })
}
export async function pdfTextLines(paper_key: string, page: number): Promise<T.TextLine[]> {
  const bytes = await invoke<ArrayBuffer>("pdf_text_lines", { paper_key, page })
  const start = 4 + new DataView(bytes).getUint32(0, true)
  const head: (Omit<T.TextLine, "glyphs"> & { text: string })[] = JSON.parse(
    new TextDecoder().decode(new Uint8Array(bytes, 4, start - 4)),
  )
  // Four bytes each for x, w and h, eight for y.
  const count = (bytes.byteLength - start) / 20
  const ys = new Float64Array(bytes, start, count)
  const others = new Float32Array(bytes, start + 8 * count)
  let at = 0
  const next = () => {
    const [i, y] = [3 * at, ys[at++]]
    return { x: others[i], y, w: others[i + 1], h: others[i + 2] }
  }
  return head.map(({ text, ...line }) => ({
    ...line,
    glyphs: Array.from(text, (text) => ({ text, bounds: next() })),
  }))
}
export const readTexts = () => call<number>("read_texts")
/** Reads what the first search in a paper would wait for. */
export const findPrepare = (paper_key: string) => call<void>("find_prepare", { paper_key })
/** How often a text stands on each page. */
export const findInPaper = (paper_key: string, text: string) => call<number[]>("find_in_paper", { paper_key, text })
/** The boxes of each match on a page. */
export const findOnPage = (paper_key: string, text: string, page: number) =>
  call<T.Bounds[][]>("find_on_page", { paper_key, text, page })
export const findInLibrary = (text: string) => call<T.LibraryMatches>("find_in_library", { text })

export const ocrModels = () => call<T.OcrModelView[]>("ocr_models")
/** Loads the library for GPUs, so it is only for a user who wants one. */
export const ocrGpus = () => call<T.Gpu[]>("ocr_gpus")
export const ocrChoice = () => call<T.OcrChoice>("ocr_choice")
export const ocrChoose = (choice: T.OcrChoice) => call<void>("ocr_choose", { choice })
/** Resolves when the model is here or `ocrStopFetching` ended it. `ocrModels` tells how far it is. */
/** Takes a model of a repository as `own_scans`, in place of the one before. */
export const ocrAdd = (choice: T.ModelChoice) => call<void>("ocr_add", { ...choice })
export const ocrFetch = (model: T.OcrModel) => call<void>("ocr_fetch", { model })
export const ocrStopFetching = (model: T.OcrModel) => call<void>("ocr_stop_fetching", { model })
export const ocrRemove = (model: T.OcrModel) => call<void>("ocr_remove", { model })
/** The pages of a paper that are read from their pictures. */
export const ocrPages = (paper_key: string) => call<T.ScannedPage[]>("ocr_pages", { paper_key })
/** Has a paper that has letters read from its pictures in the background. */
export const ocrReadInstead = (paper_key: string) => call<void>("ocr_read_instead", { paper_key })
/** Takes the letters of the PDF again, and forgets what was read in their place. */
export const ocrTakePrinted = (paper_key: string) => call<void>("ocr_take_printed", { paper_key })
/** Whether the letters of a paper can be seen but not copied. Only looked into when it is so on this page. */
export const pdfIsGarbled = (paper_key: string, page: number) => call<boolean>("pdf_is_garbled", { paper_key, page })
/** From then on the words of the page come out of `pdfTextLines` and the search. */
export const ocrRead = (paper_key: string, page: number, model: T.OcrModel | null) =>
  call<void>("ocr_read", { paper_key, page, model })
/** Null for a page that was read without a correction, until it is read again. */
export const ocrCorrections = (paper_key: string, page: number) =>
  call<T.CorrectedWords[] | null>("ocr_corrections", { paper_key, page })
/** Without a place for the whole paper, or else for the words whose middle crosses the area. */
export const ocrCorrect = (paper_key: string, place: T.PageArea | null, is_corrected: boolean) =>
  call<void>("ocr_correct", { paper_key, place, is_corrected })
/** What the user looks at, which is read before anything else. */
export const backgroundLook = (paper_key: string, page: number) => call<void>("background_look", { paper_key, page })
export const resourceState = () => call<T.ResourceState>("resource_state")
/** In bytes, null for the default of this computer. */
export const memoryLimit = (limit: number | null) => call<void>("memory_limit", { limit })
/** Takes a model out of memory as soon as it is not used. */
export const modelFree = (kind: T.ModelInMemory["kind"]) => call<void>("model_free", { kind })
export const backgroundState = () => call<T.BackgroundState>("background_state")
export const onBackgroundRead = (tell: (read: T.PageRead) => void) =>
  listen<T.PageRead>("background-read", ({ payload }) => tell(payload))
/** Only the MCP server is installed, without the viewer. */
export const isHeadless = () => call<boolean>("is_headless")
export const aiApps = () => call<T.AiApps>("ai_apps")
/** Changes its settings, which it reads when it starts. */
export const aiAppConnect = (app: T.AiApp, isConnected: boolean) => call<void>("ai_app_connect", { app, is_connected: isConnected })
export const mcpChoice = () => call<T.McpChoice>("mcp_choice")
export const mcpChoose = (choice: T.McpChoice) => call<void>("mcp_choose", { choice })
/** The newest first, only those before a time when one is given. */
export const mcpCalls = (before: string | null, most: number) => call<T.McpCall[]>("mcp_calls", { before, most })
/** Takes back what the call of that time did, and nothing after it. */
export const mcpUndo = (at: string) => call<void>("mcp_undo", { at })
export const mcpClear = () => call<void>("mcp_clear")
/** The models of a repository on Hugging Face, named as `owner/name` or by the address of its page. */
/** Without a purpose, every model in it. */
export const modelOffers = (repository: string, purpose: T.ModelPurpose | null) => call<T.ModelOffers>("model_offers", { repository, purpose })
/** `null` for the model the app was made with. */
export const modelChosen = (purpose: T.ModelPurpose) => call<T.ModelChoice | null>("model_chosen", { purpose })
/** The one before leaves this machine when it was chosen too. The new one is to be fetched then. */
export const modelChoose = (purpose: T.ModelPurpose, choice: T.ModelChoice) => call<void>("model_choose", { purpose, ...choice })
/** The model the app was made with, then the one of the user's choice. */
export const modelsHere = (purpose: T.ModelPurpose) => call<T.LocalModel[]>("models_here", { purpose })
export const modelUse = (purpose: T.ModelPurpose, isOwn: boolean) => call<void>("model_use", { purpose, is_own: isOwn })
export const modelRemove = (purpose: T.ModelPurpose, isOwn: boolean) => call<void>("model_remove", { purpose, is_own: isOwn })
export const translationModel = () => call<T.Presence>("translation_model")
export const translationFetch = () => call<void>("translation_fetch")
export const translationStopFetching = () => call<void>("translation_stop_fetching")
/** Loads the model, which takes seconds and a gigabyte of memory until `translationEnd`. */
export const translationStart = () => call<void>("translation_start")
export const translationEnd = () => call<void>("translation_end")
export const translationStop = () => call<void>("translation_stop")

export const apis = () => call<T.Api[]>("apis")
/** Where each is asked. Null for a server whose address is typed. */
export const apiUsage = (id: string) => call<T.ApiUse>("api_usage", { id })
export const apiBaseUrls = () => call<Record<T.ApiKind, string | null>>("api_base_urls")
export const apiPut = (api: T.ApiDraft, keys: T.ApiKeys) => call<T.Api>("api_put", { api, keys })
/** A task that used it goes back to this computer. */
export const apiRemove = (id: string) => call<void>("api_remove", { id })
/** The names of the models that a service tells. Without a key that of the stored API is taken. */
export const apiModels = (kind: T.ApiKind, base_url: string | null, key: string | null, id: string | null) =>
  call<string[]>("api_models", { kind, base_url, key, id })
/** The id of an API, or null for this computer. */
export const taskChoice = (task: T.Task) => call<string | null>("task_choice", { task })
export const taskChoose = (task: T.Task, api_id: string | null) => call<void>("task_choose", { task, api_id })
export const translationInstruction = () => call<string>("translation_instruction")
/** An empty text is that of the app again. */
export const setTranslationInstruction = (text: string) => call<void>("set_translation_instruction", { text })
export const modelsAbout = () => call<Record<T.ModelId, T.ModelAbout>>("models_about")
/** Reads the licences that are not known yet from the repositories. */
export const askLicenses = () => call<Record<T.ModelId, T.ModelAbout>>("ask_licenses")
export const modelTimes = () => call<T.ModelTime[]>("model_times")
/** All models of a task that are here without `only`. */
export const speedMeasure = (task: T.Task, only: T.ModelId | null, tell: (model: T.ModelId) => void) => call<void>("speed_measure", { task, only, told: new Channel(tell) })
export const speedStop = (task: T.Task) => call<void>("speed_stop", { task })


/** The terms that stand on a page, in the order of its text. */
export const pageTerms = (paperKey: string, page: number) => call<T.Term[]>("page_terms", { paper_key: paperKey, page })
/** The terms that come with the app. */
export const vocabularyListed = () => call<T.Word[]>("vocabulary_listed")
export const vocabulary = () => call<T.Vocabulary>("vocabulary")
/** Writes a word, in the place of `old` when there is one. */
export const vocabularyPut = (word: T.Word, old: T.Word | null) => call<T.Vocabulary>("vocabulary_put", { word, old })
export const vocabularyRemove = (word: T.Word) => call<T.Vocabulary>("vocabulary_remove", { word })
/** Puts the vocabulary at `path` in the place of what is there, and keeps it the same from now on. */
export const vocabularyLink = (path: string) => call<T.Vocabulary>("vocabulary_link", { path })
export const vocabularyUnlink = () => call<T.Vocabulary>("vocabulary_unlink")
export const vocabularyConflicts = (path: string) => call<T.VocabularyConflict[]>("vocabulary_conflicts", { path })
/** Adds the words at `path`. `decided` has the words to keep for each conflict. */
export const vocabularyTake = (path: string, decided: T.Word[]) => call<T.Vocabulary>("vocabulary_take", { path, decided })
/** Printed lines of a paper as running text, with the words put together that break at the end of a line. */
export const runningText = (paper_key: string, lines: string[]) => call<string>("running_text", { paper_key, lines })
/** Stops the translation before. Gives `false` when it was stopped itself. */
export const translate = (text: string, tell: (known: T.Translated) => void) => call<boolean>("translate", { text, told: new Channel(tell) })
/** Whether there is anything that searches by meaning. */
export const canAsk = () => call<boolean>("can_ask")
export const meaningModel = () => call<T.Presence>("meaning_model")
/** Returns when the model is here or when its fetching was stopped. */
export const meaningFetch = () => call<void>("meaning_fetch")
export const meaningStopFetching = () => call<void>("meaning_stop_fetching")
export const meaningRemove = () => call<void>("meaning_remove")
/** In one paper, or in all without a key. */
export const meaningAsk = (question: string, paper_key: string | null, most: number) =>
  call<T.Answers>("meaning_ask", { question, paper_key, most })
export const formulaModel = () => call<T.Presence>("formula_model")
/** What finds formulas, which is all that is needed here when an API reads them. */
export const formulaPlacesModel = () => call<T.Presence>("formula_places_model")
export const formulaPlacesFetch = () => call<void>("formula_places_fetch")
/** Has all formulas of a paper read anew by who is chosen now. */
export const formulaReadAgain = (paperKey: string) => call<void>("formula_read_again", { paper_key: paperKey })
export const formulaFetch = () => call<void>("formula_fetch")
export const formulaStopFetching = () => call<void>("formula_stop_fetching")
export const formulaRemove = () => call<void>("formula_remove")
/** The pages of a paper that were searched for formulas. */
export const formulaPages = (paper_key: string) => call<T.PageFormulas[]>("formula_pages", { paper_key })
export const formulaFind = (paper_key: string, page: number) => call<T.Formula[]>("formula_find", { paper_key, page })
/** Where the figures and tables of a page are, as far as the models are on this computer and the captions tell. */
export const floatAreas = (paper_key: string, page: number) => call<T.FloatArea[]>("float_areas", { paper_key, page })
/** Searches the page also when it was searched before. */
export const floatAreasAgain = (paper_key: string, page: number) => call<T.FloatArea[]>("float_areas_again", { paper_key, page })
/** The LaTeX of an area. It is kept when the area is the `bounds` of a formula. */
export const formulaRead = (paper_key: string, page: number, area: T.Bounds) =>
  call<string>("formula_read", { paper_key, page, area })

export const highlights = (paper_key: string) => call<T.Listed<T.Highlight>>("highlights", { paper_key })
let changedMarks: string[] = []

/** The ids of the marks that this window has changed since it was asked last, and the keys of papers all of whose marks it has. */
export function takeChangedMarks(): Set<string> {
  const taken = new Set(changedMarks)
  changedMarks = []
  return taken
}

/** A change of marks. What another program changes meanwhile is no change of the user. */
async function change<R>(cmd: string, args: { id?: string; paper_key?: string; input?: unknown } & Record<string, unknown>) {
  const made = await call<R>(cmd, args)
  const id = args.id ?? args.paper_key ?? (made as { id: string }).id
  changedMarks.push(id)
  return made
}

export const createHighlight = (input: T.NewHighlight) => change<T.Highlight>("create_highlight", { input })
export const setHighlightColor = (id: string, color_id: T.ColorId) => change<void>("set_highlight_color", { id, color_id })
export const setHighlightNote = (id: string, note_text: string | null) => change<void>("set_highlight_note", { id, note_text })
export const renameHighlight = (id: string, name: string) => change<void>("rename_highlight", { id, name })
export const deleteHighlight = (id: string) => change<void>("delete_highlight", { id })
export const notes = (paper_key: string) => call<T.StickyNote[]>("notes", { paper_key })
export const createNote = (input: T.NewStickyNote) => change<T.StickyNote>("create_note", { input })
export const editNote = (id: string, edit: T.StickyNoteEdit) => change<void>("edit_note", { id, edit })
export const moveNote = (id: string, position: T.Point) => change<void>("move_note", { id, position })
export const resizeNote = (id: string, w: number, h: number) => change<void>("resize_note", { id, w, h })
export const setNoteVisible = (id: string, visible: boolean) => change<void>("set_note_visible", { id, visible })
export const setAllNotesVisible = (paper_key: string, visible: boolean) =>
  change<void>("set_all_notes_visible", { paper_key, visible })
export const deleteNote = (id: string) => change<void>("delete_note", { id })
export const captures = (project_id: string, paper_key: string) => call<T.Capture[]>("captures", { project_id, paper_key })
export const createCapture = (input: T.NewCapture) => change<T.Capture>("create_capture", { input })
export const setCaptureWindow = (id: string, window: T.Bounds) => change<void>("set_capture_window", { id, window })
export const setCaptureRegion = (id: string, region: T.Bounds, window: T.Bounds) =>
  change<void>("set_capture_region", { id, region, window })
export const renameCapture = (id: string, name: string) => change<void>("rename_capture", { id, name })
export const setCaptureVisible = (id: string, visible: boolean) => change<void>("set_capture_visible", { id, visible })
export const setAllCapturesVisible = (project_id: string, paper_key: string, visible: boolean) =>
  change<void>("set_all_captures_visible", { project_id, paper_key, visible })
export const deleteCapture = (id: string) => change<void>("delete_capture", { id })
export const textBoxes = (paper_key: string) => call<T.TextBox[]>("text_boxes", { paper_key })
export const createTextBox = (input: T.NewTextBox) => change<T.TextBox>("create_text_box", { input })
export const editTextBox = (id: string, input: T.NewTextBox) => change<T.TextBox>("edit_text_box", { id, input })
export const deleteTextBox = (id: string) => change<void>("delete_text_box", { id })
export const figureEdits = (paper_key: string) => call<T.FigureEdit[]>("figure_edits", { paper_key })
/** Stores marks with the ids and times they come with, and deletes others. */
export const putMarks = (changes: T.MarkChanges) => call<void>("put_marks", { changes })
export const putFigureEdit = (changes: T.MarkChanges, id: string) => change<void>("put_marks", { changes, id })

export const paperLinks = (paper_key: string) => call<T.PaperLinks>("paper_links", { paper_key })
/** Those of the references that have any, by the id of the reference. */
export const referenceLinks = (project_id: string, paper_key: string) =>
  call<Record<string, T.PaperLinks>>("reference_links", { project_id, paper_key })
export const referencesList = (project_id: string, paper_key: string) =>
  call<T.ProjectReference[]>("references_list", { project_id, paper_key })
export const referencesForPage = (project_id: string, paper_key: string, page: number, page_count: number) =>
  call<T.ProjectReference[]>("references_for_page", { project_id, paper_key, page, page_count })
export const referencesFromOpenalex = (project_id: string, paper_key: string) =>
  call<T.ProjectReference[]>("references_from_openalex", { project_id, paper_key })
export const referenceAdd = (input: T.NewReference) => call<T.ProjectReference>("reference_add", { input })
export const referenceEdit = (id: string, edit: T.ReferenceEdit) => call<void>("reference_edit", { id, edit })
export const referenceSetPageNotation = (id: string, page_notation: string, page_count: number) =>
  call<void>("reference_set_page_notation", { id, page_notation, page_count })
export const referenceCheckNotation = (page_notation: string, page_count: number) =>
  call<T.NotationCheck>("reference_check_notation", { page_notation, page_count })
export const referenceSetHidden = (id: string, hidden: boolean) => call<void>("reference_set_hidden", { id, hidden })
export const referenceDelete = (id: string) => call<void>("reference_delete", { id })

/** The sections of `extractionView`, long before the rest of it when the PDF was not read yet. */
export const contents = (paper_key: string) => call<T.Section[]>("contents", { paper_key })
export const extractionView = (paper_key: string) => call<T.ExtractionView>("extraction_view", { paper_key })

export const openalexStatus = () => call<T.OpenAlexStatus>("openalex_status")
/** What OpenAlex itself says is left today for the key. Asking costs nothing. */
export const openalexBudget = () => call<T.OpenAlexBudget>("openalex_budget")
export const openalexSetKey = (key: string) => call<void>("openalex_set_key", { key })
export const openalexClearKey = () => call<void>("openalex_clear_key")
export const openalexCheckKey = (key: string) => call<void>("openalex_check_key", { key })
export const searchWorks = (query: T.WorkQuery) => call<T.WorkSearch>("search_works", { query })
export const venuesCalled = (typed: string) => call<T.FoundVenue[]>("venues_called", { typed })
export const paperAt = (address: string) => call<T.FoundPaper>("paper_at", { address })
export const isAddress = (text: string) => call<boolean>("is_address", { text })
export const worksTitledSo = (typed: string) => call<T.CalledWork[]>("works_titled_so", { typed })
export const modelRepositories = (text: string) => call<string[]>("model_repositories", { text })
export const arxivFetch = (arxiv_id: string) => call<T.LocalPaper>("arxiv_fetch", { arxiv_id })
export const openalexResolveReferences = (paper_key: string) =>
  call<T.ExtractionView>("openalex_resolve_references", { paper_key })
export const openalexResolveHeldPaper = (paper_key: string) =>
  call<T.PromotionOutcome>("openalex_resolve_held_paper", { paper_key })
export const openalexPromotePending = () => call<T.PromotionOutcome[]>("openalex_promote_pending")
export const openalexLearnDates = () => call<boolean>("openalex_learn_dates")

export const fetchPlan = (paper_key: string) => call<T.FetchPlan>("fetch_plan", { paper_key })
export const fetchReference = (paper_key: string) => call<T.FetchOutcome>("fetch_reference", { paper_key })


export const settingsGet = () => call<T.Settings>("settings_get")
export const settingsUpdate = (patch: T.SettingsPatch) => call<T.Settings>("settings_update", { patch })
export const openalexKeyStatus = () => call<T.KeyStatus>("openalex_key_status")
export const semanticScholarUse = () => call<T.SemanticScholarUse>("semantic_scholar_use")
export const semanticScholarKeyStatus = () => call<T.KeyStatus>("semantic_scholar_key_status")
export const setSemanticScholarKey = (key: string) => call<void>("set_semantic_scholar_key", { key })
export const clearSemanticScholarKey = () => call<void>("clear_semantic_scholar_key")
export const checkSemanticScholarKey = (key: string) => call<void>("check_semantic_scholar_key", { key })
export const storageState = () => call<T.StorageState>("storage_state")
export const storageSet = (storage: T.Storage) => call<void>("storage_set", { storage })
/** Answers at once. `onStorage` hears what happens. */
export const storageBackUp = () => call<void>("storage_back_up")
/** Removes the PDF from this computer. `loses_it` when Notion does not have it. */
export const storageRemove = (paper_key: string, loses_it: boolean) => call<void>("storage_remove", { paper_key, loses_it })
export const onStorage = (tell: (event: T.StorageEvent) => void) => listen<T.StorageEvent>("storage", ({ payload }) => tell(payload))
export const notionAddWorkspace = (token: string) => call<T.Workspace>("notion_add_workspace", { token })
export const notionRemoveWorkspace = (id: string) => call<void>("notion_remove_workspace", { id })
export const notionPages = (workspace_id: string, title: string) => call<T.NotionPage[]>("notion_pages", { workspace_id, title })
export const notionIsPageEmpty = (workspace_id: string, page_id: string) => call<boolean>("notion_is_page_empty", { workspace_id, page_id })
/** Asks Notion what the workspace and the page are called now. */
export const notionLookUpNames = () => call<void>("notion_look_up_names")
export const notionConnect = (workspace_id: string, page_id: string | null, title: string, columns: Partial<Record<T.NotionField, string>>) =>
  call<T.NotionConnection>("notion_connect", { workspace_id, page_id, title, columns })
/** Lets a paper go to Notion too, with the next backup. */
export const notionWant = (paper_key: string) => call<void>("notion_want", { paper_key })
export const exportFonts = () => call<T.InstalledFont[]>("export_fonts")
/** From the page that is printed: what stands on its sheets, or why it cannot be printed. */
export const notesDrawn = (drawn: { ids: string[]; width: number; height: number } | null, error: string | null) =>
  call<void>("notes_drawn", { drawn, error })
export const exportPdf = (paper_key: string, destination: string, mode: T.ExportMode) =>
  call<void>("export_pdf", { paper_key, destination, mode })
