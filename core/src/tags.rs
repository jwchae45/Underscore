//! Tags of projects. A project has any number of them.

use crate::error::CoreError;
use crate::facade::Core;
use crate::util::{new_id, now};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
}

pub struct Tags<'a> {
    core: &'a Core,
}

impl Core {
    pub fn tags(&self) -> Tags<'_> {
        Tags { core: self }
    }
}

fn required(name: &str) -> Result<&str, CoreError> {
    let name = name.trim();
    match name.is_empty() {
        true => Err(CoreError::InvalidInput(
            "A tag name cannot be blank.".to_owned(),
        )),
        false => Ok(name),
    }
}

fn unless_taken(error: sqlx::Error) -> CoreError {
    match error.as_database_error() {
        Some(e) if e.is_unique_violation() => CoreError::DuplicateTag,
        _ => error.into(),
    }
}

impl Tags<'_> {
    /// Every tag, the oldest first.
    pub async fn list(&self) -> Result<Vec<Tag>, CoreError> {
        let library = self.core.library()?;
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT id, name FROM tags ORDER BY created_at, rowid")
                .fetch_all(library.store.pool())
                .await?;
        let tags = rows.into_iter().map(|(id, name)| Tag { id, name });
        Ok(tags.collect())
    }

    /// Fails with `InvalidInput` when the name is blank and with `DuplicateTag` when
    /// another tag has it.
    pub async fn create(&self, name: &str) -> Result<Tag, CoreError> {
        let library = self.core.library()?;
        let tag = Tag {
            id: new_id(),
            name: required(name)?.to_owned(),
        };
        sqlx::query("INSERT INTO tags (id, name, created_at) VALUES (?, ?, ?)")
            .bind(&tag.id)
            .bind(&tag.name)
            .bind(now())
            .execute(library.store.pool())
            .await
            .map_err(unless_taken)?;
        Ok(tag)
    }

    /// Fails with `InvalidInput` when the name is blank and with `DuplicateTag` when
    /// another tag has it.
    pub async fn rename(&self, id: &str, name: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE tags SET name = ? WHERE id = ?")
            .bind(required(name)?)
            .bind(id)
            .execute(library.store.pool())
            .await
            .map_err(unless_taken)?;
        Ok(())
    }

    /// Removes a tag. Its projects stay, without it.
    pub async fn delete(&self, id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("DELETE FROM tags WHERE id = ?")
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }
}
