//! Threads for the models that let everything else on the machine go first.

use super::engine::failed;
use super::resources::is_in_background;
use crate::error::CoreError;
use ort::environment::ThreadManager;
use std::thread::JoinHandle;
use tokio::sync::oneshot;

/// Runs `work` on a thread of its own, behind everything else when nobody waits for it.
pub(super) async fn run<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, CoreError> {
    if !is_in_background() {
        return tokio::task::spawn_blocking(work).await.map_err(failed);
    }
    let (tell, told) = oneshot::channel();
    // Not one that tokio uses again: Linux lets no thread take its priority back.
    let thread = std::thread::Builder::new().spawn(move || {
        step_back();
        let _ = tell.send(work());
    });
    thread.map_err(failed)?;
    told.await.map_err(failed)
}

/// Makes the threads that a model has beside that of its caller.
pub(super) struct Behind;

impl ThreadManager for Behind {
    type Thread = JoinHandle<()>;

    fn create(&self, work: impl FnOnce() + Send + 'static) -> ort::Result<JoinHandle<()>> {
        let behind = move || {
            step_back();
            work();
        };
        std::thread::Builder::new()
            .spawn(behind)
            .map_err(|e| ort::Error::new(e.to_string()))
    }

    fn join(thread: JoinHandle<()>) -> ort::Result<()> {
        thread
            .join()
            .map_err(|_| ort::Error::new("a thread of the model failed"))
    }
}

/// Where it is refused the thread works on as any other.
pub(super) fn step_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: it takes no pointer. On Linux it changes the thread that calls it, not the process.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 19);
    }
    #[cfg(target_os = "macos")]
    // SAFETY: it takes no pointer and changes the thread that calls it. The class below this one
    // stays on the slow cores.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
    #[cfg(windows)]
    // SAFETY: the handle stands for the thread that calls it and need not be closed.
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
    }
}
