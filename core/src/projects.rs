//! A project is rooted at one paper; its tabs, references and captures cascade on delete
//! while paper-scoped marks survive.

use crate::error::CoreError;
use crate::extraction;
use crate::facade::Core;
use crate::util::{new_id, now};
use crate::venues::short_name;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, Row, SqliteConnection};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Planned,
    Reading,
    Done,
}

impl ProjectStatus {
    pub(crate) const ALL: [ProjectStatus; 3] = [
        ProjectStatus::Planned,
        ProjectStatus::Reading,
        ProjectStatus::Done,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ProjectStatus::Planned => "planned",
            ProjectStatus::Reading => "reading",
            ProjectStatus::Done => "done",
        }
    }

    fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "planned" => Ok(ProjectStatus::Planned),
            "reading" => Ok(ProjectStatus::Reading),
            "done" => Ok(ProjectStatus::Done),
            other => Err(CoreError::Store(format!(
                "unknown project status {other:?}"
            ))),
        }
    }
}

/// Where a paper was left: `y` in points from the top of the page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub page: i32,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub root_paper_key: String,
    /// What the user called it, else the title of its root paper.
    pub name: String,
    /// Of the root paper, when that is known.
    pub title: Option<String>,
    /// Those of the root paper.
    pub authors: Vec<String>,
    pub year: Option<i32>,
    /// The month of that year, as `2026-02`, when it is known.
    pub published: Option<String>,
    pub venue: Option<String>,
    /// What the venue is called in short, when that is known.
    pub venue_short: Option<String>,
    pub status: ProjectStatus,
    /// In the order the tags were made.
    pub tag_ids: Vec<String>,
    /// Marks of the root paper.
    pub highlight_count: i64,
    pub note_count: i64,
    /// None when it was not opened since the app keeps this.
    pub opened_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectTab {
    pub id: String,
    pub project_id: String,
    pub paper_key: String,
    /// The title of the paper.
    pub title: Option<String>,
    /// What the user called the tab.
    pub name: Option<String>,
    pub tab_order: i64,
    pub is_active: bool,
    pub place: Option<Place>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenedProject {
    pub project: Project,
    pub tabs: Vec<ProjectTab>,
}

/// The month of a date, when it is in the year that is shown.
fn month_in(year: Option<i32>, date: &str) -> Option<&str> {
    // OpenAlex writes the first of January for a work of which it knows only the year.
    let month = date.get(..7).filter(|_| !date.ends_with("-01-01"))?;
    (month.get(..4)?.parse().ok() == year).then_some(month)
}

fn project_from(row: &SqliteRow) -> Result<Project, CoreError> {
    let year: Option<i32> = row.try_get("identity_year")?;
    let date: Option<String> = row.try_get("publication_date")?;
    let venue: Option<String> = row.try_get("identity_venue")?;
    Ok(Project {
        id: row.try_get("id")?,
        root_paper_key: row.try_get("root_paper_key")?,
        name: row.try_get("shown_name")?,
        title: row.try_get("identity_title")?,
        authors: serde_json::from_str(row.try_get("identity_authors")?)?,
        year,
        published: date
            .and_then(|date| month_in(year, &date).map(str::to_owned)),
        venue_short: venue.as_deref().and_then(short_name),
        venue,
        status: ProjectStatus::parse(row.try_get("status")?)?,
        tag_ids: serde_json::from_str(row.try_get("tag_ids")?)?,
        highlight_count: row.try_get("highlight_count")?,
        note_count: row.try_get("note_count")?,
        opened_at: row.try_get("opened_at")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

async fn tabs_of(
    project_id: &str,
    on: &mut SqliteConnection,
) -> Result<Vec<ProjectTab>, CoreError> {
    let rows = sqlx::query(AssertSqlSafe(format!(
        "{TABS} WHERE t.project_id = ? ORDER BY t.tab_order"
    )))
    .bind(project_id)
    .fetch_all(on)
    .await?;
    rows.iter().map(tab_from).collect()
}

fn tab_from(row: &SqliteRow) -> Result<ProjectTab, CoreError> {
    let page: Option<i32> = row.try_get("place_page")?;
    let y: Option<f64> = row.try_get("place_y")?;
    Ok(ProjectTab {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        paper_key: row.try_get("paper_key")?,
        title: row.try_get("identity_title")?,
        name: row.try_get("name")?,
        tab_order: row.try_get("tab_order")?,
        is_active: row.try_get("is_active")?,
        place: page.zip(y).map(|(page, y)| Place { page, y }),
    })
}

const PROJECTS: &str = "SELECT p.id, p.root_paper_key, COALESCE(p.name, l.identity_title, p.root_paper_key) AS shown_name, l.identity_title, \
     COALESCE(l.identity_authors, '[]') AS identity_authors, l.identity_year, l.identity_venue, \
     (SELECT json_extract(w.payload, '$.publication_date') FROM openalex_works w WHERE w.openalex_id = p.root_paper_key) AS publication_date, \
     p.status, p.opened_at, p.created_at, p.updated_at, \
     (SELECT json_group_array(id) FROM (SELECT g.id FROM project_tags o JOIN tags g ON g.id = o.tag_id \
     WHERE o.project_id = p.id ORDER BY g.created_at, g.rowid)) AS tag_ids, \
     (SELECT COUNT(*) FROM highlights h WHERE h.paper_key = p.root_paper_key) AS highlight_count, \
     (SELECT COUNT(*) FROM sticky_notes n WHERE n.paper_key = p.root_paper_key) AS note_count \
     FROM projects p LEFT JOIN local_papers l ON l.paper_key = p.root_paper_key";
const TABS: &str = "SELECT t.id, t.project_id, t.paper_key, l.identity_title, t.name, t.tab_order, t.is_active, t.place_page, t.place_y \
     FROM project_tabs t LEFT JOIN local_papers l ON l.paper_key = t.paper_key";

pub struct Projects<'a> {
    pub(crate) core: &'a Core,
}

impl Core {
    pub fn projects(&self) -> Projects<'_> {
        Projects { core: self }
    }
}

impl Projects<'_> {
    /// Every project, the one used last first.
    pub async fn list(&self) -> Result<Vec<Project>, CoreError> {
        let library = self.core.library()?;
        let rows = sqlx::query(AssertSqlSafe(format!(
            "{PROJECTS} ORDER BY p.updated_at DESC"
        )))
        .fetch_all(library.store.pool())
        .await?;
        rows.iter().map(project_from).collect()
    }

    pub async fn recent(&self, limit: u32) -> Result<Vec<Project>, CoreError> {
        let library = self.core.library()?;
        let rows = sqlx::query(AssertSqlSafe(format!(
            "{PROJECTS} ORDER BY p.updated_at DESC LIMIT ?"
        )))
        .bind(limit as i64)
        .fetch_all(library.store.pool())
        .await?;
        rows.iter().map(project_from).collect()
    }

    pub async fn get(&self, id: &str) -> Result<Option<Project>, CoreError> {
        let library = self.core.library()?;
        let row = sqlx::query(AssertSqlSafe(format!("{PROJECTS} WHERE p.id = ?")))
            .bind(id)
            .fetch_optional(library.store.pool())
            .await?;
        row.as_ref().map(project_from).transpose()
    }

    pub(crate) async fn require(&self, id: &str) -> Result<Project, CoreError> {
        self.get(id)
            .await?
            .ok_or_else(|| CoreError::InvalidInput(format!("no project {id}")))
    }

    /// The project rooted at a paper. When there is none it is made, with the paper open in its
    /// first tab. Fails with `NotHeld` when the paper has no PDF in the folder.
    pub async fn start(&self, root_paper_key: &str) -> Result<Project, CoreError> {
        self.core.notion().bring_back(root_paper_key).await?;
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let root_paper_key = keys.now(root_paper_key);
        library.layout.require_held(root_paper_key)?;
        // Looked for in the change itself, as two may want to start it at once.
        let mut tx = library.store.begin().await?;
        let existing: Option<String> = sqlx::query_scalar(
            "SELECT id FROM projects WHERE root_paper_key = ? ORDER BY updated_at DESC",
        )
        .bind(root_paper_key)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = existing {
            drop(tx);
            return self.require(&id).await;
        }
        let (id, stamp) = (new_id(), now());
        sqlx::query(
            "INSERT INTO projects (id, root_paper_key, status, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(root_paper_key)
        .bind(ProjectStatus::Planned.as_str())
        .bind(&stamp)
        .bind(&stamp)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO project_tabs (id, project_id, paper_key, tab_order, is_active) VALUES (?, ?, ?, 0, 1)",
        )
        .bind(new_id())
        .bind(&id)
        .bind(root_paper_key)
        .execute(&mut *tx)
        .await?;
        extraction::seed_if_read(&mut tx, &id, root_paper_key).await?;
        tx.commit().await?;
        self.core.background_queue().wake();
        self.require(&id).await
    }

    pub(crate) async fn rooted_at(&self, paper_key: &str) -> Result<Vec<String>, CoreError> {
        let library = self.core.library()?;
        let ids = sqlx::query_scalar("SELECT id FROM projects WHERE root_paper_key = ?");
        Ok(ids.bind(paper_key).fetch_all(library.store.pool()).await?)
    }

    /// Deletes those of the projects whose paper has another one, unless the user put something
    /// into them. Marks belong to the paper and stay.
    pub(crate) async fn make_way(&self, ids: &[String]) -> Result<(), CoreError> {
        let library = self.core.library()?;
        for id in ids {
            sqlx::query(
                "DELETE FROM projects WHERE id = ?1 AND name IS NULL AND status IN ('planned', 'reading') \
                 AND EXISTS (SELECT 1 FROM projects o WHERE o.root_paper_key = projects.root_paper_key AND o.id != ?1) \
                 AND NOT EXISTS (SELECT 1 FROM project_tags WHERE project_id = ?1) \
                 AND NOT EXISTS (SELECT 1 FROM captures WHERE project_id = ?1) \
                 AND NOT EXISTS (SELECT 1 FROM project_tabs WHERE project_id = ?1 AND paper_key != projects.root_paper_key) \
                 AND NOT EXISTS (SELECT 1 FROM project_references WHERE project_id = ?1 AND (origin = 'user' OR is_hidden))",
            )
            .bind(id)
            .execute(library.store.pool())
            .await?;
        }
        Ok(())
    }

    /// Draws the page that an opened project shows first, at `scale` pixels per PDF point, so that
    /// it is there when the project is opened. Fails with `NotHeld` when the PDF is not in the
    /// folder.
    pub async fn prepare(&self, id: &str, scale: f64) -> Result<(), CoreError> {
        let tabs = self.tabs(id).await?;
        let (paper_key, page) = match tabs.into_iter().find(|tab| tab.is_active) {
            Some(tab) => (tab.paper_key, tab.place.map_or(1, |place| place.page)),
            None => (self.require(id).await?.root_paper_key, 1),
        };
        if self.core.is_unfinished(&paper_key).await? {
            return Ok(());
        }
        self.core
            .pdf()
            .page_picture(&paper_key, page, scale)
            .await?;
        Ok(())
    }

    /// Opens a project: a planned project becomes reading, its recency is bumped, and its
    /// tabs come back for the client to restore, the one of its root paper always among them.
    pub async fn open(&self, id: &str) -> Result<OpenedProject, CoreError> {
        let library = self.core.library()?;
        let mut project = self.require(id).await?;
        let stamp = now();
        if project.status == ProjectStatus::Planned {
            project.status = ProjectStatus::Reading;
        }
        project.updated_at = stamp.clone();
        project.opened_at = Some(stamp.clone());
        let tabs = self.tabs(id).await?;
        let mut tx = library.store.begin().await?;
        sqlx::query("UPDATE projects SET status = ?, updated_at = ?, opened_at = ? WHERE id = ?")
            .bind(project.status.as_str())
            .bind(&stamp)
            .bind(&stamp)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if !tabs.iter().any(|t| t.paper_key == project.root_paper_key) {
            sqlx::query(
                "INSERT INTO project_tabs (id, project_id, paper_key, tab_order, is_active) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(new_id())
            .bind(id)
            .bind(&project.root_paper_key)
            .bind(tabs.first().map_or(0, |first| first.tab_order - 1))
            .bind(tabs.is_empty())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        let tabs = self.tabs(id).await?;
        Ok(OpenedProject { project, tabs })
    }

    pub async fn set_status(&self, id: &str, status: ProjectStatus) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE projects SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    /// A blank name gives it the title of its paper back.
    pub async fn rename(&self, id: &str, name: &str) -> Result<(), CoreError> {
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        let library = self.core.library()?;
        sqlx::query("UPDATE projects SET name = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    /// Gives the project these tags and no others. Fails with `InvalidInput` when there is no such
    /// project or tag.
    pub async fn set_tags(&self, id: &str, tag_ids: &[String]) -> Result<(), CoreError> {
        self.require(id).await?;
        let library = self.core.library()?;
        let mut tx = library.store.begin().await?;
        sqlx::query("DELETE FROM project_tags WHERE project_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for tag_id in tag_ids {
            sqlx::query("INSERT OR IGNORE INTO project_tags (project_id, tag_id) VALUES (?, ?)")
                .bind(id)
                .bind(tag_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| match error.as_database_error() {
                    Some(e) if e.is_foreign_key_violation() => {
                        CoreError::InvalidInput("There is no such tag.".to_owned())
                    }
                    _ => error.into(),
                })?;
        }
        Ok(tx.commit().await?)
    }

    /// Removes the project and everything it owns. Papers on disk, highlights and sticky
    /// notes are paper-scoped and stay.
    pub async fn delete(&self, id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("DELETE FROM projects WHERE id = ?")
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn tabs(&self, project_id: &str) -> Result<Vec<ProjectTab>, CoreError> {
        let library = self.core.library()?;
        let mut on = library.store.pool().acquire().await?;
        tabs_of(project_id, &mut on).await
    }

    /// Opens `paper_key` in the project and makes it the active tab; a tab already showing
    /// that paper is activated instead of duplicated. Fails with `NotHeld` when the paper has no
    /// PDF in the folder.
    pub async fn open_tab(
        &self,
        project_id: &str,
        paper_key: &str,
    ) -> Result<Vec<ProjectTab>, CoreError> {
        let library = self.core.library()?;
        let now = library.keys.read().await.now(paper_key).to_owned();
        let tabs = self.tabs(project_id).await?;
        let is_open = tabs.iter().any(|tab| tab.paper_key == now);
        if !is_open {
            self.core.notion().bring_back(&now).await?;
        }
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        if !is_open {
            library.layout.require_held(paper_key)?;
        }
        let mut tx = library.store.begin().await?;
        sqlx::query("UPDATE project_tabs SET is_active = 0 WHERE project_id = ?")
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
        let there = sqlx::query(
            "UPDATE project_tabs SET is_active = 1 WHERE project_id = ? AND paper_key = ?",
        )
        .bind(project_id)
        .bind(paper_key)
        .execute(&mut *tx)
        .await?;
        if there.rows_affected() == 0 {
            sqlx::query(
                "INSERT INTO project_tabs (id, project_id, paper_key, tab_order, is_active) VALUES (?1, ?2, ?3, \
                 (SELECT COALESCE(MAX(tab_order), -1) + 1 FROM project_tabs WHERE project_id = ?2), 1)",
            )
            .bind(new_id())
            .bind(project_id)
            .bind(paper_key)
            .execute(&mut *tx)
            .await?;
            extraction::seed_if_read(&mut tx, project_id, paper_key).await?;
        }
        tx.commit().await?;
        self.core.background_queue().wake();
        self.tabs(project_id).await
    }

    pub async fn activate_tab(&self, project_id: &str, tab_id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let mut tx = library.store.begin().await?;
        sqlx::query("UPDATE project_tabs SET is_active = 0 WHERE project_id = ?")
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE project_tabs SET is_active = 1 WHERE id = ? AND project_id = ?")
            .bind(tab_id)
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Names a tab. A blank name gives it the title of its paper back. The tab of the project's
    /// root paper is refused, it is called what the project is.
    pub async fn rename_tab(
        &self,
        project_id: &str,
        tab_id: &str,
        name: &str,
    ) -> Result<Vec<ProjectTab>, CoreError> {
        let library = self.core.library()?;
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        let written = sqlx::query(
            "UPDATE project_tabs SET name = ?1 WHERE id = ?2 AND project_id = ?3 AND paper_key != \
             (SELECT root_paper_key FROM projects WHERE id = ?3)",
        )
        .bind(name)
        .bind(tab_id)
        .bind(project_id)
        .execute(library.store.pool())
        .await?;
        if written.rows_affected() == 0 {
            return Err(CoreError::InvalidInput(
                "The main paper of a project is called what the project is.".to_owned(),
            ));
        }
        self.tabs(project_id).await
    }

    /// Puts the tabs of a project in a new order. Fails with `InvalidInput` when `tab_ids` are not
    /// exactly its tabs.
    pub async fn order_tabs(
        &self,
        project_id: &str,
        tab_ids: &[String],
    ) -> Result<Vec<ProjectTab>, CoreError> {
        let library = self.core.library()?;
        let mut tx = library.store.begin().await?;
        let mut own: Vec<String> =
            sqlx::query_scalar("SELECT id FROM project_tabs WHERE project_id = ?")
                .bind(project_id)
                .fetch_all(&mut *tx)
                .await?;
        let mut given = tab_ids.to_vec();
        own.sort();
        given.sort();
        if own != given {
            return Err(CoreError::InvalidInput(
                "the new order does not have exactly the tabs of the project".to_owned(),
            ));
        }
        for (order, id) in (0_i64..).zip(tab_ids) {
            sqlx::query("UPDATE project_tabs SET tab_order = ? WHERE id = ?")
                .bind(order)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.tabs(project_id).await
    }

    /// Keeps where the paper of a tab was left. A tab that was closed meanwhile is no failure.
    pub async fn set_place(&self, tab_id: &str, place: Place) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let paper_key: Option<String> =
            sqlx::query_scalar("SELECT paper_key FROM project_tabs WHERE id = ?")
                .bind(tab_id)
                .fetch_optional(library.store.pool())
                .await?;
        let Some(paper_key) = paper_key else {
            return Ok(());
        };
        let page_count = self.core.pdf().page_count(&paper_key).await?;
        if !(1..=page_count).contains(&place.page) || !place.y.is_finite() {
            return Err(CoreError::InvalidInput(format!(
                "page {} of {page_count} is no place in the paper",
                place.page
            )));
        }
        sqlx::query("UPDATE project_tabs SET place_page = ?, place_y = ? WHERE id = ?")
            .bind(place.page)
            .bind(place.y)
            .bind(tab_id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    /// Closes a tab; when it was active, the tab before it (else the first) becomes active.
    /// The tab of the project's root paper is refused.
    pub async fn close_tab(
        &self,
        project_id: &str,
        tab_id: &str,
    ) -> Result<Vec<ProjectTab>, CoreError> {
        let library = self.core.library()?;
        let root = self.require(project_id).await?.root_paper_key;
        let mut tx = library.store.begin().await?;
        let tabs = tabs_of(project_id, &mut tx).await?;
        let Some(closing) = tabs.iter().find(|t| t.id == tab_id) else {
            return Ok(tabs);
        };
        if closing.paper_key == root {
            return Err(CoreError::InvalidInput(
                "The main paper of a project cannot be closed.".to_owned(),
            ));
        }
        sqlx::query("DELETE FROM project_tabs WHERE id = ?")
            .bind(tab_id)
            .execute(&mut *tx)
            .await?;
        if closing.is_active {
            let remaining: Vec<&ProjectTab> = tabs.iter().filter(|t| t.id != tab_id).collect();
            let next = remaining
                .iter()
                .rfind(|t| t.tab_order < closing.tab_order)
                .or(remaining.first());
            if let Some(next) = next {
                sqlx::query("UPDATE project_tabs SET is_active = 1 WHERE id = ?")
                    .bind(&next.id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        self.tabs(project_id).await
    }
}
