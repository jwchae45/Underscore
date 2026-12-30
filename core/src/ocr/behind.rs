//! Threads for the models that let everything else on the machine go first.

use ort::environment::ThreadManager;
use std::thread::JoinHandle;

/// One of the threads is that of the caller, which keeps its priority.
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
fn step_back() {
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
