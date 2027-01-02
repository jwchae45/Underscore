//! Reads the papers of the projects without being asked, so that they are read when they are opened.

use crate::apis::Task;
use crate::error::{CoreError, ErrorDto};
use crate::facade::Core;
use crate::ocr::in_background;
use crate::turn::Turn;
use serde::Serialize;
use starship_battery::{Manager, State};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::Notify;

/// The system is asked again after this time, as it does not tell when the power is back.
const RESTS: Duration = Duration::from_secs(30);

/// In the order they are done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// The letters of a page that has none in the PDF.
    Scan,
    /// Where the formulas, figures and tables of a page are.
    Places,
    /// What the passages of a page mean.
    Meanings,
    /// The LaTeX of the formulas of a page.
    Formulas,
}

/// The models that papers are read with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Models {
    /// Who reads scans, `None` when an API is chosen that cannot be asked.
    scans: Option<String>,
    /// Whether formulas can be looked for.
    places: bool,
    /// Who reads them, empty for the models on this machine.
    formulas: Option<String>,
    /// The name of the one that finds passages.
    meanings: Option<String>,
}

/// A page of which more is known now, or that could not be read.
#[derive(Debug, Clone, Serialize)]
pub struct PageRead {
    pub paper_key: String,
    pub page: i32,
    pub kind: Reading,
    pub error: Option<ErrorDto>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BackgroundState {
    /// The paper that is being read.
    pub paper_key: Option<String>,
    /// What is being read of it.
    pub kind: Option<Reading>,
    /// How many of its pages are left to be read for that.
    pub pages_left: usize,
    /// It waits for the power to be back.
    pub is_saving_energy: bool,
    /// It waits for the translation model to leave the memory.
    pub is_saving_memory: bool,
}

#[derive(Default)]
struct Known {
    library: Option<PathBuf>,
    looked_at: Option<(String, i32)>,
    /// The papers that nothing is left to do for, with the models there were. What one model has
    /// read for the search by meaning takes the place of what another has.
    done: HashMap<String, Models>,
    /// How often some of a paper was changed.
    changes: u64,
    /// How often the user asked for some of a paper to be read in another way.
    asked: u64,
    state: BackgroundState,
}

#[derive(Default)]
pub(crate) struct Queue {
    known: Mutex<Known>,
    changed: Notify,
}

impl Queue {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// There may be more to read.
    pub fn wake(&self) {
        self.changed.notify_one();
    }

    /// Some of a paper has other letters now.
    pub fn again(&self, paper_key: &str) {
        let mut known = self.known();
        known.done.remove(paper_key);
        known.changes += 1;
        self.wake();
    }

    /// The user wants the letters of a paper from elsewhere, before anything else is read of it.
    pub fn ask(&self, paper_key: &str) {
        self.known().asked += 1;
        self.again(paper_key);
    }

    /// Forgets what was read when it was in another library.
    pub fn serve(&self, papers_dir: &Path) {
        let mut known = self.known();
        if known.library.as_deref() != Some(papers_dir) {
            *known = Known {
                library: Some(papers_dir.to_owned()),
                ..Default::default()
            };
        }
    }

    /// For another library.
    pub fn restart(&self) {
        *self.known() = Known::default();
        self.wake();
    }
}

pub struct Background<'a> {
    core: &'a Core,
}

impl Core {
    pub fn background(&self) -> Background<'_> {
        Background { core: self }
    }
}

impl Background<'_> {
    pub fn state(&self) -> BackgroundState {
        let state = self.core.background_queue().known().state.clone();
        BackgroundState {
            is_saving_memory: state.pages_left > 0 && self.core.resources().is_background_waiting(),
            ..state
        }
    }

    /// What the user looks at is read first, and the pages near to it. A paper that comes into view
    /// is tried again when some of it could not be read.
    pub fn look(&self, paper_key: &str, page: i32) {
        let queue = self.core.background_queue();
        let mut known = queue.known();
        let before = known.looked_at.replace((paper_key.to_owned(), page));
        if before.is_none_or(|(before, _)| before != paper_key) {
            known.done.remove(paper_key);
            queue.wake();
            self.core.resources().turned_away();
        }
    }

    /// Reads for as long as it is polled, and tells of every page. For the app.
    pub async fn run(&self, tell: impl Fn(PageRead)) {
        let queue = self.core.background_queue();
        let mut turn = None;
        loop {
            if turn.is_none() {
                // Another program holds it for a moment when it looks whether the app is running.
                turn = Turn::of_app(&self.core.config().app_config_dir).unwrap_or(None);
            }
            let is_saving_energy = self.is_saving_energy().await;
            if !is_saving_energy {
                // Without a library there is none, until one is opened.
                if let Ok(Some(paper_key)) = self.next().await {
                    self.read(&paper_key, &|| true, &tell).await;
                    continue;
                }
            }
            queue.known().state = BackgroundState {
                is_saving_energy,
                ..Default::default()
            };
            let changed = queue.changed.notified();
            if is_saving_energy {
                let _ = tokio::time::timeout(RESTS, changed).await;
            } else {
                changed.await;
            }
        }
    }

    /// Reads what is left while neither the app nor another program reads, and for as long as it is
    /// wanted. For a program beside the app.
    pub async fn run_without_app(&self, is_wanted: impl Fn() -> bool) -> Result<(), CoreError> {
        let config_dir = &self.core.config().app_config_dir;
        let Some(_turn) = Turn::of_reader(config_dir)? else {
            return Ok(());
        };
        let goes_on = || is_wanted() && matches!(Turn::is_app_running(config_dir), Ok(false));
        while goes_on() && !self.is_saving_energy().await {
            let Some(paper_key) = self.next().await? else {
                break;
            };
            self.read(&paper_key, &goes_on, &|_| {}).await;
        }
        Ok(())
    }

    async fn is_saving_energy(&self) -> bool {
        let settings = self.core.settings().get().await;
        if settings.map_or(true, |settings| settings.background_on_battery) {
            return false;
        }
        let is_discharging = || {
            let batteries = Manager::new().and_then(|manager| manager.batteries());
            batteries.is_ok_and(|mut batteries| {
                batteries.any(|one| one.is_ok_and(|one| one.state() == State::Discharging))
            })
        };
        tokio::task::spawn_blocking(is_discharging)
            .await
            .unwrap_or(false)
    }

    async fn models(&self) -> Models {
        Models {
            scans: self.core.ocr().reader().await,
            places: self.core.formulas().can_look().await,
            formulas: self.core.formulas().reader().await,
            meanings: self.core.meanings().reader().await,
        }
    }

    /// The paper the user looks at, else one of the project that was used last.
    async fn next(&self) -> Result<Option<String>, CoreError> {
        let library = self.core.library()?;
        let used: Vec<String> = sqlx::query_scalar(
            "SELECT paper_key FROM (SELECT root_paper_key AS paper_key, updated_at FROM projects \
             UNION ALL SELECT t.paper_key, p.updated_at FROM project_tabs t JOIN projects p ON p.id = t.project_id) \
             GROUP BY paper_key ORDER BY MAX(updated_at) DESC",
        )
        .fetch_all(library.store.pool())
        .await?;
        let models = self.models().await;
        let papers: Vec<String> = {
            let known = self.core.background_queue().known();
            let looked_at = known.looked_at.iter().map(|(paper_key, _)| paper_key);
            let papers = looked_at.cloned().chain(used);
            papers
                .filter(|paper| known.done.get(paper) != Some(&models))
                .collect()
        };
        for paper in papers {
            if !self.core.is_unfinished(&paper).await? {
                return Ok(Some(paper));
            }
        }
        Ok(None)
    }

    /// Reads what is left of a paper, until there is another one to be read before it.
    async fn read(&self, paper_key: &str, goes_on: &impl Fn() -> bool, tell: &impl Fn(PageRead)) {
        let queue = self.core.background_queue();
        let models = self.models().await;
        let (changes, asked) = {
            let mut known = queue.known();
            known.done.remove(paper_key);
            (known.changes, known.asked)
        };
        let mut left = self.left(paper_key, &models).await.unwrap_or_default();
        while let Some((kind, page)) = self.nearest(paper_key, &left) {
            queue.known().state = BackgroundState {
                paper_key: Some(paper_key.to_owned()),
                kind: Some(kind),
                pages_left: left.iter().filter(|(other, _)| *other == kind).count(),
                ..Default::default()
            };
            let tell = |error: Option<CoreError>| {
                tell(PageRead {
                    paper_key: paper_key.to_owned(),
                    page,
                    kind,
                    error: error.map(ErrorDto::from),
                })
            };
            let read = in_background(async {
                match kind {
                    Reading::Scan => self.read_scan(paper_key, page).await,
                    Reading::Places => {
                        let formulas = self.core.formulas();
                        let found = formulas.on_page_in_background(paper_key, page).await?;
                        let is_read = found.iter().all(|formula| formula.latex.is_some());
                        if models.formulas.is_some() && !is_read {
                            left.push((Reading::Formulas, page));
                        }
                        Ok(())
                    }
                    Reading::Meanings => self.core.meanings().read(paper_key, page).await,
                    Reading::Formulas => self.read_formulas(paper_key, page, &|| tell(None)).await,
                }
            });
            let read = read.await;
            let task = match kind {
                Reading::Formulas => Some(Task::Formulas),
                Reading::Meanings => Some(Task::Meanings),
                Reading::Scan => Some(Task::Scans),
                Reading::Places => None,
            };
            // What a service refuses for one page it refuses for the next.
            let is_refused = match task.filter(|_| read.is_err()) {
                Some(task) => matches!(self.core.apis().used(task).await, Ok(Some(_))),
                None => false,
            };
            tell(read.err());
            left.retain(|one| *one != (kind, page) && !(is_refused && one.0 == kind));
            let is_first = matches!(self.next().await, Ok(Some(first)) if first == paper_key);
            let is_same = self.models().await == models;
            let is_asked = queue.known().asked != asked;
            if is_asked || !is_first || !is_same || !goes_on() || self.is_saving_energy().await {
                return;
            }
        }
        let mut known = queue.known();
        // What was changed meanwhile may be missing in what was left.
        if known.changes == changes {
            known.done.insert(paper_key.to_owned(), models);
        }
    }

    async fn left(
        &self,
        paper_key: &str,
        models: &Models,
    ) -> Result<Vec<(Reading, i32)>, CoreError> {
        self.core.extraction().view(paper_key).await?;
        let scanned = self.core.ocr().pages(paper_key).await?;
        let unread = scanned.iter().filter(|scan| scan.model.is_none());
        let unread = unread.filter(|_| models.scans.is_some());
        let mut left: Vec<_> = unread.map(|scan| (Reading::Scan, scan.page)).collect();
        if models.meanings.is_some() {
            let unread = self.core.meanings().unread(paper_key).await?;
            left.extend(unread.into_iter().map(|page| (Reading::Meanings, page)));
        }
        if models.places {
            let searched = self.core.formulas().pages(paper_key).await?;
            let pages = 1..=self.core.find().pages(paper_key).await?.len() as i32;
            let unsearched = pages.filter(|page| !searched.iter().any(|s| s.page == *page));
            left.extend(unsearched.map(|page| (Reading::Places, page)));
            let unread = searched.iter().filter(|s| {
                models.formulas.is_some() && s.formulas.iter().any(|f| f.latex.is_none())
            });
            left.extend(unread.map(|s| (Reading::Formulas, s.page)));
        }
        Ok(left)
    }

    /// All of the page the user looks at, then one kind after the other, and near pages before far
    /// ones.
    fn nearest(&self, paper_key: &str, left: &[(Reading, i32)]) -> Option<(Reading, i32)> {
        let known = self.core.background_queue().known();
        let looked_at = known
            .looked_at
            .as_ref()
            .filter(|(paper, _)| paper == paper_key)
            .map(|(_, page)| *page);
        let here = looked_at.unwrap_or(1);
        let distance =
            |(kind, page): &&(Reading, i32)| (looked_at != Some(*page), *kind, (page - here).abs());
        left.iter().min_by_key(distance).copied()
    }

    async fn read_scan(&self, paper_key: &str, page: i32) -> Result<(), CoreError> {
        self.core.ocr().read(paper_key, page, None).await
    }

    async fn read_formulas(
        &self,
        paper_key: &str,
        page: i32,
        tell: &impl Fn(),
    ) -> Result<(), CoreError> {
        let formulas = self.core.formulas();
        formulas
            .read_page_in_background(paper_key, page, tell)
            .await
    }
}
