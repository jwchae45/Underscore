// Mirrors of the serde shapes underscore-core sends across the Tauri bridge. Field names are
// snake_case exactly as Rust serialises them; every tagged enum names its tag field.

export interface Bounds { x: number; y: number; w: number; h: number }
export interface Point { x: number; y: number }
export interface PageSize { page: number; width: number; height: number }

export interface ErrorDto { code: string; message: string; values?: Record<string, string> }

export type Location =
  | { state: "ready"; papers_dir: string }
  | { state: "needs_folder" }
  | { state: "move_interrupted"; target: string; reason: string; can_abandon: boolean }
  | { state: "fault"; reason: string }

export interface FolderInspection {
  papers_dir: string
  usable: boolean
  problem: string | null
  warnings: string[]
}
export interface FolderChoice { papers_dir: string; moved_files: number }
/** What an empty setting stands for. */
export interface Defaults {
  palette: Palette
  note_font_pt: number
}
export interface AppInfo { version: string; platform: string; defaults: Defaults }

export interface PaperIdentity {
  doi: string | null
  arxiv_id: string | null
  title: string | null
  authors: string[]
  year: number | null
  venue: string | null
}
export interface LocalPaper {
  paper_key: string
  is_local_only: boolean
  identity: PaperIdentity
  imported_at: string
}
export interface ImportedPaper { paper: LocalPaper; already_held: boolean }
export interface PaperView {
  paper_key: string
  pages: PageSize[]
  /** The space between two pages of the column that notes are placed in, in points. */
  page_gap: number
  local: LocalPaper | null
  /** What is kept of an earlier reading. */
  extraction: ExtractionView | null
  /** The PDF was not read yet, or by an older version: `extractionView` has more to say. */
  needs_reading: boolean
}

export type ProjectStatus = "planned" | "reading" | "done"
export interface Project {
  id: string
  root_paper_key: string
  name: string
  title: string | null
  authors: string[]
  year: number | null
  /** As `2026-02`. Null when the month is not known. */
  published: string | null
  venue: string | null
  venue_short: string | null
  status: ProjectStatus
  /** In the order the tags were made. */
  tag_ids: string[]
  highlight_count: number
  note_count: number
  opened_at: string | null
  created_at: string
  updated_at: string
}
/** Of the root paper. */
export interface ProjectDetails {
  title: string
  authors: string[]
  year: number | null
  venue: string | null
  doi: string | null
  arxiv_id: string | null
  /** Null until the paper is identified. */
  openalex_id: string | null
}
export interface Tag { id: string; name: string }
export interface ProjectTab {
  id: string
  project_id: string
  paper_key: string
  title: string | null
  /** What the user calls it, null for the title of the paper. */
  name: string | null
  /** Where it was left, y in points of the page. */
  place: { page: number; y: number } | null
  tab_order: number
  is_active: boolean
}
export interface OpenedProject { project: Project; tabs: ProjectTab[] }


export interface Glyph { text: string; bounds: Bounds }
/** Which way a line reads on the page. */
export type Direction = "right" | "down" | "left" | "up"
export interface TextLine { bounds: Bounds; direction: Direction; glyphs: Glyph[] }
export interface Excerpt { page: number; before: string; match: string; after: string }
export interface PaperMatches { paper_key: string; title: string | null; count: number; first: Excerpt[] }
export interface LibraryMatches { papers: PaperMatches[]; unread: number }


export type ColorId = "H1" | "H2" | "H3" | "H4" | "H5"
export const COLOR_IDS: ColorId[] = ["H1", "H2", "H3", "H4", "H5"]
export type Nib = "round" | "square"
export interface Pen { weight: number; nib: Nib }
export type HighlightShape =
  | { kind: "text"; quads: Bounds[] }
  | { kind: "area"; rect: Bounds }
  | { kind: "freeform"; path: Point[]; pen: Pen }
export type Highlight = HighlightShape & {
  id: string
  paper_key: string
  page: number
  color_id: ColorId
  /** Only areas and pen strokes have one. */
  name: string | null
  note_text: string | null
  created_at: string
  updated_at: string
}
export type NewHighlight = HighlightShape & { paper_key: string; page: number; color_id: ColorId }
export interface StickyNote {
  id: string
  paper_key: string
  x: number
  y: number
  w: number
  h: number
  title: string
  color_id: ColorId
  body: string
  visible: boolean
  created_at: string
  updated_at: string
}
export interface NewStickyNote {
  paper_key: string
  x: number
  y: number
  w?: number | null
  h?: number | null
  color_id?: ColorId | null
}
export interface StickyNoteEdit { title: string; color_id: ColorId; body: string }
export interface Capture {
  id: string
  project_id: string
  paper_key: string
  page: number
  region: Bounds
  window: Bounds
  name: string
  visible: boolean
  created_at: string
  updated_at: string
}
export interface NewCapture { project_id: string; paper_key: string; page: number; region: Bounds; window: Bounds }
/** What the user made of a region of an image: `original` as it was read, null for a new one, and `rect` as it is now, null when it is none. */
export interface FigureEdit {
  id: string
  paper_key: string
  page: number
  original: Bounds | null
  rect: Bounds | null
  created_at: string
}
/** Text that the user wrote onto a page. `rect` is in points of the page, the lines break at its width, and without a `color` it is black. */
export interface TextBox {
  id: string
  paper_key: string
  page: number
  rect: Bounds
  text: string
  /** The text is the LaTeX of one formula, whose lines do not break. */
  is_formula: boolean
  size_pt: number
  /** `#rrggbb`. */
  color: string | null
  created_at: string
  updated_at: string
}
export type NewTextBox = Omit<TextBox, "id" | "created_at" | "updated_at">
export interface MarkChanges {
  highlights: Highlight[]
  notes: StickyNote[]
  captures: Capture[]
  deleted_highlights: string[]
  deleted_notes: string[]
  deleted_captures: string[]
  figure_edits: FigureEdit[]
  deleted_figure_edits: string[]
  text_boxes: TextBox[]
  deleted_text_boxes: string[]
}
export interface Listed<T> { items: T[]; skipped: number }


export interface Author { position: string; name: string }
export type ReferenceOrigin = "pdf" | "openalex" | "user"
export type ReferenceKind =
  | "conference" | "journal" | "preprint" | "book" | "chapter" | "thesis" | "report" | "dataset" | "software" | "web"
export interface ProjectReference {
  id: string
  project_id: string
  paper_key: string
  title: string
  authors: Author[]
  year: number | null
  openalex_id: string | null
  doi: string | null
  kind: ReferenceKind | null
  venue: string | null
  /** What the venue is called in short, null when that is not known. */
  venue_short: string | null
  url: string | null
  is_parsed: boolean
  page_notation: string
  origin: ReferenceOrigin
  is_hidden: boolean
  source_ordinal: number | null
  created_at: string
  updated_at: string
}
export type PrimaryStorage = "computer" | "notion"
export interface Storage {
  /** Every paper is kept in Notion too when it is `notion`. */
  primary: PrimaryStorage
  /** Papers that Notion has too leave this computer beyond `capacity`. Counts only while every paper is kept in Notion. */
  is_limited: boolean
  /** How many bytes the PDFs on this computer may take. */
  capacity: number
  /** How many of the papers opened most often stay beside those opened lately. */
  often: number
  removes_only_kept: boolean
}
export interface Workspace { id: string; name: string }
export interface NotionPage { id: string; title: string }
export type NotionField = "status" | "title" | "url" | "file" | "tags" | "venue" | "year" | "authors"
/** `page` is the title of the page that the database is on, null before it was asked for. */
export interface NotionConnection { workspace: Workspace; page: string | null; url: string; limit: number }
export interface StoredPaper { paper_key: string; title: string; bytes: number }
export interface BackupProgress {
  title: string
  papers_done: number
  papers: number
  bytes_done: number
  bytes: number
  seconds_left: number | null
}
export interface StorageState {
  storage: Storage
  workspaces: Workspace[]
  connection: NotionConnection | null
  progress: BackupProgress | null
  /** Too large for the workspace, so they stay on this computer. */
  refused: StoredPaper[]
  bytes_here: number
  papers_here: number
  papers_in_notion: number
}
export type StorageEvent =
  | ({ kind: "progress" } & BackupProgress)
  | { kind: "backed_up"; papers: number; refused: StoredPaper[] }
  | { kind: "failed"; error: ErrorDto }
  /** `only_here` is not in Notion. `kept` is, but it was read lately or often. */
  | { kind: "full"; only_here: StoredPaper; kept: StoredPaper | null }
  | { kind: "changed" }
/** Addresses that the authors of a paper name, on GitHub and elsewhere. */
export interface PaperLinks { repository: string | null; site: string | null }
export interface NewReference {
  project_id: string
  paper_key: string
  title: string
  authors?: Author[]
  year?: number | null
  openalex_id?: string | null
  doi?: string | null
  page_notation?: string
}
export interface ReferenceEdit {
  title: string
  authors: Author[]
  year: number | null
  openalex_id: string | null
  doi: string | null
}
export type NotationError = "malformed" | "out_of_range" | "reversed_range" | "duplicate"
export interface NotationCheck {
  ok: boolean
  error: NotationError | null
  message: string | null
  display: string | null
}


export interface CitationBox { page: number; bounds: Bounds }
export interface CitationLocation {
  reference_ordinal: number
  /** Where it starts. */
  page: number
  sequence: number
  /** Several when its parts are links of their own or it goes on in the next line. None for the 4 of a printed "[3-5]". */
  boxes: CitationBox[]
}
export interface CitedWork { openalex_id: string; title: string | null; authors: Author[]; year: number | null }
export interface Reference {
  ordinal: number
  raw_string: string
  doi: string | null
  arxiv_id: string | null
  cited: CitedWork | null
  /** What its text says, null when it does not fit the style of the list. */
  parsed: ParsedEntry | null
}
export interface ParsedEntry {
  title: string
  authors: Author[]
  year: number | null
  venue: string | null
  url: string | null
  kind: ReferenceKind | null
}
export interface Section { title: string; level: number; page: number; y: number }
export interface Figure { page: number; bounds: Bounds }
export interface DocumentLink {
  kind: "figure" | "table" | "equation" | "algorithm"
  page: number
  bounds: Bounds
  /** What stands there, such as "3" or "Figure 3". */
  printed: string
  target: { page: number; y: number }
}
/** `start` is the first line of its caption without the label. */
export interface Float { kind: "figure" | "table"; label: string; start: string; target: { page: number; y: number } }
export interface ExtractionOutputs {
  bibliography: Reference[]
  citation_locations: CitationLocation[]
  sections: Section[]
  figures: Figure[]
  links: DocumentLink[]
  floats: Float[]
}
export type ResolutionState = "not_attempted" | "interrupted" | "completed"
export interface ExtractionView {
  outputs: ExtractionOutputs
  error: string | null
  resolution: ResolutionState
  resolution_error_code: string | null
  needs_resolution: boolean
}


export interface WorkSummary {
  openalex_id: string
  title: string | null
  year: number | null
  doi: string | null
  is_oa: boolean
  oa_status: string | null
  license: string | null
  redistributable: boolean
  cited_by_count: number
  authors: Author[]
}
export interface WorkQuery {
  title: string | null
  author: string | null
  venue: string | null
  venue_id: string | null
  year_from: number | null
  year_to: number | null
}
export type FoundPaper = { kind: "work"; work: WorkSummary } | { kind: "arxiv"; paper: PaperIdentity & { arxiv_id: string } }
/** `authors` are the first ones, as one text. */
export interface CalledWork {
  openalex_id: string
  title: string
  authors: string | null
}
/** One without an id is found by its short name. */
export interface FoundVenue {
  id: string | null
  name: string | null
  short: string | null
}
export interface FoundWork {
  openalex_id: string
  title: string | null
  authors: Author[]
  year: number | null
  venue: string | null
  venue_short: string | null
  cited_by_count: number
  is_oa: boolean
  is_held: boolean
}
/** `venues` are the places that the venue of the query was taken for. */
export interface WorkSearch { works: FoundWork[]; venues: string[] }
export interface LedgerDay { day: string; credits_spent: number; usd_spent: number; requests: number }
export interface OpenAlexStatus {
  configured: boolean
  fault: string | null
  base_url: string
  today: LedgerDay
  exhausted_for_seconds: number | null
  reported_reset_seconds: number | null
}
/** What this library asked for, as Semantic Scholar does not tell how much a key was used. */
export interface SemanticScholarUse { requests_today: number; papers_asked: number }
export interface OpenAlexBudget { daily_usd: number; remaining_usd: number; resets_in_seconds: number }
export type PromotionOutcome =
  | { kind: "promoted"; from: string; to: string; work: WorkSummary }
  | { kind: "already_resolved"; paper_key: string }
  | { kind: "no_identity"; paper_key: string }
  | { kind: "described"; paper_key: string }
  | { kind: "not_found"; paper_key: string }

export type JobStatus = "done" | "no_oa" | "error"
export type NoOaReason = "work_is_closed" | "no_oa_location_carries_a_pdf_url"
export interface DownloadJob {
  paper_key: string
  status: JobStatus
  source: string | null
  last_error: string | null
  no_oa_reason: NoOaReason | null
  delivered_license: string | null
  pdf_sha256: string | null
  updated_at: string
}
export type FetchPlan =
  | { kind: "already_held" }
  | { kind: "in_flight" }
  | { kind: "fetch" }
export type FetchOutcome =
  | { kind: "already_held" }
  | { kind: "in_flight" }
  | { kind: "fetched"; job: DownloadJob }
  | { kind: "no_oa"; job: DownloadJob; reason: NoOaReason }
  | { kind: "failed"; job: DownloadJob; why: DownloadFailure | null }
/** `reason` is in English, for what the kinds do not tell. */
export type DownloadFailure = { host: string; reason: string } & (
  | { kind: "unreached" }
  | { kind: "status"; status: number }
  | { kind: "not_pdf" }
  | { kind: "other" }
)


export type Palette = Record<ColorId, string>
export interface Settings {
  palette: Palette
  widget_order: string | null
  sidebar_arrangement: string | null
  appearance: string | null
  paper_rendering: string | null
  export_font: string | null
  /** The size of the text in notes, on the page and in an exported file. */
  note_font_pt: number
  /** Whether papers are read in the background also without a power supply. */
  background_on_battery: boolean
  openalex_base_url: string
}
/** Every field optional; an empty string, or null for a number, clears the stored value. */
export interface SettingsPatch {
  palette?: Partial<Palette>
  widget_order?: string
  sidebar_arrangement?: string
  appearance?: string
  paper_rendering?: string
  export_font?: string
  note_font_pt?: number
  background_on_battery?: boolean
  openalex_base_url?: string
}
/** A page of which more is known now, or that could not be read. */
export interface PageRead {
  paper_key: string
  page: number
  kind: "scan" | "places" | "meanings" | "formulas"
  error: ErrorDto | null
}
/** Whether AI apps may use the library on this machine. */
export interface McpChoice {
  is_on: boolean
  /** For how many days calls are kept, 0 for none and null for ever. */
  log_days: number | null
  /** The names of the tools that no AI app may call. */
  denied: string[]
}
export type AiApp = "claude_desktop" | "codex" | "copilot" | "cursor" | "gemini_cli" | "windsurf"
export interface AiApps {
  /** The program of the MCP server, which an AI app starts itself. */
  program: string
  /** What most AI apps take in their settings. */
  settings: string
  /** Only one that is here, as it has run on this computer, can be connected. */
  known: { app: AiApp; name: string; is_here: boolean; is_connected: boolean }[]
}
/** A tool that an AI app called. */
export interface McpCall {
  /** When it ended, in UTC. */
  at: string
  /** The name the AI app gives itself. */
  app: string | null
  tool: string
  arguments: Record<string, unknown>
  error: string | null
  milliseconds: number
  undo: "impossible" | "possible" | "done"
}
export type ModelPurpose = "formulas" | "meanings" | "translation"

export interface ModelChoice {
  repository: string
  file: string
}

export interface ModelOffers {
  repository: string
  license: string | null
  /** The smallest first. */
  models: { file: string; bytes: number }[]
}

/** What is known of a translation while it is written: all of the text so far, or a term of the list that the text has. */
export type Translated =
  | { kind: "text"; text: string }
  | {
      kind: "term"
      /** Which word of the text it begins at. */
      at: number
      /** As it is written in the vocabulary of the user or in the list. */
      word: Word
    }
/** `at` is which word of the text it begins at. */
export interface Term { at: number; word: Word }
export interface Word {
  english: string
  /** `english (sound)` for a term that stays English in a translation. */
  korean: string
  is_starred: boolean
}
export interface Vocabulary {
  words: Word[]
  /** The file outside of the papers folder that is kept the same. */
  link: { path: string; state: "same" | "differs" | "missing" } | null
}
/** A term that two vocabularies translate differently. */
export interface VocabularyConflict {
  own: Word[]
  other: Word[]
}
/** Printed lines that may answer a question. */
export interface Passage {
  paper_key: string
  title: string | null
  page: number
  text: string
  /** The boxes of the lines in points. */
  bounds: Bounds[]
}
export interface Answers {
  /** The closest to the question first. */
  passages: Passage[]
  /** The papers that were not looked through, or not whole, as not all of their pages are read for this yet. */
  unread: number
}
export interface ModelInMemory {
  kind: "scans" | "meanings" | "formulas" | "translation"
  state: "no" | "yes" | "working"
  /** The size of its files, 0 for the one that comes with the app. */
  bytes: number
}
export interface ResourceState {
  /** How many bytes the models may fill together. */
  limit: number
  default_limit: number
  /** In bytes. Null where the operating system is not asked. */
  memory: { now: number; peak: number } | null
  /** Those that are on this computer. */
  models: ModelInMemory[]
}
export interface BackgroundState {
  /** The paper that is being read. */
  paper_key: string | null
  kind: PageRead["kind"] | null
  pages_left: number
  /** It waits for the power to be back. */
  is_saving_energy: boolean
  is_saving_memory: boolean
}
export type ApiKind = "openai" | "claude" | "gemini" | "openai_compatible" | "deepl" | "google" | "papago" | "openalex" | "semantic_scholar"
/** What a model does in the app. */
export type Task = "translation" | "formulas" | "meanings" | "scans"
export interface ApiDraft {
  /** Null for a new one. */
  id: string | null
  kind: ApiKind
  name: string
  /** Only where it can be another one. */
  base_url: string | null
  /** Null for what has no models to choose from. */
  model: string | null
}
export interface Api extends ApiDraft {
  id: string
  has_key: boolean
  /** What it can be chosen for. */
  tasks: Task[]
  /** How long its vectors are, once it has made some. */
  dimensions: number | null
}
/** Null is what no answer told. */
export interface ApiSpent { requests: number; input_tokens: number | null; output_tokens: number | null; characters: number | null }
export interface ApiUse {
  today: ApiSpent
  all: ApiSpent
  by_task: (ApiSpent & { task: Task; model: string })[]
}
/** Papago has an id and a secret, all others a key. What is left out stays as it is. */
export type ApiKeys = Partial<Record<"key" | "id" | "secret", string>>
export type ModelId = OcrModel | "formulas" | "formula_places" | "meanings" | "translation" | "own_formulas" | "own_meanings" | "own_translation"
export interface ModelAbout {
  /** As its repository is called. */
  name: string
  /** As `owner/name`. */
  repository: string
  /** Null until it was read from there. */
  license: string | null
  /** How long the vectors for the search by meaning are. */
  dimensions: number | null
}
/** How long a model took the last time. */
export interface ModelTime {
  task: Task
  /** Null for a model on this computer. */
  api_id: string | null
  model: string
  ttft_ms: number | null
  /** For a formula, or a page for the search by meaning and for scans. */
  latency_ms: number | null
  /** Of the text that was written, or read for the search by meaning, counted alike for all models. Null until it was measured or used. */
  tokens_per_second: number | null
  /** Whether that was measured, and not taken from its uses. */
  is_measured: boolean
}
export interface KeyStatus { configured: boolean; fault: string | null }
export type ExportMode = "flatten" | "ocg"
export interface InstalledFont { id: string; name: string }

/** `own_scans` is the one of the user's choice. */
export type OcrModel = "tiny" | "small" | "korean" | "own_scans"
/** Whether a model is on this computer. */
export interface Presence {
  state: "ready" | "missing" | "fetching"
  /** How much of `bytes` has arrived while it is fetched. */
  bytes_here: number
  /** How much is fetched for it, 0 for what comes with the app. */
  bytes: number
}
/** `size` counts all its files, also those that come with the app. */
export interface OcrModelView extends Presence { model: OcrModel; size: number }
/** `chosen` is null for the one the app was made with. */
export interface LocalModel extends Presence { chosen: ModelChoice | null; is_used: boolean }
/** A formula in the picture of a page. Its LaTeX is null until it is read. */
export interface Formula { bounds: Bounds; is_display: boolean; latex: string | null }
/** A figure or table with its caption. `label` is that of its `Float`. */
export interface FloatArea {
  kind: Float["kind"]
  label: string
  /** The rest of the first line of the caption. */
  start: string
  y: number
  /** With its caption. Null when the captions of the page do not tell what belongs to which. */
  bounds: Bounds | null
}
export interface PageFormulas { page: number; formulas: Formula[] }
export interface Gpu { name: string; index: number | null }
/** Of this machine, not of the library. Without a GPU the processor reads. */
export interface OcrChoice { model: OcrModel; gpu: Gpu | null }
/** A page without letters in its PDF, and what it was read with last. */
/** `model` names what has read it, here or through an API. Null while it is not read. */
/** `is_instead` when the PDF has letters for the page too. */
export interface ScannedPage { page: number; model: string | null; is_instead: boolean }
/** Words of a scanned page that the correction reads in another way than the model. */
export interface CorrectedWords { bounds: Bounds; read: string; corrected: string; applies: boolean }
export interface PageArea { page: number; area: Bounds }
