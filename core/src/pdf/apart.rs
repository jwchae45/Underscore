//! Reads PDFs in a program of its own, which a broken one may end.
//!
//! A message has its length as a little-endian u32 and that many bytes of CBOR, which say what raw
//! bytes come with it.

use super::engine;
use super::shared::Shared;
use super::tasks::{do_any, Any};
use super::unfinished;
use crate::error::CoreError;
use crate::ocr::resources::machine_memory;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Mutex};

/// The argument that makes a program of ours the reader.
const ARGUMENT: &str = "read-pdfs";

static CAN_START: AtomicBool = AtomicBool::new(false);
static SERVES: AtomicBool = AtomicBool::new(false);
/// In the reader, the last picture.
static PICTURE: Mutex<Option<Shared>> = Mutex::new(None);
static READER: Mutex<Option<Reader>> = Mutex::new(None);
/// The process id of [`READER`], 0 for none.
static ID: AtomicU32 = AtomicU32::new(0);
/// Two at once could hand the pipes of one to the other on macOS, which would then stay open.
static STARTING: Mutex<()> = Mutex::new(());

/// Something to read from a PDF.
pub(crate) trait Task: Into<Any> + Send + 'static {
    type Answer: Answer;

    fn run(self) -> Result<Self::Answer, CoreError>;

    /// The paper that is left alone from then on when it ends the reader.
    fn paper(&self) -> Option<&Path> {
        None
    }
}

pub(crate) trait Answer: Serialize + DeserializeOwned + Send + 'static {
    /// How many bytes of it [`fill_shared`] has put into shared memory, instead of `raw`.
    fn shared(&self) -> Option<usize> {
        None
    }

    /// What is sent as it is. The field has to be skipped by serde.
    fn raw(&mut self) -> Option<&mut Vec<u8>> {
        None
    }
}

/// Where the raw bytes of an answer are.
#[derive(Serialize, Deserialize)]
enum Raw {
    /// After the message, as many.
    Follows(u64),
    /// At the start of shared memory of that name and size.
    Shared {
        name: String,
        size: usize,
        length: usize,
    },
}

/// The errors that reading a PDF can end with.
#[derive(Serialize, Deserialize)]
pub(crate) enum Failure {
    InvalidInput(String),
    Io(String),
    Pdf(String),
    UnreadablePdf(String),
    LockedPdf(String),
    ExportDestinationIsSource(String),
    UnsupportedPage {
        page: i32,
        reason: String,
    },
    MissingLetter {
        note: String,
        letter: char,
        font: String,
    },
}

impl From<CoreError> for Failure {
    fn from(error: CoreError) -> Failure {
        match error {
            CoreError::InvalidInput(said) => Failure::InvalidInput(said),
            CoreError::Io(said) => Failure::Io(said),
            CoreError::UnreadablePdf(path) => Failure::UnreadablePdf(path),
            CoreError::LockedPdf(path) => Failure::LockedPdf(path),
            CoreError::ExportDestinationIsSource(said) => Failure::ExportDestinationIsSource(said),
            CoreError::UnsupportedPage { page, reason } => {
                Failure::UnsupportedPage { page, reason }
            }
            CoreError::MissingLetter { note, letter, font } => {
                Failure::MissingLetter { note, letter, font }
            }
            other => Failure::Pdf(other.to_string()),
        }
    }
}

impl From<Failure> for CoreError {
    fn from(failure: Failure) -> CoreError {
        match failure {
            Failure::InvalidInput(said) => CoreError::InvalidInput(said),
            Failure::Io(said) => CoreError::Io(said),
            Failure::Pdf(said) => CoreError::Pdf(said),
            Failure::UnreadablePdf(path) => CoreError::UnreadablePdf(path),
            Failure::LockedPdf(path) => CoreError::LockedPdf(path),
            Failure::ExportDestinationIsSource(said) => CoreError::ExportDestinationIsSource(said),
            Failure::UnsupportedPage { page, reason } => {
                CoreError::UnsupportedPage { page, reason }
            }
            Failure::MissingLetter { note, letter, font } => {
                CoreError::MissingLetter { note, letter, font }
            }
        }
    }
}

fn send(to: &mut impl Write, message: &impl Serialize, raw: &[u8]) -> io::Result<()> {
    let mut bytes = vec![0; 4];
    ciborium::into_writer(message, &mut bytes).map_err(io::Error::other)?;
    let length = u32::try_from(bytes.len() - 4).map_err(io::Error::other)?;
    bytes[..4].copy_from_slice(&length.to_le_bytes());
    to.write_all(&bytes)?;
    to.write_all(raw)?;
    to.flush()
}

fn receive<T: DeserializeOwned>(from: &mut impl Read) -> io::Result<T> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let bytes = read_all(from, u32::from_le_bytes(length).into())?;
    ciborium::from_reader(bytes.as_slice()).map_err(io::Error::other)
}

fn read_all(from: &mut impl Read, length: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match from.take(length).read_to_end(&mut bytes)? as u64 == length {
        true => Ok(bytes),
        false => Err(io::ErrorKind::UnexpectedEof.into()),
    }
}

/// To be called first of all by a program that reads papers. Does not return when it was started to
/// read PDFs for another one. Without it a program reads them itself.
pub fn begin() {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().is_some_and(|first| first == ARGUMENT) {
        serve(arguments.next().map(PathBuf::from));
    }
    CAN_START.store(true, Ordering::SeqCst);
}

fn serve(bundled_dir: Option<PathBuf>) -> ! {
    SERVES.store(true, Ordering::SeqCst);
    keep_to_itself();
    engine::configure(bundled_dir);
    let (tell, told) = mpsc::channel::<Any>();
    // The one that asks may be gone while a PDF is read that never comes to an end.
    std::thread::spawn(move || {
        let mut from = BufReader::new(io::stdin());
        while let Ok(task) = receive(&mut from) {
            let _ = tell.send(task);
        }
        std::process::exit(0);
    });
    let mut to = io::stdout().lock();
    while let Ok(task) = told.recv() {
        if do_any(task, &mut to).is_err() {
            break;
        }
    }
    std::process::exit(0)
}

/// Lets `fill` write an answer where the program that asked can read it. `None` in a program that
/// reads PDFs for itself, and where the system has no room or does not allow it.
pub(super) fn fill_shared<T>(length: usize, fill: impl FnOnce(&mut [u8]) -> T) -> Option<T> {
    if !SERVES.load(Ordering::SeqCst) || length == 0 {
        return None;
    }
    let mut kept = PICTURE.lock().unwrap_or_else(|p| p.into_inner());
    let picture = match kept.take().filter(|it| it.bytes().len() >= length) {
        Some(picture) => picture,
        None => Shared::new(length).ok()?,
    };
    Some(fill(&mut kept.insert(picture).bytes_mut()[..length]))
}

pub(super) fn answer<T: Task>(task: T, to: &mut impl Write) -> io::Result<()> {
    let mut answer = task.run().map_err(Failure::from);
    if let Some(length) = answer.as_ref().ok().and_then(Answer::shared) {
        let kept = PICTURE.lock().unwrap_or_else(|p| p.into_inner());
        let picture = kept.as_ref().ok_or(io::ErrorKind::NotFound)?;
        let place = Raw::Shared {
            name: picture.name().to_owned(),
            size: picture.bytes().len(),
            length,
        };
        return send(to, &(answer, place), &[]);
    }
    let raw = answer.as_mut().ok().and_then(Answer::raw);
    let raw = raw.map(std::mem::take).unwrap_or_default();
    send(to, &(answer, Raw::Follows(raw.len() as u64)), &raw)
}

/// Bounds the memory to a quarter of the machine's, and lets the system report no crash to the user.
fn keep_to_itself() {
    let most = machine_memory().map(|all| all / 4);
    #[cfg(any(all(target_os = "linux", target_env = "gnu"), target_os = "macos"))]
    // SAFETY: the pointer is to a value that outlives the call.
    unsafe {
        // macOS takes the limit, but does not count what is mapped.
        if let Some(most) = most {
            let limit = libc::rlimit {
                rlim_cur: most,
                rlim_max: most,
            };
            libc::setrlimit(libc::RLIMIT_DATA, &limit);
        }
        #[cfg(target_os = "linux")]
        libc::prctl(libc::PR_SET_DUMPABLE, 0);
    }
    #[cfg(windows)]
    // SAFETY: the pointer is to a value of the size that is given. The handle of the job stays open
    // for as long as the program runs.
    unsafe {
        use windows::Win32::System::Diagnostics::Debug::{
            SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
        };
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        if let (Some(most), Ok(job)) = (most, CreateJobObjectW(None, None)) {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            limits.ProcessMemoryLimit = most as usize;
            let _ = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            );
            let _ = AssignProcessToJobObject(job, GetCurrentProcess());
        }
    }
    #[cfg(not(any(
        all(target_os = "linux", target_env = "gnu"),
        target_os = "macos",
        windows
    )))]
    let _ = most;
}

struct Reader {
    child: Running,
    pipes: Pipes,
}

/// Ends the program when it is dropped.
struct Running(Child);

struct Pipes {
    to: ChildStdin,
    from: ChildStdout,
    picture: Option<Shared>,
}

impl Reader {
    fn start() -> io::Result<Reader> {
        let program = std::env::current_exe()?;
        // An update may have replaced the file since this program was started.
        #[cfg(target_os = "linux")]
        let program = match program.exists() {
            true => program,
            false => PathBuf::from("/proc/self/exe"),
        };
        let mut command = Command::new(program);
        command
            .arg(ARGUMENT)
            .args(engine::bundled_dir().map(OsString::from))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
        }
        let mut child = {
            let _alone = STARTING.lock().unwrap_or_else(|p| p.into_inner());
            command.spawn()?
        };
        let pipes = child.stdin.take().zip(child.stdout.take());
        let (to, from) = pipes.ok_or_else(|| io::Error::other("the reader has no pipes"))?;
        Ok(Reader {
            child: Running(child),
            pipes: Pipes {
                to,
                from,
                picture: None,
            },
        })
    }

    fn is_running(&mut self) -> bool {
        matches!(self.child.0.try_wait(), Ok(None))
    }
}

impl Pipes {
    fn ask<A: Answer>(
        &mut self,
        task: &Any,
        take: impl FnOnce(&mut A, &[u8]),
    ) -> io::Result<Result<A, Failure>> {
        send(&mut self.to, task, &[])?;
        let (mut answer, raw): (Result<A, Failure>, Raw) = receive(&mut self.from)?;
        let followed;
        let raw = match raw {
            Raw::Follows(length) => {
                followed = read_all(&mut self.from, length)?;
                followed.as_slice()
            }
            Raw::Shared { name, size, length } => {
                let picture = match self.picture.take().filter(|it| it.name() == name) {
                    Some(picture) => picture,
                    None => Shared::open(&name, size)?,
                };
                let bytes = self.picture.insert(picture).bytes();
                bytes.get(..length).ok_or(io::ErrorKind::UnexpectedEof)?
            }
        };
        if let Ok(answer) = &mut answer {
            take(answer, raw);
        }
        Ok(answer)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn not_started(e: io::Error) -> CoreError {
    CoreError::Pdf(format!("the program that reads PDFs did not start: {e}"))
}

/// What became of a paper whose reading ended the reader.
fn ended(paper: Option<PathBuf>, e: &io::Error) -> CoreError {
    let Some(paper) = paper else {
        return CoreError::Pdf(format!("the program that reads PDFs ended: {e}"));
    };
    unfinished::add(&paper);
    CoreError::UnreadablePdf(paper.display().to_string())
}

/// The paper of a task. Fails when it ended the reader already, as it would again for each page.
fn not_unfinished(task: &impl Task) -> Result<Option<PathBuf>, CoreError> {
    match task.paper() {
        Some(paper) if unfinished::has(paper) => {
            Err(CoreError::UnreadablePdf(paper.display().to_string()))
        }
        paper => Ok(paper.map(Path::to_owned)),
    }
}

fn ask_reader<T: Task>(
    task: T,
    take: impl FnOnce(&mut T::Answer, &[u8]),
) -> Result<T::Answer, CoreError> {
    let paper = not_unfinished(&task)?;
    let mut kept = READER.lock().unwrap_or_else(|p| p.into_inner());
    if !kept.as_mut().is_some_and(Reader::is_running) {
        let reader = Reader::start().map_err(not_started)?;
        ID.store(reader.child.0.id(), Ordering::SeqCst);
        *kept = Some(reader);
    }
    let Some(reader) = kept.as_mut() else {
        return Err(not_started(io::Error::other("there is none")));
    };
    match reader.pipes.ask(&task.into(), take) {
        Ok(answer) => Ok(answer?),
        Err(e) => {
            ID.store(0, Ordering::SeqCst);
            *kept = None;
            Err(ended(paper, &e))
        }
    }
}

fn with_raw<A: Answer>(answer: &mut A, raw: &[u8]) {
    if let Some(own) = answer.raw() {
        *own = raw.to_vec();
    }
}

async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CoreError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(CoreError::Pdf(format!("the PDF task failed: {e}"))))
}

/// One after the other.
pub(crate) async fn ask<T: Task>(task: T) -> Result<T::Answer, CoreError> {
    off_thread(move || match CAN_START.load(Ordering::SeqCst) {
        true => ask_reader(task, with_raw),
        false => task.run(),
    })
    .await
}

/// As [`ask`], with the raw bytes of the answer in `memory`. Fails with `InvalidInput` when they
/// are not as many.
pub(crate) async fn ask_into<T: Task, M: AsMut<[u8]> + Send + 'static>(
    task: T,
    mut memory: M,
) -> Result<M, CoreError> {
    off_thread(move || {
        let into = memory.as_mut();
        let mut wanted = into.len();
        let mut fill = |raw: &[u8]| match raw.len() == into.len() {
            true => into.copy_from_slice(raw),
            false => wanted = raw.len(),
        };
        match CAN_START.load(Ordering::SeqCst) {
            true => drop(ask_reader(task, |_, raw| fill(raw))?),
            false => fill(task.run()?.raw().map_or(&[], |raw| raw)),
        }
        match wanted == into.len() {
            true => Ok(memory),
            false => Err(CoreError::InvalidInput(format!(
                "{} bytes are not the {wanted} of the picture",
                into.len()
            ))),
        }
    })
    .await
}

/// For what takes long and needs no PDFium: in a program that ends with it, beside the one that
/// draws the pages. That program ends too when nobody waits for the answer any more.
pub(crate) async fn ask_alone<T: Task>(task: T) -> Result<T::Answer, CoreError> {
    if !CAN_START.load(Ordering::SeqCst) {
        return off_thread(move || task.run()).await;
    }
    let (reader, paper) = off_thread(move || {
        let paper = not_unfinished(&task)?;
        Ok(((Reader::start().map_err(not_started)?, task.into()), paper))
    })
    .await?;
    let (Reader { child, mut pipes }, task) = reader;
    let _ends = child;
    let answer = off_thread(move || Ok(pipes.ask(&task, with_raw)));
    Ok(answer.await?.map_err(|e| ended(paper, &e))??)
}

/// Runs `f` while no PDF is being read by PDFium. Windows neither renames nor deletes an open file.
pub(crate) async fn with_files_closed<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CoreError> {
    off_thread(move || {
        let _reader = READER.lock().unwrap_or_else(|p| p.into_inner());
        let _here = engine::PDF_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        f()
    })
    .await
}

/// The process that draws the pages, which is a part of this program to the user.
pub(crate) fn process() -> Option<u32> {
    Some(ID.load(Ordering::SeqCst)).filter(|id| *id != 0)
}
