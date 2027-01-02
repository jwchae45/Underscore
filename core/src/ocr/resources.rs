//! Which models are in memory, and how much of it the app may take.

use super::model::Fetchable;
use super::{return_freed_memory, Machine};
use crate::error::CoreError;
use crate::facade::Core;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Mutex, Notify, OwnedMutexGuard};

const LIMIT_FILE: &str = "memory-limit.json";
/// The models that the app comes with fit in it together.
const ENOUGH: u64 = 3 << 30;

tokio::task_local! {
    static IN_BACKGROUND: ();
}

/// Runs what nobody waits for. It lets the user go first, and waits when there is only room in the
/// place of a model that the user works with.
pub(crate) async fn in_background<F: Future>(work: F) -> F::Output {
    IN_BACKGROUND.scope((), work).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    Scans,
    Meanings,
    Formulas,
    Translation,
}

impl ModelKind {
    const ALL: [ModelKind; 4] = [
        ModelKind::Scans,
        ModelKind::Meanings,
        ModelKind::Formulas,
        ModelKind::Translation,
    ];

    pub(super) fn of(model: Fetchable) -> ModelKind {
        match model {
            Fetchable::Print(_) => ModelKind::Scans,
            Fetchable::Meanings => ModelKind::Meanings,
            Fetchable::Formulas | Fetchable::Places => ModelKind::Formulas,
            Fetchable::Translation => ModelKind::Translation,
        }
    }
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
    /// The size of its files, also when it comes with the app.
    pub bytes: u64,
}

/// In bytes, as the operating system counts it for this program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MemoryUse {
    pub now: u64,
    /// The most since the program was started. The most of each of its two processes, which need not
    /// have been at the same time.
    pub peak: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResourceState {
    /// How many bytes the models may fill together. One alone may need more.
    pub limit: u64,
    pub default_limit: u64,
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
        let formulas = match machine.folders.has(Fetchable::Formulas) {
            true => Fetchable::Formulas,
            false => Fetchable::Places,
        };
        let models = [
            (ModelKind::Scans, print, machine.state(ModelKind::Scans)),
            (
                ModelKind::Meanings,
                Fetchable::Meanings,
                machine.state(ModelKind::Meanings),
            ),
            (
                ModelKind::Formulas,
                formulas,
                machine.state(ModelKind::Formulas),
            ),
            (
                ModelKind::Translation,
                Fetchable::Translation,
                machine.state(ModelKind::Translation),
            ),
        ];
        let models = models
            .into_iter()
            .filter(|(_, model, _)| machine.folders.has(*model));
        Ok(ResourceState {
            limit: machine.memory.limit(),
            default_limit: default_limit(),
            memory: memory_use(),
            models: models
                .map(|(kind, model, state)| ModelInMemory {
                    kind,
                    state,
                    bytes: machine.folders.size(model),
                })
                .collect(),
        })
    }

    /// `None` is the default of this machine.
    pub fn limit(&self, limit: Option<u64>) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        let memory = &machine.memory;
        crate::papers::fs::atomic_write(&memory.limit_file, &serde_json::to_vec(&limit)?)?;
        let limit = limit.unwrap_or_else(default_limit);
        memory.limit.store(limit, Ordering::SeqCst);
        // What waits for room may fit now.
        memory.given_back.notify_one();
        let machine = machine.clone();
        tokio::spawn(async move { machine.keep_to_limit(false).await });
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

    /// The user has turned to something else, so that the background may take the room of the models
    /// they worked with. The translation stays until it is ended.
    pub(crate) fn turned_away(&self) {
        let memory = &self.core.ocr_machine().memory;
        for (kind, one) in memory.uses().iter_mut() {
            one.is_of_user &= *kind == ModelKind::Translation;
        }
        memory.given_back.notify_one();
    }

    /// The background waits for the room of a model that the user works with.
    pub(crate) fn is_background_waiting(&self) -> bool {
        let memory = &self.core.ocr_machine().memory;
        memory.is_waiting.load(Ordering::SeqCst)
    }
}

fn state_of<T>(model: &Mutex<Option<T>>) -> InMemory {
    match model.try_lock() {
        Ok(model) if model.is_some() => InMemory::Yes,
        Ok(_) => InMemory::No,
        Err(_) => InMemory::Working,
    }
}

/// The memory that the models share.
pub(super) struct Memory {
    limit_file: PathBuf,
    limit: AtomicU64,
    /// Held while a model comes into memory, so that no two of them count on the same room.
    alone: Arc<Mutex<()>>,
    /// How many times the user waits for a model right now.
    users: watch::Sender<usize>,
    /// There may be room for the background again.
    given_back: Notify,
    /// Work in the background waits for that.
    is_waiting: AtomicBool,
    uses: std::sync::Mutex<HashMap<ModelKind, Use>>,
    /// How long a model stays that is not used. `None` when only the limit takes it away.
    stays: Option<Duration>,
}

#[derive(Clone, Copy)]
struct Use {
    last: Instant,
    /// The size of the files it was loaded from.
    files: u64,
    /// By how much the memory of the program grew with it, 0 before that is known.
    grown: u64,
    /// The user has worked with it since another paper came into view.
    is_of_user: bool,
}

impl Memory {
    pub(super) fn new(app_config_dir: &std::path::Path, stays: Option<Duration>) -> Memory {
        let limit_file = app_config_dir.join(LIMIT_FILE);
        // One that cannot be read is chosen again in the settings.
        let chosen = std::fs::read(&limit_file).ok();
        let chosen = chosen.and_then(|bytes| serde_json::from_slice::<Option<u64>>(&bytes).ok());
        let limit = chosen.flatten().unwrap_or_else(default_limit);
        Memory {
            limit_file,
            limit: limit.into(),
            alone: Default::default(),
            users: watch::Sender::new(0),
            given_back: Notify::new(),
            is_waiting: Default::default(),
            uses: Default::default(),
            stays,
        }
    }

    fn limit(&self) -> u64 {
        self.limit.load(Ordering::SeqCst)
    }

    fn uses(&self) -> MutexGuard<'_, HashMap<ModelKind, Use>> {
        self.uses.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn last_use(&self, kind: ModelKind) -> Option<Instant> {
        self.uses().get(&kind).map(|one| one.last)
    }

    fn is_of_user(&self, kind: ModelKind) -> bool {
        self.uses().get(&kind).is_some_and(|one| one.is_of_user)
    }

    fn is_user_waiting(&self) -> bool {
        *self.users.borrow() > 0
    }
}

/// The user waits for a model for as long as this is there.
pub(super) struct Waiting<'a>(&'a watch::Sender<usize>);

impl Waiting<'_> {
    fn new(users: &watch::Sender<usize>) -> Waiting<'_> {
        users.send_modify(|count| *count += 1);
        Waiting(users)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

/// Room in memory for a model that is not there yet. No other one is loaded while this is held.
pub(super) struct Room {
    _alone: OwnedMutexGuard<()>,
    before: u64,
}

impl Machine {
    /// Keeps the background from the models for as long as it is held. The other side tells of
    /// everybody else who comes for one.
    pub(super) fn hold_background(&self) -> (Waiting<'_>, watch::Receiver<usize>) {
        let waiting = Waiting::new(&self.memory.users);
        (waiting, self.memory.users.subscribe())
    }

    /// Returns when no model is at work.
    pub(super) async fn quiet(&self) {
        self.stop_formulas_in_background();
        drop(self.loaded.lock().await);
        drop(self.meanings.lock().await);
        drop(self.formulas.lock().await);
        drop(self.translation.model.lock().await);
    }

    fn state(&self, kind: ModelKind) -> InMemory {
        match kind {
            ModelKind::Scans => state_of(&self.loaded),
            ModelKind::Meanings => state_of(&self.meanings),
            ModelKind::Formulas => state_of(&self.formulas),
            ModelKind::Translation => state_of(&self.translation.model),
        }
    }

    pub(super) async fn free(&self, kind: ModelKind) {
        match kind {
            ModelKind::Scans => *self.loaded.lock().await = None,
            ModelKind::Meanings => *self.meanings.lock().await = None,
            ModelKind::Formulas => *self.formulas.lock().await = None,
            ModelKind::Translation => *self.translation.model.lock().await = None,
        }
        self.memory.given_back.notify_one();
    }

    /// Those in memory, the one that was used the longest ago first.
    fn in_memory(&self) -> Vec<ModelKind> {
        let mut kinds = ModelKind::ALL.to_vec();
        kinds.retain(|kind| self.state(*kind) != InMemory::No);
        kinds.sort_by_key(|kind| self.memory.last_use(*kind));
        kinds
    }

    /// What the program takes, or the files of the models where the operating system is not asked.
    fn taken(&self) -> u64 {
        memory_use().map_or_else(
            || {
                let uses = self.memory.uses();
                let files = |kind| uses.get(&kind).map_or(0, |one| one.files);
                let kinds = ModelKind::ALL.into_iter();
                kinds
                    .filter(|kind| self.state(*kind) != InMemory::No)
                    .map(files)
                    .sum()
            },
            |memory| memory.now,
        )
    }

    /// A model to work with. It comes with room when it is not in memory yet, which has to be held
    /// until [`Self::after_use`].
    pub(super) async fn take<T>(
        &self,
        model: Fetchable,
        kept: &Arc<Mutex<Option<T>>>,
    ) -> (OwnedMutexGuard<Option<T>>, Option<Room>) {
        let gives_way = is_in_background();
        let _waiting = (!gives_way).then(|| Waiting::new(&self.memory.users));
        loop {
            if gives_way {
                let mut users = self.memory.users.subscribe();
                // It fails only when the sender is gone, which `self` holds.
                let _ = users.wait_for(|count| *count == 0).await;
            }
            let mut loaded = kept.clone().lock_owned().await;
            if gives_way && self.memory.is_user_waiting() {
                continue;
            }
            let mut room = None;
            if loaded.is_none() {
                drop(loaded);
                room = self.room_for(model, self.folders.bytes(model), kept).await;
                if room.is_none() {
                    continue;
                }
                loaded = kept.clone().lock_owned().await;
            }
            if let Some(one) = self.memory.uses().get_mut(&ModelKind::of(model)) {
                one.is_of_user |= !gives_way;
            }
            return (loaded, room);
        }
    }

    /// Has to be asked for before the lock of the model. Takes other models out of memory until
    /// there is enough, first the one that was used the longest ago. `None` when the model has come
    /// into memory in the meantime, or the user has come before the background.
    pub(super) async fn room_for<T>(
        &self,
        model: Fetchable,
        files: u64,
        kept: &Mutex<Option<T>>,
    ) -> Option<Room> {
        let kind = ModelKind::of(model);
        let gives_way = is_in_background();
        'waiting: loop {
            let alone = match self.memory.alone.clone().try_lock_owned() {
                Ok(alone) => alone,
                Err(_) => {
                    // The background may hold it for a whole page.
                    if !gives_way && kind != ModelKind::Formulas {
                        self.stop_formulas_in_background();
                    }
                    self.memory.alone.clone().lock_owned().await
                }
            };
            // Its state would also be `Working` while another one only looks for it.
            if kept.lock().await.is_some() {
                return None;
            }
            let known = self.memory.uses().get(&kind).copied();
            let grown = known
                .filter(|one| one.files == files)
                .map_or(0, |one| one.grown);
            // Held until there is enough, or the background would load again what is taken away.
            loop {
                if gives_way && self.memory.is_user_waiting() {
                    return None;
                }
                let before = self.taken();
                let mut others = self.in_memory();
                others.retain(|other| *other != kind);
                if gives_way {
                    others.sort_by_key(|other| self.memory.is_of_user(*other));
                }
                let is_enough = before + files.max(grown) <= self.memory.limit();
                let Some(other) = others.first().copied().filter(|_| !is_enough) else {
                    let last = Instant::now();
                    let is_of_user = false;
                    let new = Use {
                        last,
                        files,
                        grown,
                        is_of_user,
                    };
                    self.memory.uses().insert(kind, new);
                    return Some(Room {
                        _alone: alone,
                        before,
                    });
                };
                if gives_way && self.memory.is_of_user(other) {
                    drop(alone);
                    self.memory.is_waiting.store(true, Ordering::SeqCst);
                    self.memory.given_back.notified().await;
                    self.memory.is_waiting.store(false, Ordering::SeqCst);
                    continue 'waiting;
                }
                if !gives_way && other == ModelKind::Formulas {
                    self.stop_formulas_in_background();
                }
                self.free(other).await;
                return_freed_memory();
            }
        }
    }

    /// Has to follow every use of a model, with the room it was given and after its lock.
    pub(super) fn after_use(self: &Arc<Self>, kind: ModelKind, room: Option<Room>) {
        let grown = room
            .as_ref()
            .map(|room| self.taken().saturating_sub(room.before));
        if let Some(one) = self.memory.uses().get_mut(&kind) {
            one.last = Instant::now();
            one.grown = grown.unwrap_or(one.grown);
        }
        drop(room);
        let machine = self.clone();
        let is_in_background = is_in_background();
        tokio::spawn(async move {
            machine.keep_to_limit(is_in_background).await;
            let Some(stays) = machine.memory.stays else {
                return;
            };
            tokio::time::sleep(stays).await;
            let last = machine.memory.last_use(kind);
            if last.is_some_and(|last| last.elapsed() >= stays) {
                machine.free(kind).await;
                return_freed_memory();
            }
        });
    }

    /// A model takes more while it is used than its files tell.
    async fn keep_to_limit(&self, gives_way: bool) {
        let _alone = self.memory.alone.lock().await;
        while self.taken() > self.memory.limit() {
            let all = self.in_memory();
            let may_go = |kind: &ModelKind| {
                self.state(*kind) == InMemory::Yes && !(gives_way && self.memory.is_of_user(*kind))
            };
            // The last one stays, however large it is.
            let oldest = all.iter().copied().find(may_go);
            let Some(oldest) = oldest.filter(|_| all.len() > 1) else {
                return;
            };
            self.free(oldest).await;
            return_freed_memory();
        }
    }
}

pub(super) fn is_in_background() -> bool {
    IN_BACKGROUND.try_with(|_| ()).is_ok()
}

fn default_limit() -> u64 {
    machine_memory().map_or(ENOUGH, |all| ENOUGH.min(all / 4))
}

/// All the memory of this machine, `None` where the operating system is not asked.
#[cfg(target_os = "linux")]
pub(crate) fn machine_memory() -> Option<u64> {
    let about = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = about
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?;
    let kilobytes: u64 = line.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

#[cfg(windows)]
pub(crate) fn machine_memory() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the pointer is to a value that says its own size.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.ullTotalPhys)
}

#[cfg(target_os = "macos")]
pub(crate) fn machine_memory() -> Option<u64> {
    let mut all = 0_u64;
    let mut size = std::mem::size_of::<u64>();
    // SAFETY: the name ends with a zero, and the pointer is to a value of the size that is given.
    let error = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            std::ptr::from_mut(&mut all).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (error == 0).then_some(all)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(crate) fn machine_memory() -> Option<u64> {
    None
}

/// With the program that reads the PDFs.
fn memory_use() -> Option<MemoryUse> {
    let own = memory_of(std::process::id())?;
    let reader = crate::pdf::apart::process().and_then(memory_of);
    Some(reader.map_or(own, |reader| MemoryUse {
        now: own.now + reader.now,
        peak: own.peak + reader.peak,
    }))
}

#[cfg(target_os = "linux")]
fn memory_of(process: u32) -> Option<MemoryUse> {
    let status = std::fs::read_to_string(format!("/proc/{process}/status")).ok()?;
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
fn memory_of(process: u32) -> Option<MemoryUse> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: no pointer is given.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.ok()?;
    // SAFETY: nothing else has the handle.
    let handle = unsafe { windows::core::Owned::new(handle) };
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: the pointer is to a value of the size that is given, and the handle is open.
    let is_read = unsafe { K32GetProcessMemoryInfo(*handle, &mut counters, size) };
    is_read.as_bool().then_some(MemoryUse {
        now: counters.WorkingSetSize as u64,
        peak: counters.PeakWorkingSetSize as u64,
    })
}

#[cfg(target_os = "macos")]
fn memory_of(process: u32) -> Option<MemoryUse> {
    let pid = process.try_into().ok()?;
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::uninit();
    // SAFETY: the pointer is to a value of the version that is asked for, which is filled when there
    // is no error.
    let usage = unsafe {
        let error = libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast());
        (error == 0).then(|| usage.assume_init())
    }?;
    // The size that the Activity Monitor shows.
    Some(MemoryUse {
        now: usage.ri_phys_footprint,
        peak: usage.ri_lifetime_max_phys_footprint,
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn memory_of(process: u32) -> Option<MemoryUse> {
    None
}
