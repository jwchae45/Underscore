//! Memory that two programs see. A pipe takes longer for a picture than a copy.

use std::io;
use uuid::Uuid;

pub(super) struct Shared {
    name: String,
    start: *mut u8,
    length: usize,
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
}

// SAFETY: it is memory that any thread may use until `drop`.
unsafe impl Send for Shared {}

impl Shared {
    pub fn new(length: usize) -> io::Result<Shared> {
        // macOS takes no name of more than 31 letters.
        let name = Uuid::new_v4().simple().to_string();
        Shared::map(format!("/u{}", &name[..24]), length, true)
    }

    /// What the other program made. Nobody else can open it from then on, where names have to be
    /// taken back.
    pub fn open(name: &str, length: usize) -> io::Result<Shared> {
        Shared::map(name.to_owned(), length, false)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `length` bytes are mapped there. The other program writes only while it is asked.
        unsafe { std::slice::from_raw_parts(self.start, self.length) }
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `bytes`.
        unsafe { std::slice::from_raw_parts_mut(self.start, self.length) }
    }

    #[cfg(unix)]
    fn map(name: String, length: usize, is_new: bool) -> io::Result<Shared> {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        let path = std::ffi::CString::new(name.as_str())?;
        let flags = match is_new {
            true => libc::O_RDWR | libc::O_CREAT | libc::O_EXCL,
            false => libc::O_RDWR,
        };
        // SAFETY: the name ends with a zero, and nothing else has the file that is opened.
        let file = unsafe {
            let file = libc::shm_open(path.as_ptr(), flags, 0o600 as libc::c_uint);
            if file < 0 {
                return Err(io::Error::last_os_error());
            }
            if !is_new {
                libc::shm_unlink(path.as_ptr());
            }
            OwnedFd::from_raw_fd(file)
        };
        let size = libc::off_t::try_from(length).map_err(io::Error::other)?;
        // SAFETY: the file is open.
        if is_new && unsafe { libc::ftruncate(file.as_raw_fd(), size) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // Writing to what the system has no room for would end the program.
        #[cfg(target_os = "linux")]
        // SAFETY: the file is open.
        if is_new && unsafe { libc::posix_fallocate(file.as_raw_fd(), 0, size) } != 0 {
            // SAFETY: the name ends with a zero.
            unsafe { libc::shm_unlink(path.as_ptr()) };
            return Err(io::ErrorKind::StorageFull.into());
        }
        // SAFETY: the system chooses where, and the file has `length` bytes.
        let start = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                length,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        match start == libc::MAP_FAILED {
            true => Err(io::Error::last_os_error()),
            false => Ok(Shared {
                name,
                start: start.cast(),
                length,
            }),
        }
    }

    #[cfg(windows)]
    fn map(name: String, length: usize, is_new: bool) -> io::Result<Shared> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows::Win32::System::Memory::{
            CreateFileMappingW, MapViewOfFile, OpenFileMappingW, FILE_MAP_ALL_ACCESS,
            PAGE_READWRITE,
        };
        let path = HSTRING::from(&name);
        let size = length as u64;
        // SAFETY: the name ends with a zero, and the view has `length` bytes.
        unsafe {
            let handle = match is_new {
                true => CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    None,
                    PAGE_READWRITE,
                    (size >> 32) as u32,
                    size as u32,
                    &path,
                )?,
                false => OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, &path)?,
            };
            let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, length);
            if view.Value.is_null() {
                let error = io::Error::last_os_error();
                let _ = CloseHandle(handle);
                return Err(error);
            }
            Ok(Shared {
                name,
                start: view.Value.cast(),
                length,
                handle,
            })
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: what `map` mapped, which nothing borrows any more.
        #[cfg(unix)]
        unsafe {
            libc::munmap(self.start.cast(), self.length);
        }
        #[cfg(windows)]
        unsafe {
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::System::Memory::{UnmapViewOfFile, MEMORY_MAPPED_VIEW_ADDRESS};
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.start.cast(),
            });
            let _ = CloseHandle(self.handle);
        }
    }
}
