import { create } from "zustand"
import type { SetupStep } from "@/components/setup/setup-frame"
import { hasRoomForTwo, readAhead, usePaneStore, type Pane } from "./reader-store"
import { isKeptLeft, paneForNew } from "./tab-groups"
import * as api from "@/lib/api"
import { fetchPdf, pickPdf } from "@/lib/pdf-files"
import { loadPrefs, savePrefs } from "@/lib/prefs"
import { isToolHidden, type WidgetId } from "@/lib/sidebar"
import type { Api, AppInfo, Location, ModelAbout, ModelId, OcrModelView, Passage, Presence, Project, ProjectTab, PromotionOutcome, Settings, Tag, Task } from "@/lib/types"

export type SettingsSection =
  | "general"
  | "reader"
  | "sidebar"
  | "storage"
  | "apis"
  | "glossary"
  | "models"
  | "performance"
  | "mcp"
  | "shortcuts"
  | "developer"

/** A cited work on its way to a tab of its own. */
export interface Opening {
  /** Null when nobody knows which work it is. */
  workId: string | null
  title: string
  /** The side its tab will be on. */
  pane: Pane
  /** Why it was given up; null while its PDF is being fetched. It stays until it is dismissed or tried again. */
  error: unknown
}

/** What a cited work is called where it is opened from. */
export interface CitedAs {
  /** Null when nobody knows which work it is. */
  workId: string | null
  title: string
}

/** `index` counts the places where the text stands in the paper. A `passage` was found by what it means instead. */
export interface ToFind {
  text: string
  index: number
  passage?: Passage
}

interface AppState {
  info: AppInfo | null
  /** Only the MCP server was installed, without the viewer. */
  isHeadless: boolean
  /** Null until the app has started. */
  location: Location | null
  bootError: unknown
  settings: Settings | null
  projects: Project[]
  tags: Tag[]
  project: Project | null
  tabs: ProjectTab[]
  openings: Opening[]
  /** Grows when a service key is stored, so that an open paper is looked up again. */
  keysStored: number
  contentsOpen: boolean
  rightPanel: WidgetId | null
  /** The step that the setup opens with; null while it is closed. */
  setupFrom: SetupStep | null
  settingsSection: SettingsSection | null
  /** The id of the part of a section to begin at. */
  settingsPart: string | null
  ingestOpen: boolean
  exportOpen: boolean

  boot: () => Promise<void>
  /** Reads where the papers folder is, and what it holds once it is open. */
  refreshLocation: () => Promise<void>
  refreshProjects: () => Promise<void>
  /** Reads what another program may have changed: the projects, and which papers the open one has. */
  refreshLibrary: () => Promise<void>
  /** Looks up the papers that wait for their Work ID and carries the open project along. */
  identifyPending: () => Promise<void>
  /** The papers whose title is looked up right now, by their keys. */
  identifying: string[]
  /** Looks up a paper that was just added, once its project is open. Without an answer it keeps the name of its file. */
  identify: (paperKey: string, opening: Promise<void>) => Promise<void>
  keyStored: () => Promise<void>
  /** The models that read scanned pages, once they were asked for. */
  ocrModels: OcrModelView[]
  refreshOcrModels: () => Promise<void>
  /** What has to be here for formulas to be read: all of the model, or the part that finds them for an API. */
  formulaModel: Presence | null
  refreshFormulaModel: () => Promise<void>
  /** What finds passages by what they mean. */
  meaningModel: Presence | null
  /** Whether a question can be asked now, here or through an API. */
  canAsk: boolean
  refreshMeaningModel: () => Promise<void>
  /** What translates English into Korean. */
  translationModel: Presence | null
  refreshTranslationModel: () => Promise<void>
  /** The services that the app may ask. */
  apis: Api[]
  /** The id of the API that does a task, or null for a model on this computer. */
  taskChoices: Record<Task, string | null>
  /** What the repositories of the models say, once they were asked for. */
  modelsAbout: Record<ModelId, ModelAbout> | null
  refreshApis: () => Promise<void>
  /** Reads the licences that are not known yet. */
  askLicenses: () => Promise<void>
  /** Everything about the models for a task. */
  refreshTask: (task: Task) => Promise<void>
  setSettings: (settings: Settings) => void
  /** What the find bar of the paper that opens next starts with. */
  toFind: ToFind | null
  /** Opens a paper of the library at a place of a text: in the project that had it last, or in one of its own. */
  openFound: (paperKey: string, toFind: ToFind) => Promise<void>
  /** Gives it once. */
  takeToFind: () => ToFind | null
  openProject: (id: string) => Promise<void>
  closeProject: () => void
  renameProject: (id: string, name: string) => Promise<void>
  setTabs: (tabs: ProjectTab[]) => void
  /** Remembers where a paper is read. */
  leaveAt: (tabId: string, place: { page: number; y: number }) => Promise<void>
  /** Opens a cited work in a tab of the open project, fetching its PDF first when it is not held. */
  /** `besides` puts it next to the paper that is read when there is room for two. */
  openWork: (cited: CitedAs, besides?: boolean) => Promise<void>
  /** The same with a PDF that the user has, for a work without an open-access copy. */
  openWorkFrom: (cited: CitedAs) => Promise<void>
  /** Opens a cited work once `hold` has its PDF in the papers folder. */
  bring: (cited: CitedAs, hold: (workId: string) => Promise<unknown>, besides?: boolean) => Promise<void>
  dismiss: (opening: Opening) => void
  setContentsOpen: (open: boolean) => void
  setRightPanel: (panel: WidgetId | null) => void
  openSetup: (from: SetupStep) => void
  closeSetup: () => void
  openSettings: (section?: SettingsSection, part?: string) => void
  closeSettings: () => void
  setIngestOpen: (open: boolean) => void
  /** The project whose paper is edited in the window over everything. */
  edited: Project | null
  setEdited: (project: Project | null) => void
  setExportOpen: (open: boolean) => void
}

const prefs = loadPrefs()

const openedAt = (projects: Project[], tab: ProjectTab) => projects.find((p) => p.id === tab.project_id)?.opened_at ?? ""

const isNews = ({ kind }: PromotionOutcome) => kind === "promoted" || kind === "described"

/** The papers have other keys and titles now, those of the open project too. */
async function showPromoted(get: () => AppState, set: (state: Partial<AppState>) => void) {
  await get().refreshProjects()
  const id = get().project?.id
  if (!id) return
  const [project, tabs] = await Promise.all([api.projectGet(id), api.projectTabs(id)])
  if (get().project?.id === id) set({ project, tabs })
}

const TASKS: Task[] = ["translation", "formulas", "meanings", "scans"]

export const useAppStore = create<AppState>((set, get) => ({
  info: null,
  isHeadless: false,
  location: null,
  bootError: null,
  settings: null,
  projects: [],
  toFind: null,
  edited: null,
  tags: [],
  project: null,
  tabs: [],
  openings: [],
  identifying: [],
  ocrModels: [],
  formulaModel: null,
  meaningModel: null,
  canAsk: false,
  translationModel: null,
  apis: [],
  taskChoices: { translation: null, formulas: null, meanings: null, scans: null },
  modelsAbout: null,
  keysStored: 0,
  contentsOpen: prefs.contentsOpen,
  rightPanel: prefs.rightPanel,
  setupFrom: null,
  settingsSection: null,
  settingsPart: null,
  ingestOpen: false,
  exportOpen: false,

  boot: async () => {
    set({ bootError: null })
    try {
      const [info, isHeadless] = await Promise.all([api.appInfo(), api.isHeadless(), get().refreshLocation()])
      set({ info, isHeadless })
    } catch (error) {
      set({ bootError: error })
    }
  },

  refreshLocation: async () => {
    const location = await api.location()
    if (location.state !== "ready") {
      set({ location, settings: null, projects: [], tags: [], settingsSection: null })
      get().closeProject()
      return
    }
    const [settings, projects, tags] = await Promise.all([
      api.settingsGet(),
      api.projectsList(),
      api.tags(),
    ])
    set({ location, settings, projects, tags })
    void get().identifyPending()
    void get().refreshFormulaModel().catch(() => {})
    void get().refreshMeaningModel().catch(() => {})
    void get().refreshTranslationModel().catch(() => {})
    void get().refreshApis().catch(() => {})
    void api.readTexts().catch(() => {})
  },

  refreshProjects: async () => {
    const [projects, tags] = await Promise.all([api.projectsList(), api.tags()])
    set({ projects, tags })
    // What is new or was changed goes to Notion too, when papers are kept there.
    void api.storageBackUp().catch(() => {})
  },

  refreshLibrary: async () => {
    const { settings, project, tabs } = get()
    if (!settings) return
    if (!project) return get().refreshProjects()
    const [now, tabsNow] = await Promise.all([api.projectGet(project.id), api.projectTabs(project.id)])
    // The user was faster, and what was read may be older than what they did.
    if (get().project !== project || get().tabs !== tabs) return
    if (!now) return get().closeProject()
    set({ project: now, tabs: tabsNow })
    await get().refreshProjects()
  },

  identifyPending: async () => {
    if ((await api.openalexPromotePending()).some(isNews)) await showPromoted(get, set)
    if (await api.openalexLearnDates()) await get().refreshProjects()
  },

  identify: async (paperKey, opening) => {
    set((s) => ({ identifying: [...s.identifying, paperKey] }))
    try {
      await opening
      const outcome = await api.openalexResolveHeldPaper(paperKey)
      if (!isNews(outcome)) return
      const wasOpen = get().project
      await showPromoted(get, set)
      // The work had a project already, and the one just made is gone.
      if (outcome.kind === "promoted" && wasOpen && !get().project) await get().openProject((await api.projectStart(outcome.to)).id)
    } catch {
      // It is asked again when a key is stored and when the app starts.
    } finally {
      set((s) => ({ identifying: s.identifying.filter((key) => key !== paperKey) }))
    }
  },

  keyStored: async () => {
    await get().identifyPending()
    set((s) => ({ keysStored: s.keysStored + 1 }))
  },

  setSettings: (settings) => set({ settings }),

  refreshOcrModels: async () => set({ ocrModels: await api.ocrModels() }),
  refreshFormulaModel: async () => {
    const isOnline = (await api.taskChoice("formulas")) !== null
    set({ formulaModel: await (isOnline ? api.formulaPlacesModel() : api.formulaModel()) })
  },
  refreshMeaningModel: async () => {
    const [meaningModel, canAsk] = await Promise.all([api.meaningModel(), api.canAsk()])
    set({ meaningModel, canAsk })
  },
  refreshTranslationModel: async () => set({ translationModel: await api.translationModel() }),
  refreshApis: async () => {
    const [apis, modelsAbout, ...choices] = await Promise.all([api.apis(), api.modelsAbout(), ...TASKS.map(api.taskChoice)])
    set({ apis, modelsAbout, taskChoices: Object.fromEntries(TASKS.map((task, i) => [task, choices[i]])) as Record<Task, string | null> })
  },
  askLicenses: async () => set({ modelsAbout: await api.askLicenses() }),
  refreshTask: async (task) => {
    const { refreshTranslationModel, refreshFormulaModel, refreshMeaningModel, refreshOcrModels, refreshApis } = get()
    const refresh = { translation: refreshTranslationModel, formulas: refreshFormulaModel, meanings: refreshMeaningModel, scans: refreshOcrModels }[task]
    await Promise.all([refresh(), refreshApis()])
  },

  openFound: async (paperKey, toFind) => {
    const { projects, openProject } = get()
    const all = await Promise.all(projects.map((project) => api.projectTabs(project.id)))
    const tab = all
      .flat()
      .filter((t) => t.paper_key === paperKey)
      .sort((a, b) => openedAt(projects, b).localeCompare(openedAt(projects, a)))[0]
    if (tab) await api.projectActivateTab(tab.project_id, tab.id)
    const projectId = tab?.project_id ?? (await api.projectStart(paperKey)).id
    set({ toFind })
    await openProject(projectId)
  },
  takeToFind: () => {
    const { toFind } = get()
    set({ toFind: null })
    return toFind
  },

  openProject: async (id) => {
    const { project, tabs } = await api.projectOpen(id)
    const shown = tabs.find((tab) => tab.is_active)
    if (shown) readAhead(shown)
    set({ project, tabs, openings: [] })
    await get().refreshProjects()
    // One that was just added is searched too from now on.
    void api.readTexts().catch(() => {})
  },

  closeProject: () => {
    set({ project: null, tabs: [], openings: [] })
    // How far it was read has changed.
    if (get().settings) void get().refreshProjects()
  },

  renameProject: async (id, name) => {
    await api.projectRename(id, name)
    await get().refreshProjects()
    set((s) => (s.project?.id === id ? { project: s.projects.find((project) => project.id === id) ?? s.project } : s))
  },

  setTabs: (tabs) => set({ tabs }),

  leaveAt: async (tabId, place) => {
    set((s) => ({ tabs: s.tabs.map((tab) => (tab.id === tabId ? { ...tab, place } : tab)) }))
    await api.projectSetPlace(tabId, place.page, place.y).catch(() => {})
  },

  openWork: (cited, besides) =>
    get().bring(
      cited,
      async (workId) => {
        const plan = await api.fetchPlan(workId)
        if (plan.kind !== "already_held") await fetchPdf(workId)
      },
      besides,
    ),

  openWorkFrom: async (cited) => {
    const source = await pickPdf()
    if (source) await get().bring(cited, (workId) => api.importPdfAs(source, workId))
  },

  bring: async ({ workId, title }, hold, besides = false) => {
    const projectId = get().project?.id
    if (!projectId) return
    const isOpen = () => get().project?.id === projectId
    const { rightTabId, focus, focused: from } = usePaneStore.getState()
    if (rightTabId && get().tabs.some((tab) => tab.id === rightTabId && tab.paper_key === workId)) return focus("right")
    // A known work can be called differently where it is opened from.
    const others = (openings: Opening[]) => openings.filter((o) => o.workId !== workId || (workId === null && o.title !== title))
    const opening: Opening = { workId, title, error: null, pane: paneForNew() }
    const show = (now: Opening[]) => set((s) => ({ openings: [...others(s.openings), ...now] }))
    show([opening])
    if (!workId) {
      const error = await whyUnknown()
      return isOpen() ? show([{ ...opening, error }]) : undefined
    }
    try {
      await hold(workId)
      if (!isOpen()) return
      const read = get().tabs.find((tab) => tab.is_active)
      let tabs = await api.projectOpenTab(projectId, workId)
      const opened = tabs.find((tab) => tab.is_active)
      const isBeside = usePaneStore.getState().rightTabId !== null || (besides && hasRoomForTwo())
      const goesRight = isBeside && from === "left" && read && opened && read.id !== opened.id && !isKeptLeft(opened)
      if (goesRight) {
        // The active tab is the one on the left.
        await api.projectActivateTab(projectId, read.id)
        tabs = await api.projectTabs(projectId)
      }
      if (!isOpen()) return
      set((s) => ({ tabs, openings: others(s.openings) }))
      if (goesRight) usePaneStore.getState().showOnRight(opened.id, "left")
      else {
        const { rightTabId, rightIds, focused, setRight } = usePaneStore.getState()
        const ids = rightIds.filter((id) => id !== opened?.id)
        setRight(rightTabId ? { ids, shown: rightTabId } : null, read?.id === opened?.id ? "left" : focused)
      }
    } catch (error) {
      if (isOpen()) show([{ ...opening, error }])
    }
  },

  dismiss: (opening) => set((s) => ({ openings: s.openings.filter((o) => o !== opening) })),

  setContentsOpen: (contentsOpen) => {
    savePrefs({ contentsOpen })
    set({ contentsOpen })
  },
  setRightPanel: (rightPanel) => {
    const { settings } = get()
    // A tool that makes something would open what the user has put away.
    if (rightPanel && settings && isToolHidden(settings, rightPanel)) return
    savePrefs({ rightPanel })
    set({ rightPanel })
  },
  openSetup: (setupFrom) => set({ setupFrom }),
  closeSetup: () => set({ setupFrom: null }),
  openSettings: (section = "general", settingsPart) => {
    if (get().settings) set({ settingsSection: section, settingsPart: settingsPart ?? null, ingestOpen: false, exportOpen: false })
  },
  closeSettings: () => set({ settingsSection: null }),
  setIngestOpen: (ingestOpen) => set({ ingestOpen }),
  setEdited: (edited) => set({ edited }),
  setExportOpen: (exportOpen) => set({ exportOpen }),
}))

/** Why OpenAlex has not told which paper a reference is: what it says to the stored key now, or that it does not have it. */
async function whyUnknown(): Promise<unknown> {
  try {
    const { remaining_usd } = await api.openalexBudget()
    return { code: remaining_usd > 0 ? "unknown_work" : "budget_exhausted", message: "" }
  } catch (error) {
    return error
  }
}

/** The formula model was fetched before, but not all of it is here or fits this version of the app. */
export const isFormulaModelStale = ({ formulaModel }: Pick<AppState, "formulaModel">) =>
  formulaModel?.state === "missing" && formulaModel.bytes_here > 0

/** For what is shown only while a papers folder is open. */
export function useSettings(): Settings {
  const settings = useAppStore((s) => s.settings)
  if (!settings) throw new Error("no papers folder is open")
  return settings
}

/** Whether there is anything that translates: a model on this computer or an API. */
export const useCanTranslate = () => useAppStore((s) => s.taskChoices.translation !== null || s.translationModel?.state === "ready")
