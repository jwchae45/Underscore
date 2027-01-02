//! One Tauri command per core method. Each command deserialises its arguments, calls the
//! handle and serialises the answer; nothing here holds state of its own.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[cfg(windows)]
use crate::shared_memory::SharedMemory;
use underscore_core::api_use::ApiUse;
use underscore_core::apis::{Api, ApiDraft, ApiKeys, ApiKind, Task};
use underscore_core::credentials::KeyStatus;
use underscore_core::details::ProjectDetails;
use underscore_core::export::{ExportMode, InstalledFont};
use underscore_core::extraction::{ExtractionView, Section};
use underscore_core::find::LibraryMatches;
use underscore_core::geometry::{Bounds, Point};
use underscore_core::links::PaperLinks;
use underscore_core::marks::{
    Capture, ColorId, FigureEdit, Highlight, Listed, MarkChanges, NewCapture, NewHighlight,
    NewStickyNote, StickyNote, StickyNoteEdit, NewTextBox, TextBox,
};
use underscore_core::notion::{
    Connection, Field, NotionPage, Storage, StorageState, Workspace,
};
use underscore_core::oa::{FetchOutcome, FetchPlan};
use underscore_core::background::BackgroundState;
use underscore_core::ai_apps::{AiApp, AiApps};
use underscore_core::mcp::{McpCall, McpChoice};
use underscore_core::ocr::{
    Among, Answers, CorrectedWords, FloatArea, Formula, Gpu, LocalModel, ModelAbout, ModelChoice, ModelKind, ModelTime, ModelView, OcrChoice, OcrModel, Offers, PageArea, PageFormulas, Presence, Purpose, ResourceState, ScannedPage, Term, Translated,
};
use underscore_core::arxiv::FoundPaper;
use underscore_core::semantic_scholar::SemanticScholarUse;
use underscore_core::openalex::{CalledWork, FoundVenue, OpenAlexBudget, OpenAlexStatus, PromotionOutcome, WorkQuery, WorkSearch};
use underscore_core::papers::handle::{ImportedPaper, LocalPaper, PaperView};
use underscore_core::papers::inspect::FolderInspection;
use underscore_core::pdf::text::TextLine;
use underscore_core::projects::{OpenedProject, Place, Project, ProjectStatus, ProjectTab};
use underscore_core::references::notation::NotationCheck;
use underscore_core::references::{NewReference, ProjectReference, ReferenceEdit};
use underscore_core::settings::{Palette, Settings, SettingsPatch, DEFAULT_NOTE_FONT_PT};
use underscore_core::tags::Tag;
use underscore_core::vocabulary::{Conflict, Vocabulary, Word};
use underscore_core::{ErrorDto, FolderChoice, Location};
use serde::Serialize;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::AppState;

type Cmd<T> = Result<T, ErrorDto>;

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub platform: &'static str,
    pub defaults: Defaults,
}

/// What an empty setting stands for.
#[derive(Serialize)]
pub struct Defaults {
    pub palette: Palette,
    pub note_font_pt: f64,
}

// ---- app and papers folder ---------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: state.core.app_version().to_string(),
        platform: std::env::consts::OS,
        defaults: Defaults {
            palette: Palette::default(),
            note_font_pt: DEFAULT_NOTE_FONT_PT,
        },
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn location(state: State<'_, AppState>) -> Location {
    state.core.location()
}

#[tauri::command(rename_all = "snake_case")]
pub fn suggested_folder(state: State<'_, AppState>) -> Option<String> {
    let folder = state.core.suggested_folder()?;
    Some(folder.to_string_lossy().into_owned())
}

#[tauri::command(rename_all = "snake_case")]
pub fn inspect_folder(state: State<'_, AppState>, path: String) -> FolderInspection {
    state.core.inspect_folder(Path::new(&path))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn choose_papers_folder(state: State<'_, AppState>, path: String) -> Cmd<FolderChoice> {
    Ok(state.core.choose_papers_folder(Path::new(&path)).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reopen_papers_folder(state: State<'_, AppState>) -> Cmd<Location> {
    Ok(state.core.reopen_papers_folder().await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn resume_papers_move(state: State<'_, AppState>) -> Cmd<Location> {
    Ok(state.core.resume_papers_move().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn abandon_papers_move(state: State<'_, AppState>) -> Cmd<Location> {
    Ok(state.core.abandon_papers_move().await?)
}

// ---- papers ------------------------------------------------------------------------------

/// The papers whose PDF is in the folder.
#[tauri::command(rename_all = "snake_case")]
pub fn held_keys(state: State<'_, AppState>) -> Cmd<Vec<String>> {
    Ok(state.core.papers().held_keys()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn paper_open(state: State<'_, AppState>, paper_key: String) -> Cmd<PaperView> {
    Ok(state.core.papers().open(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn import_local_pdf(state: State<'_, AppState>, source: String) -> Cmd<ImportedPaper> {
    Ok(state
        .core
        .papers()
        .import_local_pdf(Path::new(&source))
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn import_pdf_as(
    state: State<'_, AppState>,
    source: String,
    paper_key: String,
) -> Cmd<LocalPaper> {
    Ok(state
        .core
        .papers()
        .import_pdf_as(Path::new(&source), &paper_key)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn paper_forget(state: State<'_, AppState>, paper_key: String) -> Cmd<()> {
    Ok(state.core.papers().forget(&paper_key).await?)
}

// ---- projects ----------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn projects_list(state: State<'_, AppState>) -> Cmd<Vec<Project>> {
    Ok(state.core.projects().list().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_get(state: State<'_, AppState>, id: String) -> Cmd<Option<Project>> {
    Ok(state.core.projects().get(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_start(state: State<'_, AppState>, root_paper_key: String) -> Cmd<Project> {
    Ok(state.core.projects().start(&root_paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_prepare(state: State<'_, AppState>, id: String, scale: f64) -> Cmd<()> {
    Ok(state.core.projects().prepare(&id, scale).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_open(state: State<'_, AppState>, id: String) -> Cmd<OpenedProject> {
    Ok(state.core.projects().open(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_set_status(
    state: State<'_, AppState>,
    id: String,
    status: ProjectStatus,
) -> Cmd<()> {
    Ok(state.core.projects().set_status(&id, status).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_rename(state: State<'_, AppState>, id: String, name: String) -> Cmd<()> {
    Ok(state.core.projects().rename(&id, &name).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_details(state: State<'_, AppState>, id: String) -> Cmd<ProjectDetails> {
    Ok(state.core.projects().details(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_edit(
    state: State<'_, AppState>,
    id: String,
    details: ProjectDetails,
) -> Cmd<Project> {
    Ok(state.core.projects().edit(&id, &details).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_detect(
    state: State<'_, AppState>,
    id: String,
    address: Option<String>,
) -> Cmd<Option<ProjectDetails>> {
    Ok(state.core.projects().detect(&id, address.as_deref()).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_delete(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.projects().delete(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_set_tags(
    state: State<'_, AppState>,
    id: String,
    tag_ids: Vec<String>,
) -> Cmd<()> {
    Ok(state.core.projects().set_tags(&id, &tag_ids).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_rename_tab(
    state: State<'_, AppState>,
    project_id: String,
    tab_id: String,
    name: String,
) -> Cmd<Vec<ProjectTab>> {
    Ok(state.core.projects().rename_tab(&project_id, &tab_id, &name).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_set_place(
    state: State<'_, AppState>,
    tab_id: String,
    page: i32,
    y: f64,
) -> Cmd<()> {
    Ok(state.core.projects().set_place(&tab_id, Place { page, y }).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn tags(
    state: State<'_, AppState>,
) -> Cmd<Vec<Tag>> {
    Ok(state.core.tags().list().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn tag_create(
    state: State<'_, AppState>,
    name: String,
) -> Cmd<Tag> {
    Ok(state.core.tags().create(&name).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn tag_rename(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Cmd<()> {
    Ok(state.core.tags().rename(&id, &name).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn tag_delete(
    state: State<'_, AppState>,
    id: String,
) -> Cmd<()> {
    Ok(state.core.tags().delete(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_tabs(state: State<'_, AppState>, project_id: String) -> Cmd<Vec<ProjectTab>> {
    Ok(state.core.projects().tabs(&project_id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_order_tabs(
    state: State<'_, AppState>,
    project_id: String,
    tab_ids: Vec<String>,
) -> Cmd<Vec<ProjectTab>> {
    Ok(state.core.projects().order_tabs(&project_id, &tab_ids).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_open_tab(
    state: State<'_, AppState>,
    project_id: String,
    paper_key: String,
) -> Cmd<Vec<ProjectTab>> {
    Ok(state
        .core
        .projects()
        .open_tab(&project_id, &paper_key)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_activate_tab(
    state: State<'_, AppState>,
    project_id: String,
    tab_id: String,
) -> Cmd<()> {
    Ok(state
        .core
        .projects()
        .activate_tab(&project_id, &tab_id)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn project_close_tab(
    state: State<'_, AppState>,
    project_id: String,
    tab_id: String,
) -> Cmd<Vec<ProjectTab>> {
    Ok(state
        .core
        .projects()
        .close_tab(&project_id, &tab_id)
        .await?)
}

// ---- pdf ---------------------------------------------------------------------------------

/// The page raster as the bytes of a QOI (an `ArrayBuffer` on the JS side), so a page never
/// crosses the bridge base64-encoded.
#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_render_page(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    scale: f64,
) -> Cmd<Response> {
    let pdf = state.core.pdf();
    Ok(Response::new(pdf.page_picture(&paper_key, page, scale).await?))
}

/// As [`pdf_render_page`], without a byte when the page would have to be drawn.
#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_kept_page(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    scale: f64,
) -> Cmd<Response> {
    let pdf = state.core.pdf();
    let kept = pdf.kept_picture(&paper_key, page, scale).await?;
    Ok(Response::new(kept.unwrap_or_default()))
}

/// Draws a page into memory that the page of the window reads, and tells it by the event
/// `sharedbufferreceived` with this `id` and the size of the picture.
#[cfg(windows)]
#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_render_page_shared(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    scale: f64,
    id: u32,
) -> Cmd<()> {
    let core = state.core.clone();
    let (width, height) = core.pdf().picture_size(&paper_key, page, scale).await?;
    let memory = SharedMemory::new(&window, width as usize * height as usize * 4).await?;
    let pdf = core.pdf();
    let picture = pdf.render_page_into(&paper_key, page, scale, memory).await?;
    let about = serde_json::json!({ "id": id, "width": width, "height": height });
    picture.post(&about).await?;
    // After the answer, so that the page does not wait for it.
    tauri::async_runtime::spawn(async move {
        let _ = core.pdf().keep_picture(&paper_key, page, scale, picture).await;
    });
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_render_region(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    region: Bounds,
    scale: f64,
) -> Cmd<Response> {
    let image = state
        .core
        .pdf()
        .render_region(&paper_key, page, region, scale)
        .await?;
    Ok(Response::new(image.png))
}

/// As [`pdf_render_page`], for a part of a page.
#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_region_picture(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    region: Bounds,
    scale: f64,
) -> Cmd<Response> {
    let pdf = state.core.pdf();
    let picture = pdf.region_picture(&paper_key, page, region, scale);
    Ok(Response::new(picture.await?))
}

/// As [`pdf_render_page_shared`], for a part of a page.
#[cfg(windows)]
#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_render_region_shared(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    region: Bounds,
    scale: f64,
    id: u32,
) -> Cmd<()> {
    let pdf = state.core.pdf();
    let (width, height) = pdf.region_size(&paper_key, page, region, scale).await?;
    let memory = SharedMemory::new(&window, width as usize * height as usize * 4).await?;
    let picture = pdf.render_region_into(&paper_key, page, region, scale, memory);
    let about = serde_json::json!({ "id": id, "width": width, "height": height });
    Ok(picture.await?.post(&about).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_text_lines(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
) -> Cmd<Response> {
    let lines = state.core.pdf().text_lines(&paper_key, page).await?;
    Ok(Response::new(packed(&lines)))
}

/// The lines as bytes, as JSON takes a page ten times as long to read: the length of the JSON that
/// follows as a little-endian u32, the lines without the boxes of their glyphs as JSON, padded so
/// that the rest starts at a multiple of 8, the y of each glyph as a little-endian f64, and x, w
/// and h of each as f32. PDFium measures in f32; only y, which is taken from the height of the
/// page, needs more.
fn packed(lines: &[TextLine]) -> Vec<u8> {
    let head = lines.iter().map(|line| {
        serde_json::json!({
            "bounds": line.bounds,
            "direction": line.direction,
            // One character is one glyph.
            "text": line.text(),
        })
    });
    let mut head = serde_json::Value::from_iter(head).to_string();
    while (4 + head.len()) % 8 != 0 {
        head.push(' ');
    }
    let mut out = (head.len() as u32).to_le_bytes().to_vec();
    out.extend(head.into_bytes());
    let boxes = || lines.iter().flat_map(|l| &l.glyphs).map(|g| g.bounds);
    out.reserve(boxes().count() * 20);
    for Bounds { y, .. } in boxes() {
        out.extend(y.to_le_bytes());
    }
    for Bounds { x, w, h, .. } in boxes() {
        out.extend((x as f32).to_le_bytes());
        out.extend((w as f32).to_le_bytes());
        out.extend((h as f32).to_le_bytes());
    }
    out
}

#[tauri::command(rename_all = "snake_case")]
pub async fn read_texts(state: State<'_, AppState>) -> Cmd<usize> {
    Ok(state.core.find().read_texts().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn find_in_paper(
    state: State<'_, AppState>,
    paper_key: String,
    text: String,
) -> Cmd<Vec<usize>> {
    Ok(state.core.find().counts(&paper_key, &text).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn find_on_page(
    state: State<'_, AppState>,
    paper_key: String,
    text: String,
    page: i32,
) -> Cmd<Vec<Vec<Bounds>>> {
    let find = state.core.find();
    Ok(find.on_page(&paper_key, &text, page).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn find_prepare(state: State<'_, AppState>, paper_key: String) -> Cmd<()> {
    Ok(state.core.find().prepare(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn find_in_library(state: State<'_, AppState>, text: String) -> Cmd<LibraryMatches> {
    Ok(state.core.find().in_library(&text).await?)
}

// ---- pages without letters ---------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_models(state: State<'_, AppState>) -> Cmd<Vec<ModelView>> {
    Ok(state.core.ocr().models()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_gpus(state: State<'_, AppState>) -> Cmd<Vec<Gpu>> {
    Ok(state.core.ocr().gpus().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_choice(state: State<'_, AppState>) -> Cmd<OcrChoice> {
    Ok(state.core.ocr().choice()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_choose(state: State<'_, AppState>, choice: OcrChoice) -> Cmd<()> {
    Ok(state.core.ocr().choose(choice).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_add(state: State<'_, AppState>, repository: String, file: String) -> Cmd<()> {
    Ok(state.core.ocr().add(&repository, &file).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_fetch(state: State<'_, AppState>, model: OcrModel) -> Cmd<()> {
    Ok(state.core.ocr().fetch(model).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_stop_fetching(state: State<'_, AppState>, model: OcrModel) -> Cmd<()> {
    state.core.ocr().stop_fetching(model);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_remove(state: State<'_, AppState>, model: OcrModel) -> Cmd<()> {
    Ok(state.core.ocr().remove(model).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_pages(state: State<'_, AppState>, paper_key: String) -> Cmd<Vec<ScannedPage>> {
    Ok(state.core.ocr().pages(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_read_instead(state: State<'_, AppState>, paper_key: String) -> Cmd<()> {
    Ok(state.core.ocr().read_instead(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_take_printed(state: State<'_, AppState>, paper_key: String) -> Cmd<()> {
    Ok(state.core.ocr().take_printed(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pdf_is_garbled(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
) -> Cmd<bool> {
    Ok(state.core.pdf().is_garbled(&paper_key, page).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_read(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    model: Option<OcrModel>,
) -> Cmd<()> {
    Ok(state.core.ocr().read(&paper_key, page, model).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_corrections(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
) -> Cmd<Option<Vec<CorrectedWords>>> {
    Ok(state.core.ocr().corrections(&paper_key, page).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ocr_correct(
    state: State<'_, AppState>,
    paper_key: String,
    place: Option<PageArea>,
    is_corrected: bool,
) -> Cmd<()> {
    let ocr = state.core.ocr();
    Ok(ocr.correct(&paper_key, place, is_corrected).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn background_look(state: State<'_, AppState>, paper_key: String, page: i32) {
    state.core.background().look(&paper_key, page);
}

#[tauri::command(rename_all = "snake_case")]
pub fn background_state(state: State<'_, AppState>) -> BackgroundState {
    state.core.background().state()
}

#[tauri::command(rename_all = "snake_case")]
pub fn resource_state(state: State<'_, AppState>) -> Cmd<ResourceState> {
    Ok(state.core.resources().state()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn memory_limit(state: State<'_, AppState>, limit: Option<u64>) -> Cmd<()> {
    Ok(state.core.resources().limit(limit)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_free(state: State<'_, AppState>, kind: ModelKind) -> Cmd<()> {
    state.core.resources().free(kind).await;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn is_headless(state: State<'_, AppState>) -> bool {
    state.core.config().is_headless()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_choice(state: State<'_, AppState>) -> Cmd<McpChoice> {
    Ok(state.core.mcp().choice()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_choose(state: State<'_, AppState>, choice: McpChoice) -> Cmd<()> {
    Ok(state.core.mcp().choose(&choice)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_apps(state: State<'_, AppState>) -> Cmd<AiApps> {
    Ok(state.core.ai_apps().state()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_app_connect(state: State<'_, AppState>, app: AiApp, is_connected: bool) -> Cmd<()> {
    Ok(state.core.ai_apps().connect(app, is_connected)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_calls(state: State<'_, AppState>, before: Option<String>, most: usize) -> Cmd<Vec<McpCall>> {
    Ok(state.core.mcp().calls(before.as_deref(), most)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_undo(state: State<'_, AppState>, at: String) -> Cmd<()> {
    Ok(state.core.undo_mcp_call(&at).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_clear(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.mcp().clear()?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn translation_model(state: State<'_, AppState>) -> Presence {
    state.core.translations().presence()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translation_fetch(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.translations().fetch().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn translation_stop_fetching(state: State<'_, AppState>) {
    state.core.translations().stop_fetching();
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translation_remove(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.translations().remove().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translation_start(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.translations().start().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translation_end(state: State<'_, AppState>) -> Cmd<()> {
    state.core.translations().end().await;
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn translation_stop(state: State<'_, AppState>) {
    state.core.translations().stop();
}

#[tauri::command(rename_all = "snake_case")]
pub async fn page_terms(state: State<'_, AppState>, paper_key: String, page: i32) -> Cmd<Vec<Term>> {
    Ok(state.core.translations().terms_on(&paper_key, page).await?)
}

#[tauri::command]
pub fn vocabulary_listed() -> Vec<Word> {
    underscore_core::ocr::listed_words()
}

#[tauri::command]
pub fn vocabulary(state: State<'_, AppState>) -> Cmd<Vocabulary> {
    Ok(state.core.vocabulary().get()?)
}

#[tauri::command]
pub fn vocabulary_put(state: State<'_, AppState>, word: Word, old: Option<Word>) -> Cmd<Vocabulary> {
    Ok(state.core.vocabulary().put(word, old.as_ref())?)
}

#[tauri::command]
pub fn vocabulary_remove(state: State<'_, AppState>, word: Word) -> Cmd<Vocabulary> {
    Ok(state.core.vocabulary().remove(&word)?)
}

#[tauri::command]
pub fn vocabulary_link(state: State<'_, AppState>, path: PathBuf) -> Cmd<Vocabulary> {
    Ok(state.core.vocabulary().link(&path)?)
}

#[tauri::command]
pub fn vocabulary_unlink(state: State<'_, AppState>) -> Cmd<Vocabulary> {
    Ok(state.core.vocabulary().unlink()?)
}

#[tauri::command]
pub fn vocabulary_conflicts(state: State<'_, AppState>, path: PathBuf) -> Cmd<Vec<Conflict>> {
    Ok(state.core.vocabulary().conflicts(&path)?)
}

#[tauri::command]
pub fn vocabulary_take(state: State<'_, AppState>, path: PathBuf, decided: Vec<Word>) -> Cmd<Vocabulary> {
    Ok(state.core.vocabulary().take(&path, &decided)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn running_text(
    state: State<'_, AppState>,
    paper_key: String,
    lines: Vec<String>,
) -> Cmd<String> {
    Ok(state.core.find().running_text(&paper_key, lines).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translate(
    state: State<'_, AppState>,
    text: String,
    told: Channel<Translated>,
) -> Cmd<bool> {
    let tell = move |known| {
        // The page that asked is gone.
        let _ = told.send(known);
    };
    Ok(state.core.translations().translate(&text, tell).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn meaning_model(state: State<'_, AppState>) -> Cmd<Presence> {
    Ok(state.core.meanings().presence())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn meaning_fetch(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.meanings().fetch().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn meaning_stop_fetching(state: State<'_, AppState>) -> Cmd<()> {
    state.core.meanings().stop_fetching();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn meaning_remove(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.meanings().remove().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_offers(
    state: State<'_, AppState>,
    repository: String,
    purpose: Option<Purpose>,
) -> Cmd<Offers> {
    Ok(state.core.model_choices().offers(&repository, purpose).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_chosen(state: State<'_, AppState>, purpose: Purpose) -> Cmd<Option<ModelChoice>> {
    Ok(state.core.model_choices().chosen(purpose)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_choose(
    state: State<'_, AppState>,
    purpose: Purpose,
    repository: String,
    file: String,
) -> Cmd<()> {
    Ok(state.core.model_choices().choose(purpose, &repository, &file).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_unchoose(state: State<'_, AppState>, purpose: Purpose) -> Cmd<()> {
    Ok(state.core.model_choices().unchoose(purpose).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn models_here(state: State<'_, AppState>, purpose: Purpose) -> Cmd<Vec<LocalModel>> {
    Ok(state.core.model_choices().on_this_machine(purpose)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_use(state: State<'_, AppState>, purpose: Purpose, is_own: bool) -> Cmd<()> {
    Ok(state.core.model_choices().use_own(purpose, is_own).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_remove(state: State<'_, AppState>, purpose: Purpose, is_own: bool) -> Cmd<()> {
    Ok(state.core.model_choices().remove(purpose, is_own).await?)
}

/// In one paper, or in those of all projects without a key.
#[tauri::command(rename_all = "snake_case")]
pub async fn meaning_ask(
    state: State<'_, AppState>,
    question: String,
    paper_key: Option<String>,
    most: usize,
) -> Cmd<Answers> {
    let among = paper_key.as_deref().map_or(Among::Projects, Among::Paper);
    Ok(state.core.meanings().ask(&question, among, most).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn models_about(state: State<'_, AppState>) -> Cmd<BTreeMap<String, ModelAbout>> {
    Ok(state.core.models_about().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ask_licenses(state: State<'_, AppState>) -> Cmd<BTreeMap<String, ModelAbout>> {
    Ok(state.core.ask_licenses().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_times(state: State<'_, AppState>) -> Cmd<Vec<ModelTime>> {
    Ok(state.core.model_times().await?)
}

/// Tells the name of each model before it is measured.
#[tauri::command(rename_all = "snake_case")]
pub async fn speed_measure(
    state: State<'_, AppState>,
    task: Task,
    only: Option<String>,
    told: Channel<String>,
) -> Cmd<()> {
    let tell = |model: &str| {
        // The page that asked is gone.
        let _ = told.send(model.to_owned());
    };
    Ok(state.core.speed().measure(task, only.as_deref(), tell).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn speed_stop(state: State<'_, AppState>, task: Task) -> Cmd<()> {
    state.core.speed().stop(task);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn can_ask(state: State<'_, AppState>) -> Cmd<bool> {
    Ok(state.core.meanings().can_ask().await)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_model(state: State<'_, AppState>) -> Cmd<Presence> {
    Ok(state.core.formulas().presence())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_places_model(state: State<'_, AppState>) -> Cmd<Presence> {
    Ok(state.core.formulas().presence_of_places())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_places_fetch(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.formulas().fetch_places().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_read_again(state: State<'_, AppState>, paper_key: String) -> Cmd<()> {
    Ok(state.core.formulas().read_again(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_fetch(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.formulas().fetch().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_stop_fetching(state: State<'_, AppState>) -> Cmd<()> {
    state.core.formulas().stop_fetching();
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_remove(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.formulas().remove().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_pages(
    state: State<'_, AppState>,
    paper_key: String,
) -> Cmd<Vec<PageFormulas>> {
    Ok(state.core.formulas().pages(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_find(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
) -> Cmd<Vec<Formula>> {
    Ok(state.core.formulas().on_page(&paper_key, page).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn float_areas(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
) -> Cmd<Vec<FloatArea>> {
    Ok(state.core.formulas().floats(&paper_key, page).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn float_areas_again(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
) -> Cmd<Vec<FloatArea>> {
    Ok(state.core.formulas().floats_again(&paper_key, page).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn formula_read(
    state: State<'_, AppState>,
    paper_key: String,
    page: i32,
    area: Bounds,
) -> Cmd<String> {
    Ok(state.core.formulas().read(&paper_key, page, area).await?)
}

// ---- marks -------------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn highlights(state: State<'_, AppState>, paper_key: String) -> Cmd<Listed<Highlight>> {
    Ok(state.core.marks().highlights(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_highlight(state: State<'_, AppState>, input: NewHighlight) -> Cmd<Highlight> {
    Ok(state.core.marks().create_highlight(input).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_highlight_color(
    state: State<'_, AppState>,
    id: String,
    color_id: ColorId,
) -> Cmd<()> {
    Ok(state
        .core
        .marks()
        .set_highlight_color(&id, color_id)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_highlight_note(
    state: State<'_, AppState>,
    id: String,
    note_text: Option<String>,
) -> Cmd<()> {
    Ok(state
        .core
        .marks()
        .set_highlight_note(&id, note_text.as_deref())
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn rename_highlight(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Cmd<()> {
    Ok(state.core.marks().rename_highlight(&id, &name).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_highlight(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.marks().delete_highlight(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notes(state: State<'_, AppState>, paper_key: String) -> Cmd<Vec<StickyNote>> {
    Ok(state.core.marks().notes(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_note(state: State<'_, AppState>, input: NewStickyNote) -> Cmd<StickyNote> {
    Ok(state.core.marks().create_note(input).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn edit_note(state: State<'_, AppState>, id: String, edit: StickyNoteEdit) -> Cmd<()> {
    Ok(state.core.marks().edit_note(&id, edit).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn move_note(state: State<'_, AppState>, id: String, position: Point) -> Cmd<()> {
    Ok(state.core.marks().move_note(&id, position).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn resize_note(state: State<'_, AppState>, id: String, w: f64, h: f64) -> Cmd<()> {
    Ok(state.core.marks().resize_note(&id, w, h).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_note_visible(state: State<'_, AppState>, id: String, visible: bool) -> Cmd<()> {
    Ok(state.core.marks().set_note_visible(&id, visible).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_all_notes_visible(
    state: State<'_, AppState>,
    paper_key: String,
    visible: bool,
) -> Cmd<()> {
    Ok(state
        .core
        .marks()
        .set_all_notes_visible(&paper_key, visible)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_note(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.marks().delete_note(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn captures(
    state: State<'_, AppState>,
    project_id: String,
    paper_key: String,
) -> Cmd<Vec<Capture>> {
    Ok(state.core.marks().captures(&project_id, &paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_capture(state: State<'_, AppState>, input: NewCapture) -> Cmd<Capture> {
    Ok(state.core.marks().create_capture(input).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_capture_window(state: State<'_, AppState>, id: String, window: Bounds) -> Cmd<()> {
    Ok(state.core.marks().set_capture_window(&id, window).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_capture_region(
    state: State<'_, AppState>,
    id: String,
    region: Bounds,
    window: Bounds,
) -> Cmd<()> {
    let marks = state.core.marks();
    Ok(marks.set_capture_region(&id, region, window).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn rename_capture(state: State<'_, AppState>, id: String, name: String) -> Cmd<()> {
    Ok(state.core.marks().rename_capture(&id, &name).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_capture_visible(state: State<'_, AppState>, id: String, visible: bool) -> Cmd<()> {
    Ok(state.core.marks().set_capture_visible(&id, visible).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_all_captures_visible(
    state: State<'_, AppState>,
    project_id: String,
    paper_key: String,
    visible: bool,
) -> Cmd<()> {
    Ok(state
        .core
        .marks()
        .set_all_captures_visible(&project_id, &paper_key, visible)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_capture(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.marks().delete_capture(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn text_boxes(state: State<'_, AppState>, paper_key: String) -> Cmd<Vec<TextBox>> {
    Ok(state.core.marks().text_boxes(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn create_text_box(
    state: State<'_, AppState>,
    input: NewTextBox,
) -> Cmd<TextBox> {
    Ok(state.core.marks().create_text_box(input).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn edit_text_box(
    state: State<'_, AppState>,
    id: String,
    input: NewTextBox,
) -> Cmd<TextBox> {
    Ok(state.core.marks().edit_text_box(&id, input).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn delete_text_box(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.marks().delete_text_box(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn figure_edits(
    state: State<'_, AppState>,
    paper_key: String,
) -> Cmd<Vec<FigureEdit>> {
    Ok(state.core.marks().figure_edits(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn put_marks(state: State<'_, AppState>, changes: MarkChanges) -> Cmd<()> {
    Ok(state.core.marks().put_marks(changes).await?)
}

// ---- references --------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn paper_links(state: State<'_, AppState>, paper_key: String) -> Cmd<PaperLinks> {
    Ok(state.core.links().of_paper(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reference_links(
    state: State<'_, AppState>,
    project_id: String,
    paper_key: String,
) -> Cmd<HashMap<String, PaperLinks>> {
    let links = state.core.links();
    Ok(links.of_references(&project_id, &paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn references_list(
    state: State<'_, AppState>,
    project_id: String,
    paper_key: String,
) -> Cmd<Vec<ProjectReference>> {
    Ok(state
        .core
        .references()
        .list(&project_id, &paper_key)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn references_for_page(
    state: State<'_, AppState>,
    project_id: String,
    paper_key: String,
    page: i32,
    page_count: i32,
) -> Cmd<Vec<ProjectReference>> {
    Ok(state
        .core
        .references()
        .for_page(&project_id, &paper_key, page, page_count)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reference_add(
    state: State<'_, AppState>,
    input: NewReference,
) -> Cmd<ProjectReference> {
    Ok(state.core.references().add(input).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reference_edit(
    state: State<'_, AppState>,
    id: String,
    edit: ReferenceEdit,
) -> Cmd<()> {
    Ok(state.core.references().edit(&id, edit).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reference_set_page_notation(
    state: State<'_, AppState>,
    id: String,
    page_notation: String,
    page_count: i32,
) -> Cmd<()> {
    Ok(state
        .core
        .references()
        .set_page_notation(&id, &page_notation, page_count)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn reference_check_notation(
    state: State<'_, AppState>,
    page_notation: String,
    page_count: i32,
) -> NotationCheck {
    state
        .core
        .references()
        .check_notation(&page_notation, page_count)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reference_set_hidden(state: State<'_, AppState>, id: String, hidden: bool) -> Cmd<()> {
    Ok(state.core.references().set_hidden(&id, hidden).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reference_delete(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.references().delete(&id).await?)
}

// ---- extraction --------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn contents(state: State<'_, AppState>, paper_key: String) -> Cmd<Vec<Section>> {
    Ok(state.core.extraction().contents(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn extraction_view(state: State<'_, AppState>, paper_key: String) -> Cmd<ExtractionView> {
    Ok(state.core.extraction().view(&paper_key).await?)
}

// ---- OpenAlex ----------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn openalex_status(state: State<'_, AppState>) -> Cmd<OpenAlexStatus> {
    Ok(state.core.openalex().status().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn openalex_budget(state: State<'_, AppState>) -> Cmd<OpenAlexBudget> {
    Ok(state.core.openalex().budget().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn openalex_set_key(state: State<'_, AppState>, key: String) -> Cmd<()> {
    Ok(state.core.openalex().set_key(&key)?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn openalex_clear_key(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.openalex().clear_key()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn paper_at(state: State<'_, AppState>, address: String) -> Cmd<FoundPaper> {
    Ok(state.core.arxiv().paper_at(&address).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn is_address(text: String) -> bool {
    underscore_core::address::is_address(&text)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn works_titled_so(state: State<'_, AppState>, typed: String) -> Cmd<Vec<CalledWork>> {
    Ok(state.core.openalex().works_titled_so(&typed).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model_repositories(state: State<'_, AppState>, text: String) -> Cmd<Vec<String>> {
    Ok(state.core.model_choices().repositories(&text).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn arxiv_fetch(state: State<'_, AppState>, arxiv_id: String) -> Cmd<LocalPaper> {
    Ok(state.core.arxiv().fetch(&arxiv_id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn search_works(
    state: State<'_, AppState>,
    query: WorkQuery,
) -> Cmd<WorkSearch> {
    Ok(state.core.openalex().search(&query).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn venues_called(state: State<'_, AppState>, typed: String) -> Cmd<Vec<FoundVenue>> {
    Ok(state.core.openalex().venues_called(&typed).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn openalex_resolve_references(
    state: State<'_, AppState>,
    paper_key: String,
) -> Cmd<ExtractionView> {
    Ok(state.core.openalex().resolve_references(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn references_from_openalex(
    state: State<'_, AppState>,
    project_id: String,
    paper_key: String,
) -> Cmd<Vec<ProjectReference>> {
    Ok(state
        .core
        .openalex()
        .list_references(&project_id, &paper_key)
        .await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn openalex_resolve_held_paper(
    state: State<'_, AppState>,
    paper_key: String,
) -> Cmd<PromotionOutcome> {
    Ok(state.core.openalex().resolve_held_paper(&paper_key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn openalex_promote_pending(state: State<'_, AppState>) -> Cmd<Vec<PromotionOutcome>> {
    Ok(state.core.openalex().promote_pending().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn openalex_learn_dates(state: State<'_, AppState>) -> Cmd<bool> {
    Ok(state.core.openalex().learn_dates().await?)
}

// ---- open-access fetch -------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub fn fetch_plan(state: State<'_, AppState>, paper_key: String) -> Cmd<FetchPlan> {
    Ok(state.core.fetch().plan(&paper_key)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn fetch_reference(state: State<'_, AppState>, paper_key: String) -> Cmd<FetchOutcome> {
    Ok(state.core.fetch().fetch_reference(&paper_key).await?)
}

// ---- settings, credentials, export -------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn settings_get(state: State<'_, AppState>) -> Cmd<Settings> {
    Ok(state.core.settings().get().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn settings_update(state: State<'_, AppState>, patch: SettingsPatch) -> Cmd<Settings> {
    Ok(state.core.settings().update(patch).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn openalex_check_key(state: State<'_, AppState>, key: String) -> Cmd<()> {
    Ok(state.core.openalex().check_key(&key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn semantic_scholar_key_status(state: State<'_, AppState>) -> KeyStatus {
    state.core.credentials().semantic_scholar_key_status()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn semantic_scholar_use(state: State<'_, AppState>) -> Cmd<SemanticScholarUse> {
    Ok(state.core.semantic_scholar_use().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_semantic_scholar_key(state: State<'_, AppState>, key: String) -> Cmd<()> {
    Ok(state.core.credentials().set_semantic_scholar_key(&key)?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn apis(state: State<'_, AppState>) -> Cmd<Vec<Api>> {
    Ok(state.core.apis().all().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn api_base_urls(state: State<'_, AppState>) -> Cmd<HashMap<ApiKind, Option<String>>> {
    Ok(state.core.apis().base_urls().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn api_put(state: State<'_, AppState>, api: ApiDraft, keys: ApiKeys) -> Cmd<Api> {
    Ok(state.core.apis().put(api, keys).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn api_usage(state: State<'_, AppState>, id: String) -> Cmd<ApiUse> {
    Ok(state.core.apis().usage(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn api_remove(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.apis().remove(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn api_models(
    state: State<'_, AppState>,
    kind: ApiKind,
    base_url: Option<String>,
    key: Option<String>,
    id: Option<String>,
) -> Cmd<Vec<String>> {
    let apis = state.core.apis();
    let models = apis.models(kind, base_url.as_deref(), key.as_deref(), id.as_deref());
    Ok(models.await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_choice(state: State<'_, AppState>, task: Task) -> Cmd<Option<String>> {
    Ok(state.core.apis().choice(task).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn task_choose(
    state: State<'_, AppState>,
    task: Task,
    api_id: Option<String>,
) -> Cmd<()> {
    Ok(state.core.apis().choose(task, api_id.as_deref()).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translation_instruction(state: State<'_, AppState>) -> Cmd<String> {
    Ok(state.core.translation_instruction().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_translation_instruction(state: State<'_, AppState>, text: String) -> Cmd<()> {
    Ok(state.core.set_translation_instruction(&text).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clear_semantic_scholar_key(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.credentials().clear_semantic_scholar_key()?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn check_semantic_scholar_key(state: State<'_, AppState>, key: String) -> Cmd<()> {
    let credentials = state.core.credentials();
    Ok(credentials.check_semantic_scholar_key(&key).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub fn openalex_key_status(state: State<'_, AppState>) -> KeyStatus {
    state.core.credentials().openalex_key_status()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn export_fonts(state: State<'_, AppState>) -> Cmd<Vec<InstalledFont>> {
    Ok(state.core.export().fonts().await?)
}

// ---- storage -----------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
pub async fn storage_state(state: State<'_, AppState>) -> Cmd<StorageState> {
    Ok(state.core.notion().state().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn storage_set(state: State<'_, AppState>, storage: Storage) -> Cmd<()> {
    Ok(state.core.notion().set_storage(&storage).await?)
}

/// Answers at once. The event `storage` tells what happens.
#[tauri::command(rename_all = "snake_case")]
pub fn storage_back_up(app: AppHandle, state: State<'_, AppState>) {
    back_up(app, state.core.clone());
}

pub(crate) fn back_up(app: AppHandle, core: underscore_core::Core) {
    tauri::async_runtime::spawn(async move {
        let tell = |event| {
            let _ = app.emit("storage", event);
        };
        core.notion().back_up(tell).await;
    });
}

#[tauri::command(rename_all = "snake_case")]
pub async fn storage_remove(
    state: State<'_, AppState>,
    paper_key: String,
    loses_it: bool,
) -> Cmd<()> {
    Ok(state.core.notion().remove_here(&paper_key, loses_it).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notion_add_workspace(state: State<'_, AppState>, token: String) -> Cmd<Workspace> {
    Ok(state.core.notion().add_workspace(&token).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notion_remove_workspace(state: State<'_, AppState>, id: String) -> Cmd<()> {
    Ok(state.core.notion().remove_workspace(&id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notion_pages(
    state: State<'_, AppState>,
    workspace_id: String,
    title: String,
) -> Cmd<Vec<NotionPage>> {
    Ok(state.core.notion().pages(&workspace_id, &title).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notion_is_page_empty(
    state: State<'_, AppState>,
    workspace_id: String,
    page_id: String,
) -> Cmd<bool> {
    let notion = state.core.notion();
    Ok(notion.is_page_empty(&workspace_id, &page_id).await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notion_connect(
    state: State<'_, AppState>,
    workspace_id: String,
    page_id: Option<String>,
    title: String,
    columns: BTreeMap<Field, String>,
) -> Cmd<Connection> {
    let notion = state.core.notion();
    let connected = notion.connect(&workspace_id, page_id.as_deref(), &title, columns);
    Ok(connected.await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notion_look_up_names(state: State<'_, AppState>) -> Cmd<()> {
    Ok(state.core.notion().look_up_names().await?)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn notion_want(state: State<'_, AppState>, paper_key: String) -> Cmd<()> {
    Ok(state.core.notion().want(&paper_key).await?)
}

/// The page of the hidden window tells that it can be printed, or why not.
#[tauri::command(rename_all = "snake_case")]
pub fn notes_drawn(
    printer: State<'_, crate::printing::Printer>,
    drawn: Option<crate::printing::DrawnNotes>,
    error: Option<String>,
) {
    printer.take(drawn.ok_or_else(|| error.unwrap_or_default()));
}

/// Writes the export, then shows it in the program this computer opens PDFs with.
#[tauri::command(rename_all = "snake_case")]
pub async fn export_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
    paper_key: String,
    destination: String,
    mode: ExportMode,
) -> Cmd<()> {
    let marks = state.core.marks();
    let is_plain = marks.notes(&paper_key).await?.is_empty()
        && marks.text_boxes(&paper_key).await?.is_empty();
    let printed = match !is_plain {
        true => Some(crate::printing::print_notes(&app, &paper_key).await?),
        false => None,
    };
    let export = state.core.export();
    export
        .export_pdf_with(&paper_key, &PathBuf::from(&destination), mode, printed)
        .await?;
    app.opener()
        .open_path(&destination, None::<&str>)
        .map_err(|e| ErrorDto {
            code: "io".to_owned(),
            message: format!("{destination} was written but could not be opened: {e}"),
            values: Default::default(),
        })
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        app_info,
        crate::updates::update_fetch,
        crate::updates::update_install,
        crate::window::window_look_keep,
        location,
        suggested_folder,
        inspect_folder,
        choose_papers_folder,
        reopen_papers_folder,
        resume_papers_move,
        abandon_papers_move,
        held_keys,
        paper_open,
        import_local_pdf,
        import_pdf_as,
        paper_forget,
        projects_list,
        project_get,
        project_start,
        project_open,
        project_prepare,
        project_set_status,
        project_rename,
        project_details,
        project_edit,
        project_detect,
        project_delete,
        project_tabs,
        project_open_tab,
        project_activate_tab,
        project_close_tab,
        project_set_tags,
        project_rename_tab,
        project_order_tabs,
        project_set_place,
        tags,
        tag_create,
        tag_rename,
        tag_delete,
        pdf_render_page,
        pdf_kept_page,
        #[cfg(windows)]
        pdf_render_page_shared,
        #[cfg(windows)]
        pdf_render_region_shared,
        pdf_render_region,
        pdf_region_picture,
        pdf_text_lines,
        read_texts,
        find_in_paper,
        find_on_page,
        find_prepare,
        find_in_library,
        ocr_models,
        ocr_gpus,
        ocr_choice,
        ocr_choose,
        ocr_add,
        ocr_fetch,
        ocr_stop_fetching,
        ocr_remove,
        ocr_pages,
        ocr_read_instead,
        ocr_take_printed,
        pdf_is_garbled,
        ocr_read,
        ocr_corrections,
        ocr_correct,
        background_look,
        background_state,
        resource_state,
        memory_limit,
        model_free,
        is_headless,
        mcp_choice,
        mcp_choose,
        ai_apps,
        ai_app_connect,
        mcp_calls,
        mcp_undo,
        mcp_clear,
        model_offers,
        model_chosen,
        model_choose,
        model_unchoose,
        models_here,
        model_use,
        model_remove,
        translation_model,
        translation_fetch,
        translation_stop_fetching,
        translation_remove,
        translation_start,
        translation_end,
        translation_stop,
        apis,
        api_base_urls,
        api_usage,
        api_put,
        api_remove,
        api_models,
        task_choice,
        task_choose,
        translation_instruction,
        set_translation_instruction,
        vocabulary,
        page_terms,
        vocabulary_listed,
        vocabulary_put,
        vocabulary_remove,
        vocabulary_link,
        vocabulary_unlink,
        vocabulary_conflicts,
        vocabulary_take,
        running_text,
        translate,
        meaning_model,
        meaning_fetch,
        meaning_stop_fetching,
        meaning_remove,
        meaning_ask,
        models_about,
        ask_licenses,
        model_times,
        speed_measure,
        speed_stop,
        can_ask,
        formula_model,
        formula_places_model,
        formula_places_fetch,
        formula_read_again,
        formula_fetch,
        formula_stop_fetching,
        formula_remove,
        formula_pages,
        formula_find,
        float_areas,
        float_areas_again,
        formula_read,
        highlights,
        create_highlight,
        set_highlight_color,
        set_highlight_note,
        rename_highlight,
        delete_highlight,
        notes,
        create_note,
        edit_note,
        move_note,
        resize_note,
        set_note_visible,
        set_all_notes_visible,
        delete_note,
        captures,
        create_capture,
        set_capture_window,
        set_capture_region,
        rename_capture,
        set_capture_visible,
        set_all_captures_visible,
        delete_capture,
        figure_edits,
        text_boxes,
        create_text_box,
        edit_text_box,
        delete_text_box,
        put_marks,
        paper_links,
        reference_links,
        references_list,
        references_for_page,
        reference_add,
        reference_edit,
        reference_set_page_notation,
        reference_check_notation,
        reference_set_hidden,
        reference_delete,
        contents,
        extraction_view,
        openalex_status,
        openalex_budget,
        openalex_set_key,
        openalex_clear_key,
        paper_at,
        is_address,
        works_titled_so,
        model_repositories,
        arxiv_fetch,
        search_works,
        venues_called,
        openalex_resolve_references,
        references_from_openalex,
        openalex_resolve_held_paper,
        openalex_promote_pending,
        openalex_learn_dates,
        fetch_plan,
        fetch_reference,
        settings_get,
        settings_update,
        openalex_key_status,
        openalex_check_key,
        semantic_scholar_key_status,
        semantic_scholar_use,
        set_semantic_scholar_key,
        clear_semantic_scholar_key,
        check_semantic_scholar_key,
        export_fonts,
        export_pdf,
        notes_drawn,
        storage_state,
        storage_set,
        storage_back_up,
        storage_remove,
        notion_add_workspace,
        notion_remove_workspace,
        notion_pages,
        notion_is_page_empty,
        notion_connect,
        notion_look_up_names,
        notion_want,
    ]
}
