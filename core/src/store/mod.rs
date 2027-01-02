//! The SQLite store under `{papers}/.underscore/underscore.db`; each domain module issues its own
//! queries.

use crate::error::{io_at, CoreError};
use crate::marks;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use sqlx::{AssertSqlSafe, Sqlite, Transaction};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Store {
    pool: SqlitePool,
}

impl Store {
    pub async fn open(store_file: &Path) -> Result<Store, CoreError> {
        if let Some(parent) = store_file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_at(parent, e))?;
        }
        let options = options(store_file)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Delete);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        apply_schema(&pool).await?;
        Ok(Store { pool })
    }

    /// Opens a database that is there and leaves its schema alone.
    pub(crate) async fn attach(store_file: &Path, writable: bool) -> Result<Store, CoreError> {
        // Not SQLite's read-only mode: that cannot roll back what a crash of the app left behind.
        let query_only = if writable { "OFF" } else { "ON" };
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options(store_file).pragma("query_only", query_only))
            .await?;
        if version(&pool).await? != SCHEMA_VERSION {
            return Err(CoreError::Store(
                "the library was made by a version of Underscore that this program does not match"
                    .to_owned(),
            ));
        }
        Ok(Store { pool })
    }

    pub(crate) fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Begins a change. One that began as a reader would fail at its first write, without waiting,
    /// when another change is under way by then.
    pub(crate) async fn begin(&self) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
        self.pool.begin_with("BEGIN IMMEDIATE").await
    }

    /// Closes every connection so the file can be moved or copied.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// Recorded in `PRAGMA user_version`, which a new file reports as 0.
const SCHEMA_VERSION: i64 = 28;
const SCHEMA: &str = include_str!("schema.sql");

fn options(store_file: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(store_file)
        .busy_timeout(Duration::from_secs(5))
        .foreign_keys(true)
}

async fn version(pool: &SqlitePool) -> Result<i64, CoreError> {
    Ok(sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await?)
}

async fn set_version(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(AssertSqlSafe(format!(
        "PRAGMA user_version = {SCHEMA_VERSION}"
    )))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn from_5_to_6(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "ALTER TABLE extractions ADD COLUMN reader INTEGER NOT NULL DEFAULT 1",
        "ALTER TABLE local_papers ADD COLUMN is_searched INTEGER NOT NULL DEFAULT 0",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_6_to_7(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "CREATE TABLE project_groups (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, created_at TEXT NOT NULL)",
        "ALTER TABLE projects ADD COLUMN group_id TEXT REFERENCES project_groups(id) ON DELETE SET NULL",
        "ALTER TABLE projects ADD COLUMN opened_at TEXT",
        "ALTER TABLE project_tabs ADD COLUMN name TEXT",
        "ALTER TABLE project_tabs ADD COLUMN place_page INTEGER",
        "ALTER TABLE project_tabs ADD COLUMN place_y REAL",
        "ALTER TABLE project_tabs ADD COLUMN page_count INTEGER",
        "ALTER TABLE highlights ADD COLUMN name TEXT",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    marks::name_drawn_highlights(tx).await
}

async fn from_7_to_8(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "ALTER TABLE extractions ADD COLUMN links TEXT NOT NULL DEFAULT '[]'",
        "CREATE TABLE work_abstracts (openalex_id TEXT PRIMARY KEY, abstract TEXT)",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_8_to_9(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "ALTER TABLE project_references ADD COLUMN kind TEXT",
        "ALTER TABLE project_references ADD COLUMN venue TEXT",
        "ALTER TABLE project_references ADD COLUMN url TEXT",
        "ALTER TABLE project_references ADD COLUMN is_parsed INTEGER NOT NULL DEFAULT 0",
        "DROP TABLE work_abstracts",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_9_to_10(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "CREATE TABLE texts (file TEXT PRIMARY KEY, reader INTEGER NOT NULL, pages TEXT NOT NULL)",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn from_10_to_11(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "ALTER TABLE project_groups RENAME TO tags",
        "CREATE TABLE project_tags (project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE, \
         tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE, PRIMARY KEY (project_id, tag_id))",
        "INSERT INTO project_tags (project_id, tag_id) SELECT id, group_id FROM projects WHERE group_id IS NOT NULL",
        "ALTER TABLE projects DROP COLUMN group_id",
        "ALTER TABLE project_tabs DROP COLUMN page_count",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_11_to_12(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "ALTER TABLE local_papers ADD COLUMN identity_venue TEXT",
        "ALTER TABLE local_papers ADD COLUMN edits TEXT NOT NULL DEFAULT '{}'",
        "UPDATE local_papers SET identity_venue = (SELECT json_extract(payload, '$.primary_location.source.display_name') \
         FROM openalex_works WHERE openalex_id = paper_key)",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_12_to_13(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query("ALTER TABLE extractions ADD COLUMN floats TEXT NOT NULL DEFAULT '[]'")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn from_13_to_14(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "CREATE TABLE figure_edits (id TEXT PRIMARY KEY, paper_key TEXT NOT NULL, page INTEGER NOT NULL, \
         original TEXT, rect TEXT, created_at TEXT NOT NULL)",
        "CREATE INDEX idx_figure_edits_paper ON figure_edits (paper_key)",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_14_to_15(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "CREATE TABLE ocr_pages (file TEXT NOT NULL, page INTEGER NOT NULL, model TEXT NOT NULL, \
         lines TEXT NOT NULL, read_at TEXT NOT NULL, PRIMARY KEY (file, page))",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn from_15_to_16(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "CREATE TABLE formulas (file TEXT NOT NULL, page INTEGER NOT NULL, found TEXT NOT NULL, \
         regions TEXT NOT NULL, PRIMARY KEY (file, page))",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// The model that read them left out zeros.
async fn from_16_to_17(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query("DELETE FROM formulas")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn from_17_to_18(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "CREATE TABLE meanings (file TEXT NOT NULL, page INTEGER NOT NULL, passages TEXT NOT NULL, \
         vectors BLOB NOT NULL, PRIMARY KEY (file, page))",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn from_18_to_19(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "CREATE TABLE paper_links (arxiv_id TEXT PRIMARY KEY, repository TEXT, site TEXT, \
         asked_at TEXT NOT NULL)",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn from_21_to_22(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "ALTER TABLE meanings ADD COLUMN model TEXT NOT NULL DEFAULT \
         'onnx-community/embeddinggemma-2-ONNX@daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/model_q4.onnx'",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// A text box takes any color, no longer only those of highlights.
async fn from_22_to_23(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "ALTER TABLE text_boxes ADD COLUMN color TEXT",
        "UPDATE text_boxes SET color = CASE color_id WHEN 'H1' THEN '#fbbc04' \
         WHEN 'H2' THEN '#34a853' WHEN 'H3' THEN '#4285f4' WHEN 'H4' THEN '#e94235' \
         WHEN 'H5' THEN '#4285f4' END",
        "ALTER TABLE text_boxes DROP COLUMN color_id",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_24_to_25(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query("CREATE TABLE semantic_scholar_lists (paper TEXT PRIMARY KEY, cited TEXT NOT NULL)")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Formulas so large that they were read with less than two pixels a point are read again.
async fn from_25_to_26(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "UPDATE formulas SET found = (SELECT json_group_array(json(CASE \
         WHEN value ->> '$.bounds.w' * (value ->> '$.bounds.h') > 20000 \
         THEN json_set(value, '$.latex', NULL) ELSE value END) ORDER BY key) FROM json_each(found)) \
         WHERE found <> '[]'",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn from_26_to_27(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query("ALTER TABLE ocr_pages ADD COLUMN is_instead INTEGER NOT NULL DEFAULT 0")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn from_27_to_28(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query(
        "CREATE TABLE api_uses ( \
           api TEXT NOT NULL, \
           model TEXT NOT NULL, \
           task TEXT NOT NULL, \
           day TEXT NOT NULL, \
           requests INTEGER NOT NULL, \
           input_tokens INTEGER, \
           output_tokens INTEGER, \
           characters INTEGER, \
           PRIMARY KEY (api, model, task, day) \
         )",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn from_23_to_24(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    sqlx::query("ALTER TABLE text_boxes ADD COLUMN is_formula INTEGER NOT NULL DEFAULT 0")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn from_20_to_21(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for statement in [
        "CREATE TABLE text_boxes (id TEXT PRIMARY KEY, paper_key TEXT NOT NULL, \
         page INTEGER NOT NULL, x REAL NOT NULL, y REAL NOT NULL, w REAL NOT NULL, \
         h REAL NOT NULL, text TEXT NOT NULL, size_pt REAL NOT NULL, \
         color_id TEXT CHECK (color_id IN ('H1', 'H2', 'H3', 'H4', 'H5')), \
         created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
        "CREATE INDEX idx_text_boxes_paper ON text_boxes (paper_key)",
    ] {
        sqlx::query(statement).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn from_19_to_20(tx: &mut Transaction<'_, Sqlite>) -> Result<(), CoreError> {
    for table in [
        "CREATE TABLE papers_in_notion (paper_key TEXT PRIMARY KEY, page_id TEXT, \
         sha256 TEXT NOT NULL DEFAULT '', properties TEXT NOT NULL DEFAULT '')",
        "CREATE TABLE papers_refused (paper_key TEXT PRIMARY KEY, bytes INTEGER NOT NULL, \
         is_told INTEGER NOT NULL DEFAULT 0)",
        "CREATE TABLE paper_openings (paper_key TEXT PRIMARY KEY, times INTEGER NOT NULL, \
         opened_at TEXT NOT NULL)",
    ] {
        sqlx::query(table).execute(&mut **tx).await?;
    }
    Ok(())
}

async fn apply_schema(pool: &SqlitePool) -> Result<(), CoreError> {
    let found = version(pool).await?;
    if found == SCHEMA_VERSION {
        return Ok(());
    }
    if (5..SCHEMA_VERSION).contains(&found) {
        let mut tx = pool.begin().await?;
        if found < 6 {
            from_5_to_6(&mut tx).await?;
        }
        if found < 7 {
            from_6_to_7(&mut tx).await?;
        }
        if found < 8 {
            from_7_to_8(&mut tx).await?;
        }
        if found < 9 {
            from_8_to_9(&mut tx).await?;
        }
        if found < 10 {
            from_9_to_10(&mut tx).await?;
        }
        if found < 11 {
            from_10_to_11(&mut tx).await?;
        }
        if found < 12 {
            from_11_to_12(&mut tx).await?;
        }
        if found < 13 {
            from_12_to_13(&mut tx).await?;
        }
        if found < 14 {
            from_13_to_14(&mut tx).await?;
        }
        if found < 15 {
            from_14_to_15(&mut tx).await?;
        }
        if found < 16 {
            from_15_to_16(&mut tx).await?;
        }
        if found < 17 {
            from_16_to_17(&mut tx).await?;
        }
        if found < 18 {
            from_17_to_18(&mut tx).await?;
        }
        if found < 19 {
            from_18_to_19(&mut tx).await?;
        }
        if found < 20 {
            from_19_to_20(&mut tx).await?;
        }
        if found < 21 {
            from_20_to_21(&mut tx).await?;
        }
        if found < 22 {
            from_21_to_22(&mut tx).await?;
        }
        if found < 23 {
            from_22_to_23(&mut tx).await?;
        }
        if found < 24 {
            from_23_to_24(&mut tx).await?;
        }
        if found < 25 {
            from_24_to_25(&mut tx).await?;
        }
        if found < 26 {
            from_25_to_26(&mut tx).await?;
        }
        if found < 27 {
            from_26_to_27(&mut tx).await?;
        }
        from_27_to_28(&mut tx).await?;
        set_version(&mut tx).await?;
        return Ok(tx.commit().await?);
    }
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master")
        .fetch_one(pool)
        .await?;
    if tables > 0 {
        return Err(CoreError::Store(
            "its database was made by another version of Underscore; choose another folder"
                .to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    sqlx::query(SCHEMA).execute(&mut *tx).await?;
    set_version(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}
