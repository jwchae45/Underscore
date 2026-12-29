//! Which models are in memory, and how much of it the app may take.

use super::model::Fetchable;
use super::{return_freed_memory, Machine};
use crate::error::{io_at, CoreError};
use crate::facade::Core;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::sync::atomic::Ordering;
use tokio::sync::{Mutex, OwnedMutexGuard};

pub(super) const PERFORMANCE_FILE: &str = "performance.json";

tokio::task_local! {
    static IN_BACKGROUND: ();
}

/// Runs what nobody waits for. In [`Performance::SavingMemory`] it does not take the memory of the
/// translation model, and waits until that is let go.
pub(crate) async fn in_background<F: Future>(work: F) -> F::Output {
    IN_BACKGROUND.scope((), work).await
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Performance {
    /// One model is in memory at a time, and only for as long as it is used.
    #[default]
    SavingMemory,
    /// A model that was used once stays in memory.
    Fast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Scans,
    Meanings,
    Formulas,
    Translation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InMemory {
    No,
    Yes,
    /// It is used right now, or on its way into memory.
    Working,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelInMemory {
    pub kind: ModelKind,
    pub state: InMemory,
    /// The size of its files, 0 for the one that comes with the app.
    pub bytes: u64,
}

/// In bytes, as the operating system counts it for this program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MemoryUse {
    pub now: u64,
    /// The most since the program was started.
    pub peak: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResourceState {
    pub performance: Performance,
    /// `None` where the operating system is not asked.
    pub memory: Option<MemoryUse>,
    /// Those that are on this machine.
    pub models: Vec<ModelInMemory>,
}

pub struct Resources<'a> {
    core: &'a Core,
}

impl Core {
    pub fn resources(&self) -> Resources<'_> {
        Resources { core: self }
    }
}

impl Resources<'_> {
    pub fn state(&self) -> Result<ResourceState, CoreError> {
        let machine = self.core.ocr_machine();
        let print = Fetchable::Print(self.core.ocr().choice()?.model);
        let models = [
            (ModelKind::Scans, print, state_of(&machine.loaded)),
            (
                ModelKind::Meanings,
                Fetchable::Meanings,
                state_of(&machine.meanings),
            ),
            (
                ModelKind::Formulas,
                Fetchable::Formulas,
                state_of(&machine.formulas),
            ),
            (
                ModelKind::Translation,
                Fetchable::Translation,
                state_of(&machine.translation.model),
            ),
        ];
        let models = models
            .into_iter()
            .filter(|(_, model, _)| machine.folders.has(*model));
        Ok(ResourceState {
            performance: machine.performance(),
            memory: memory_use(),
            models: models
                .map(|(kind, model, state)| ModelInMemory {
                    kind,
                    state,
                    bytes: machine.presence(model).bytes,
                })
                .collect(),
        })
    }

    pub async fn choose(&self, performance: Performance) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        let bytes = serde_json::to_vec_pretty(&performance)?;
        let path = &machine.performance_file;
        crate::papers::fs::atomic_write(path, &bytes)?;
        let is_fast = performance == Performance::Fast;
        machine.is_fast.store(is_fast, Ordering::SeqCst);
        // What waits for the translation model may go on now.
        machine.translation_ended.notify_one();
        if !is_fast {
            let _alone = machine.alone.lock().await;
            machine.free_all_but(ModelKind::Translation).await;
        }
        Ok(())
    }

    /// Takes a model out of memory as soon as it is not used.
    pub async fn free(&self, kind: ModelKind) {
        if kind == ModelKind::Translation {
            return self.core.translations().end().await;
        }
        self.core.ocr_machine().free(kind).await;
        return_freed_memory();
    }

    /// The background waits for the translation model to be let go.
    pub(crate) fn is_background_waiting(&self) -> bool {
        let machine = self.core.ocr_machine();
        machine.performance() == Performance::SavingMemory && machine.has_translation()
    }
}

fn state_of<T>(model: &Mutex<Option<T>>) -> InMemory {
    match model.try_lock() {
        Ok(model) if model.is_some() => InMemory::Yes,
        Ok(_) => InMemory::No,
        Err(_) => InMemory::Working,
    }
}

impl Machine {
    pub(super) fn performance(&self) -> Performance {
        match self.is_fast.load(Ordering::SeqCst) {
            true => Performance::Fast,
            false => Performance::SavingMemory,
        }
    }

    fn has_translation(&self) -> bool {
        state_of(&self.translation.model) != InMemory::No
    }

    pub(super) async fn free(&self, kind: ModelKind) {
        match kind {
            ModelKind::Scans => *self.loaded.lock().await = None,
            ModelKind::Meanings => *self.meanings.lock().await = None,
            ModelKind::Formulas => *self.formulas.lock().await = None,
            ModelKind::Translation => {
                *self.translation.model.lock().await = None;
                self.translation_ended.notify_one();
            }
        }
    }

    async fn free_all_but(&self, kept: ModelKind) {
        for kind in [
            ModelKind::Scans,
            ModelKind::Meanings,
            ModelKind::Formulas,
            ModelKind::Translation,
        ] {
            if kind != kept {
                self.free(kind).await;
            }
        }
        return_freed_memory();
    }

    /// Has to be held for as long as the model is used, and asked for before the lock of the model.
    /// The other models are out of memory then, and stay out. `None` when all may be there.
    pub(super) async fn room_for(&self, kind: ModelKind) -> Option<OwnedMutexGuard<()>> {
        let gives_way = kind != ModelKind::Translation && IN_BACKGROUND.try_with(|_| ()).is_ok();
        loop {
            if self.performance() == Performance::Fast {
                return None;
            }
            if gives_way && self.has_translation() {
                self.translation_ended.notified().await;
                continue;
            }
            if !gives_way && kind != ModelKind::Formulas {
                self.stop_formulas_in_background();
            }
            let room = self.alone.clone().lock_owned().await;
            // It may have been loaded in the meantime.
            if gives_way && self.has_translation() {
                continue;
            }
            self.free_all_but(kind).await;
            return Some(room);
        }
    }
}

pub(super) fn stored_performance(path: &std::path::Path) -> Result<Performance, CoreError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Performance::default()),
        Err(e) => Err(io_at(path, e)),
    }
}

#[cfg(target_os = "linux")]
fn memory_use() -> Option<MemoryUse> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let bytes = |name: &str| {
        let line = status.lines().find_map(|line| line.strip_prefix(name))?;
        let kilobytes: u64 = line.split_whitespace().next()?.parse().ok()?;
        Some(kilobytes * 1024)
    };
    Some(MemoryUse {
        now: bytes("VmRSS:")?,
        peak: bytes("VmHWM:")?,
    })
}

#[cfg(windows)]
fn memory_use() -> Option<MemoryUse> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: the pointer is to a value of the size that is given, and the handle of the own process
    // is always valid.
    let is_read = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    is_read.as_bool().then_some(MemoryUse {
        now: counters.WorkingSetSize as u64,
        peak: counters.PeakWorkingSetSize as u64,
    })
}

#[cfg(not(any(target_os = "linux", windows)))]
fn memory_use() -> Option<MemoryUse> {
    None
}
