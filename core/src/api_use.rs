//! What each API was asked for, as the services count it in their answers.

use crate::apis::{Apis, Task};
use crate::error::CoreError;
use crate::facade::Core;
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::AssertSqlSafe;
use std::sync::{Mutex, PoisonError};

/// `None` is what no answer told.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Spent {
    pub requests: i64,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    /// Of the text that was sent to a service that only translates.
    pub characters: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskUse {
    pub task: Task,
    /// Empty for a service that only translates.
    pub model: String,
    #[serde(flatten)]
    pub spent: Spent,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApiUse {
    /// By the clock of this computer.
    pub today: Spent,
    pub all: Spent,
    pub by_task: Vec<TaskUse>,
}

/// One request that was answered. It is counted when this is dropped, as far as the answer went,
/// since a translation can be given up in the middle.
pub(crate) struct Meter {
    core: Core,
    api: String,
    model: String,
    task: Task,
    spent: Mutex<Spent>,
}

impl Meter {
    pub fn begin(core: &Core, api: &str, model: &str, task: Task) -> Meter {
        Meter {
            core: core.clone(),
            api: api.to_owned(),
            model: model.to_owned(),
            task,
            spent: Mutex::new(Spent {
                requests: 1,
                ..Default::default()
            }),
        }
    }

    /// Takes the place of what was told before, as services tell the sum so far.
    pub fn tokens(&self, input: Option<i64>, output: Option<i64>) {
        let mut spent = self.spent.lock().unwrap_or_else(PoisonError::into_inner);
        spent.input_tokens = input.or(spent.input_tokens);
        spent.output_tokens = output.or(spent.output_tokens);
    }

    pub fn characters(&self, count: usize) {
        let mut spent = self.spent.lock().unwrap_or_else(PoisonError::into_inner);
        spent.characters = Some(count as i64);
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        let spent = self.spent.get_mut().unwrap_or_else(PoisonError::into_inner);
        let spent = std::mem::take(spent);
        let (api, model) = (
            std::mem::take(&mut self.api),
            std::mem::take(&mut self.model),
        );
        let (core, task) = (self.core.clone(), self.task);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            // A use that is not counted does not stop the work it was for.
            runtime.spawn(async move { core.apis().count(&api, &model, task, spent).await });
        }
    }
}

const SUMS: &str =
    "COALESCE(SUM(requests), 0), SUM(input_tokens), SUM(output_tokens), SUM(characters)";

type Sums = (i64, Option<i64>, Option<i64>, Option<i64>);

impl From<Sums> for Spent {
    fn from((requests, input_tokens, output_tokens, characters): Sums) -> Spent {
        Spent {
            requests,
            input_tokens,
            output_tokens,
            characters,
        }
    }
}

impl Apis<'_> {
    async fn count(
        &self,
        api: &str,
        model: &str,
        task: Task,
        spent: Spent,
    ) -> Result<(), CoreError> {
        // A sum with an unknown number in it would be unknown.
        sqlx::query(
            "INSERT INTO api_uses \
             (api, model, task, day, requests, input_tokens, output_tokens, characters) \
             VALUES (?, ?, ?, date('now', 'localtime'), ?, ?, ?, ?) \
             ON CONFLICT(api, model, task, day) DO UPDATE SET \
             requests = requests + excluded.requests, \
             input_tokens = COALESCE(input_tokens + excluded.input_tokens, input_tokens, excluded.input_tokens), \
             output_tokens = COALESCE(output_tokens + excluded.output_tokens, output_tokens, excluded.output_tokens), \
             characters = COALESCE(characters + excluded.characters, characters, excluded.characters)",
        )
        .bind(api)
        .bind(model)
        .bind(json!(task).as_str())
        .bind(spent.requests)
        .bind(spent.input_tokens)
        .bind(spent.output_tokens)
        .bind(spent.characters)
        .execute(self.core.library()?.store.pool())
        .await?;
        Ok(())
    }

    /// One that is added later can have the same id.
    pub(crate) async fn forget_usage(&self, id: &str) -> Result<(), CoreError> {
        sqlx::query("DELETE FROM api_uses WHERE api = ?")
            .bind(id)
            .execute(self.core.library()?.store.pool())
            .await?;
        Ok(())
    }

    /// What one of the user's APIs was asked for since it was added.
    pub async fn usage(&self, id: &str) -> Result<ApiUse, CoreError> {
        let library = self.core.library()?;
        let pool = library.store.pool();
        let sum = async |when: &str| {
            let sums = format!("SELECT {SUMS} FROM api_uses WHERE api = ?{when}");
            let sums = sqlx::query_as::<_, Sums>(AssertSqlSafe(sums)).bind(id);
            sums.fetch_one(pool).await.map(Spent::from)
        };
        let by_task = format!(
            "SELECT task, model, {SUMS} FROM api_uses WHERE api = ? \
             GROUP BY task, model ORDER BY MAX(day) DESC, task, model"
        );
        type Row = (String, String, i64, Option<i64>, Option<i64>, Option<i64>);
        let by_task: Vec<Row> = sqlx::query_as(AssertSqlSafe(by_task))
            .bind(id)
            .fetch_all(pool)
            .await?;
        let of_task = |(task, model, requests, input, output, characters): Row| {
            Ok(TaskUse {
                task: serde_json::from_value(Value::String(task))?,
                model,
                spent: (requests, input, output, characters).into(),
            })
        };
        Ok(ApiUse {
            today: sum(" AND day = date('now', 'localtime')").await?,
            all: sum("").await?,
            by_task: by_task
                .into_iter()
                .map(of_task)
                .collect::<Result<_, CoreError>>()?,
        })
    }
}
