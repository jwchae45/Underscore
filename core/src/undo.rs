//! What a change did to the library, so that the user can take it back later.

use crate::error::CoreError;
use crate::facade::Core;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::{AssertSqlSafe, Row, SqliteConnection};
use std::collections::btree_map::{BTreeMap, Entry};

/// What AI apps can change, those that others refer to first.
const TABLES: [&str; 10] = [
    "tags",
    "projects",
    "project_tags",
    "project_tabs",
    "project_references",
    "local_papers",
    "highlights",
    "sticky_notes",
    "text_boxes",
    "captures",
];

/// These change while the user reads, so they neither stop an undo nor are put back by one.
const PASSING: [&str; 6] = [
    "opened_at",
    "updated_at",
    "is_active",
    "tab_order",
    "place_page",
    "place_y",
];

type Columns = Map<String, Value>;

/// A row that is new, gone or different.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RowChange {
    table: String,
    /// Its primary key.
    key: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<Columns>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<Columns>,
}

impl RowChange {
    /// Takes in the next change of the same row.
    fn goes_on(&mut self, before: Option<Columns>, after: Option<Columns>) {
        // What somebody else has changed in between is no part of this change.
        if let (Some(first), Some(last), Some(now)) = (&mut self.before, &self.after, before) {
            for (name, value) in now {
                if last.get(&name) != Some(&value) {
                    first.insert(name, value);
                }
            }
        }
        self.after = after;
    }
}

struct Table {
    name: &'static str,
    columns: Vec<String>,
    key: Vec<String>,
}

impl Table {
    async fn of(name: &'static str, on: &mut SqliteConnection) -> Result<Table, CoreError> {
        let about = sqlx::query("SELECT name, pk FROM pragma_table_info(?) ORDER BY pk")
            .bind(name)
            .fetch_all(on)
            .await?;
        let mut table = Table {
            name,
            columns: Vec::new(),
            key: Vec::new(),
        };
        for column in about {
            let name: String = column.try_get("name")?;
            if column.try_get::<i64, _>("pk")? > 0 {
                table.key.push(name.clone());
            }
            table.columns.push(name);
        }
        Ok(table)
    }

    /// A row as a JSON object, of `OLD.` or `NEW.` in a trigger.
    fn object(&self, row: &str) -> String {
        let pairs = self.columns.iter();
        let pairs = pairs.map(|name| format!("'{name}', {row}{name}"));
        format!("json_object({})", pairs.collect::<Vec<_>>().join(", "))
    }

    /// Finds the row whose key is bound as a JSON array.
    fn is_key(&self) -> String {
        let parts = self.key.iter().enumerate();
        let parts = parts.map(|(at, name)| format!("{name} = json_extract(?1, '$[{at}]')"));
        parts.collect::<Vec<_>>().join(" AND ")
    }

    async fn row(
        &self,
        key: &str,
        on: &mut SqliteConnection,
    ) -> Result<Option<Columns>, CoreError> {
        let query = format!(
            "SELECT {} FROM {} WHERE {}",
            self.object(""),
            self.name,
            self.is_key()
        );
        let row: Option<String> = sqlx::query_scalar(AssertSqlSafe(query))
            .bind(key)
            .fetch_optional(on)
            .await?;
        Ok(row.map(|row| serde_json::from_str(&row)).transpose()?)
    }
}

/// The columns that differ, without those that pass.
fn differing<'a>(a: &'a Columns, b: &'a Columns) -> impl Iterator<Item = &'a String> {
    a.keys()
        .filter(|name| !PASSING.contains(&name.as_str()) && a.get(*name) != b.get(*name))
}

impl Core {
    /// Keeps what is changed through this core from now on, and nothing that another program or
    /// another core changes meanwhile. For a core that was attached, which has one connection.
    pub async fn record(&self) -> Result<(), CoreError> {
        let library = self.library()?;
        let mut on = library.store.pool().acquire().await?;
        // Without it a row that is replaced is not told of as gone.
        sqlx::query("PRAGMA recursive_triggers = ON")
            .execute(&mut *on)
            .await?;
        sqlx::query(
            "CREATE TEMP TABLE recorded (step INTEGER PRIMARY KEY, name TEXT, key TEXT, before TEXT, after TEXT)",
        )
        .execute(&mut *on)
        .await?;
        for name in TABLES {
            let table = Table::of(name, &mut on).await?;
            let (old, new) = (table.object("OLD."), table.object("NEW."));
            for (event, row, before, after) in [
                ("INSERT", "NEW.", "NULL", &*new),
                ("UPDATE", "OLD.", &*old, &*new),
                ("DELETE", "OLD.", &*old, "NULL"),
            ] {
                let key = table.key.iter().map(|name| format!("{row}{name}"));
                let key = key.collect::<Vec<_>>().join(", ");
                let trigger = format!(
                    "CREATE TEMP TRIGGER recorded_{name}_{event} AFTER {event} ON main.{name} BEGIN \
                     INSERT INTO recorded (name, key, before, after) \
                     VALUES ('{name}', json_array({key}), {before}, {after}); END"
                );
                sqlx::query(AssertSqlSafe(trigger)).execute(&mut *on).await?;
            }
        }
        Ok(())
    }

    /// What was changed since [`Self::record`], one for each row.
    pub async fn recorded(&self) -> Result<Vec<RowChange>, CoreError> {
        let library = self.library()?;
        let steps: Vec<(String, String, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT name, key, before, after FROM recorded ORDER BY step")
                .fetch_all(library.store.pool())
                .await?;
        let columns = |row: Option<String>| -> Result<Option<Columns>, CoreError> {
            Ok(row.map(|row| serde_json::from_str(&row)).transpose()?)
        };
        let mut changes: BTreeMap<(String, String), RowChange> = BTreeMap::new();
        for (table, key, before, after) in steps {
            let (before, after) = (columns(before)?, columns(after)?);
            match changes.entry((table, key)) {
                Entry::Vacant(first) => {
                    let (table, key) = first.key().clone();
                    first.insert(RowChange {
                        table,
                        key: serde_json::from_str(&key)?,
                        before,
                        after,
                    });
                }
                Entry::Occupied(mut known) => known.get_mut().goes_on(before, after),
            }
        }
        let is_change = |change: &RowChange| match (&change.before, &change.after) {
            (None, None) => false,
            (Some(before), Some(after)) => differing(before, after).next().is_some(),
            _ => true,
        };
        Ok(changes.into_values().filter(is_change).collect())
    }

    /// Puts everything back as it was before the changes, or nothing. Fails with `ChangedSince`
    /// when something of it is not any more as the changes left it.
    pub async fn take_back(&self, changes: &[RowChange]) -> Result<(), CoreError> {
        let library = self.library()?;
        let mut tx = library.store.begin().await?;
        // Rows come and go in any order until the end.
        sqlx::query("PRAGMA defer_foreign_keys = ON")
            .execute(&mut *tx)
            .await?;
        for name in TABLES {
            let table = Table::of(name, &mut tx).await?;
            for change in changes.iter().filter(|change| change.table == name) {
                restore(&table, change, &mut tx).await?;
            }
        }
        for name in TABLES.into_iter().rev() {
            let table = Table::of(name, &mut tx).await?;
            for change in changes.iter().filter(|change| change.table == name) {
                remove(&table, change, &mut tx).await?;
            }
        }
        // One tab of each project is the active one.
        sqlx::query(
            "UPDATE project_tabs SET is_active = 1 WHERE id IN (SELECT (SELECT t.id FROM project_tabs t \
             WHERE t.project_id = p.id ORDER BY t.tab_order LIMIT 1) FROM projects p WHERE NOT EXISTS \
             (SELECT 1 FROM project_tabs t WHERE t.project_id = p.id AND t.is_active = 1))",
        )
        .execute(&mut *tx)
        .await?;
        // What a row refers to may be gone by now.
        tx.commit().await.map_err(changed_since)?;
        Ok(())
    }
}

/// A rule of the tables that is broken now was kept when the row was there.
fn changed_since(error: sqlx::Error) -> CoreError {
    match error {
        sqlx::Error::Database(ref refusal) if refusal.kind() != sqlx::error::ErrorKind::Other => {
            CoreError::ChangedSince
        }
        // SQLite tells of a missing row that is referred to only at the end, without its kind.
        sqlx::Error::Database(ref refusal) if refusal.message().contains("FOREIGN KEY") => {
            CoreError::ChangedSince
        }
        other => other.into(),
    }
}

/// Brings a row back that is gone, or the columns that are different.
async fn restore(
    table: &Table,
    change: &RowChange,
    on: &mut SqliteConnection,
) -> Result<(), CoreError> {
    let Some(before) = &change.before else {
        return Ok(());
    };
    let key = serde_json::to_string(&change.key)?;
    let now = table.row(&key, on).await?;
    let Some(after) = &change.after else {
        if now.is_some() {
            return Err(CoreError::ChangedSince);
        }
        let mut row = before.clone();
        // Another tab has taken its place.
        if row.contains_key("is_active") {
            row.insert("is_active".to_owned(), 0.into());
        }
        let values = table.columns.iter();
        let values = values.map(|name| format!("json_extract(?1, '$.{name}')"));
        let query = format!(
            "INSERT INTO {} ({}) VALUES ({})",
            table.name,
            table.columns.join(", "),
            values.collect::<Vec<_>>().join(", ")
        );
        sqlx::query(AssertSqlSafe(query))
            .bind(serde_json::to_string(&row)?)
            .execute(on)
            .await
            .map_err(changed_since)?;
        return Ok(());
    };
    let now = now.ok_or(CoreError::ChangedSince)?;
    let changed: Vec<&String> = differing(before, after).collect();
    if changed
        .iter()
        .any(|name| now.get(*name) != after.get(*name))
    {
        return Err(CoreError::ChangedSince);
    }
    let set = changed
        .iter()
        .map(|name| format!("{name} = json_extract(?2, '$.{name}')"));
    let query = format!(
        "UPDATE {} SET {} WHERE {}",
        table.name,
        set.collect::<Vec<_>>().join(", "),
        table.is_key()
    );
    sqlx::query(AssertSqlSafe(query))
        .bind(&key)
        .bind(serde_json::to_string(before)?)
        .execute(on)
        .await
        .map_err(changed_since)?;
    Ok(())
}

/// Removes a row that is new.
async fn remove(
    table: &Table,
    change: &RowChange,
    on: &mut SqliteConnection,
) -> Result<(), CoreError> {
    let (None, Some(after)) = (&change.before, &change.after) else {
        return Ok(());
    };
    let key = serde_json::to_string(&change.key)?;
    // It may be gone already.
    let Some(now) = table.row(&key, on).await? else {
        return Ok(());
    };
    if differing(after, &now).next().is_some() {
        return Err(CoreError::ChangedSince);
    }
    // The user may have given a new tag to something else since.
    let is_unused = match table.name {
        "tags" => " AND NOT EXISTS (SELECT 1 FROM project_tags WHERE tag_id = tags.id)",
        _ => "",
    };
    let query = format!(
        "DELETE FROM {} WHERE {}{is_unused}",
        table.name,
        table.is_key()
    );
    sqlx::query(AssertSqlSafe(query))
        .bind(&key)
        .execute(on)
        .await
        .map_err(changed_since)?;
    Ok(())
}
