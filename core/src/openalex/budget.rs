//! Requests are metered by endpoint class into a daily ledger; a 429 closes a gate until the
//! reported reset.

use crate::error::CoreError;
use crate::util::now;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostClass {
    Singleton,
    List,
    Search,
}

impl CostClass {
    pub fn credits(self) -> i64 {
        match self {
            CostClass::Singleton => 0,
            CostClass::List => 1,
            CostClass::Search => 10,
        }
    }

    pub fn usd(self) -> f64 {
        match self {
            CostClass::Singleton => 0.0,
            CostClass::List => 0.0001,
            CostClass::Search => 0.001,
        }
    }
}

pub fn today_utc() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = seconds / 86_400;
    // Civil date from days since the epoch (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LedgerDay {
    pub day: String,
    pub credits_spent: i64,
    pub usd_spent: f64,
    pub requests: i64,
}

pub(crate) async fn record(pool: &sqlx::SqlitePool, class: CostClass) -> Result<(), CoreError> {
    sqlx::query(
        "INSERT INTO openalex_ledger (day, credits_spent, usd_spent, requests, updated_at) VALUES (?, ?, ?, 1, ?) \
         ON CONFLICT(day) DO UPDATE SET credits_spent = credits_spent + excluded.credits_spent, \
         usd_spent = usd_spent + excluded.usd_spent, requests = requests + 1, updated_at = excluded.updated_at",
    )
    .bind(today_utc())
    .bind(class.credits())
    .bind(class.usd())
    .bind(now())
    .execute(pool)
    .await?;
    Ok(())
}

pub(crate) async fn today(pool: &sqlx::SqlitePool) -> Result<LedgerDay, CoreError> {
    let day = today_utc();
    let row =
        sqlx::query("SELECT credits_spent, usd_spent, requests FROM openalex_ledger WHERE day = ?")
            .bind(&day)
            .fetch_optional(pool)
            .await?;
    Ok(match row {
        Some(row) => LedgerDay {
            day,
            credits_spent: row.try_get("credits_spent")?,
            usd_spent: row.try_get("usd_spent")?,
            requests: row.try_get("requests")?,
        },
        None => LedgerDay {
            day,
            credits_spent: 0,
            usd_spent: 0.0,
            requests: 0,
        },
    })
}

const MAX_BUDGET_PAUSE: Duration = Duration::from_secs(24 * 60 * 60);
const UNEXPLAINED_PAUSE_BASE: Duration = Duration::from_secs(5);
const MAX_UNEXPLAINED_PAUSE: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Default)]
struct GateState {
    open_at: Option<Instant>,
    unexplained: u32,
    reported_reset_seconds: Option<u64>,
}

/// Closed after a 429 until the budget's reported reset; a 429 the rate-limit endpoint
/// cannot explain closes it for a short, doubling pause instead.
#[derive(Debug, Default)]
pub struct BudgetGate {
    state: Mutex<GateState>,
}

impl BudgetGate {
    pub fn is_closed(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.open_at.is_some_and(|at| at > Instant::now())
    }

    pub fn closed_for(&self) -> Option<Duration> {
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state
            .open_at
            .and_then(|at| at.checked_duration_since(Instant::now()))
    }

    pub fn reported_reset_seconds(&self) -> Option<u64> {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .reported_reset_seconds
    }

    /// Records what the rate-limit endpoint said after a 429: `Some(exhausted, resets_in)`
    /// when it answered, `None` when it did not.
    pub fn record_rate_limited(&self, answer: Option<(bool, u64)>) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        match answer {
            Some((true, resets_in)) => {
                state.unexplained = 0;
                state.reported_reset_seconds = Some(resets_in);
                state.open_at =
                    Some(Instant::now() + Duration::from_secs(resets_in).min(MAX_BUDGET_PAUSE));
            }
            Some((false, resets_in)) => {
                state.unexplained = 0;
                state.reported_reset_seconds = Some(resets_in);
                state.open_at = None;
            }
            None => {
                state.unexplained = state.unexplained.saturating_add(1);
                let doublings = state.unexplained.saturating_sub(1).min(u32::BITS - 1);
                let pause = UNEXPLAINED_PAUSE_BASE
                    .saturating_mul(1u32 << doublings)
                    .min(MAX_UNEXPLAINED_PAUSE);
                state.open_at = Some(Instant::now() + pause);
            }
        }
    }

    pub fn reopen(&self) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.open_at = None;
        state.unexplained = 0;
    }
}
