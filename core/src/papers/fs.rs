use crate::error::{io_at, CoreError};
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::path::Path;

/// Writes through a `.part` sibling, fsyncs, renames over the destination, fsyncs the
/// directory. A crash leaves either the old file or the new one, never a torn one.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    write_with(path, bytes, File::options())
}

/// [`atomic_write`] of a file that no other account of a Unix machine can read at any time.
pub fn atomic_write_private(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut options = File::options();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    write_with(path, bytes, options)
}

fn write_with(path: &Path, bytes: &[u8], mut options: OpenOptions) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_at(parent, e))?;
    }
    let part = part_path(path);
    // One that was left behind can be a second name of a file of the user.
    let _ = std::fs::remove_file(&part);
    let created = options.write(true).create_new(true).open(&part);
    let written = created.and_then(|mut file| {
        use std::io::Write;
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return Err(io_at(&part, e));
    }
    if let Err(e) = std::fs::rename(&part, path) {
        let _ = std::fs::remove_file(&part);
        return Err(io_at(path, e));
    }
    if let Some(parent) = path.parent() {
        sync_dir(parent)?;
    }
    Ok(())
}

/// Copies `source` to `destination` through a `.part` sibling with the same guarantees, and
/// compares the copy with the original before the rename.
pub fn copy_atomic(source: &Path, destination: &Path) -> Result<(), CoreError> {
    if !source.is_file() {
        return Err(CoreError::Io(format!(
            "no readable file at {}",
            source.display()
        )));
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_at(parent, e))?;
    }
    let part = part_path(destination);
    let _ = std::fs::remove_file(&part);
    let copied = (|| -> std::io::Result<()> {
        let mut reader = std::fs::File::open(source)?;
        let mut writer = std::fs::File::create(&part)?;
        std::io::copy(&mut reader, &mut writer)?;
        writer.sync_all()
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&part);
        return Err(io_at(destination, e));
    }
    if !same_content(&part, source)? {
        let _ = std::fs::remove_file(&part);
        return Err(CoreError::Io(format!(
            "the copy of {} did not match the original and was discarded",
            source.display()
        )));
    }
    if let Err(e) = std::fs::rename(&part, destination) {
        let _ = std::fs::remove_file(&part);
        return Err(io_at(destination, e));
    }
    if let Some(parent) = destination.parent() {
        sync_dir(parent)?;
    }
    Ok(())
}

/// Makes `destination` a second name of `source`, which takes no space and stays when the first
/// name is deleted. Where that cannot be, such as on another disk, it is a copy.
pub fn link_or_copy(source: &Path, destination: &Path) -> Result<(), CoreError> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_at(parent, e))?;
    }
    // A link to a symbolic link would be one too, and be gone with its target.
    let Ok(source_file) = std::fs::canonicalize(source) else {
        return copy_atomic(source, destination);
    };
    let part = part_path(destination);
    let _ = std::fs::remove_file(&part);
    if std::fs::hard_link(&source_file, &part).is_err() {
        return copy_atomic(source, destination);
    }
    if let Err(e) = std::fs::rename(&part, destination) {
        let _ = std::fs::remove_file(&part);
        return Err(io_at(destination, e));
    }
    // Renaming one name of a file to another of its names does nothing on Unix.
    let _ = std::fs::remove_file(&part);
    if let Some(parent) = destination.parent() {
        sync_dir(parent)?;
    }
    Ok(())
}

/// Whether two files hold the same bytes.
pub fn same_content(a: &Path, b: &Path) -> Result<bool, CoreError> {
    let open = |path| std::fs::File::open(path).map_err(|e| io_at(path, e));
    let (mut file_a, mut file_b) = (open(a)?, open(b)?);
    let size = |file: &std::fs::File, path| {
        let about = file.metadata().map_err(|e| io_at(path, e))?;
        Ok::<_, CoreError>(about.len())
    };
    if size(&file_a, a)? != size(&file_b, b)? {
        return Ok(false);
    }
    let (mut from_a, mut from_b) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let read = file_a.read(&mut from_a).map_err(|e| io_at(a, e))?;
        if read == 0 {
            return Ok(true);
        }
        let from_b = &mut from_b[..read];
        file_b.read_exact(from_b).map_err(|e| io_at(b, e))?;
        if from_a[..read] != *from_b {
            return Ok(false);
        }
    }
}

pub fn part_path(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    std::path::PathBuf::from(name)
}

#[cfg(unix)]
pub fn sync_dir(dir: &Path) -> Result<(), CoreError> {
    std::fs::File::open(dir)
        .and_then(|file| file.sync_all())
        .map_err(|e| io_at(dir, e))
}

#[cfg(not(unix))]
pub fn sync_dir(_dir: &Path) -> Result<(), CoreError> {
    Ok(())
}

/// Whether two paths name the same file, compared canonically so `a/./b`, a symlink or a
/// relative spelling cannot hide the identity.
pub fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// `path` with every existing prefix canonicalised, for comparing a folder that may not
/// exist yet against one that does.
pub fn canonical_ish(path: &Path) -> std::path::PathBuf {
    let mut existing = path;
    let mut tail = Vec::new();
    while !existing.exists() {
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                tail.push(name.to_owned());
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
    let mut resolved = existing
        .canonicalize()
        .unwrap_or_else(|_| existing.to_path_buf());
    for name in tail.into_iter().rev() {
        resolved.push(name);
    }
    resolved
}
