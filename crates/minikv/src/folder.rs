//! A real folder on the disk.

use crate::store::{Disk, DATA};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Error, ErrorKind, Result};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

/// The files of one folder. A file stays open once `len` or `write` has found it, so a program goes on reading the file
/// that it checked, also if another one puts a new file in its place. `len` looks for the name again.
pub(crate) struct Folder {
    path: PathBuf,
    writes: bool,
    open: RefCell<HashMap<String, File>>,
}

/// Holds up other programs that want this folder, until it is dropped.
pub(crate) struct Lock(#[allow(dead_code)] File);

fn missing(e: &Error) -> bool {
    e.kind() == ErrorKind::NotFound
}

/// Whether there is such a folder. Anything else with this name is trouble.
// rule: S8 v1
pub(crate) fn is_there(path: &Path) -> Result<bool> {
    match fs::metadata(path) {
        Ok(what) if what.is_dir() => Ok(true),
        Ok(_) => Err(Error::new(ErrorKind::NotADirectory, format!("{} is a file and not a folder", path.display()))),
        Err(e) if missing(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

/// The folder in which this one stands.
fn above(path: &Path) -> Option<&Path> {
    path.parent().map(|p| if p.as_os_str().is_empty() { Path::new(".") } else { p })
}

fn sync_names(path: &Path) -> Result<()> {
    File::open(path)?.sync_all()
}

/// Makes the folder, and those above it that are missing. The name of each is safe before the next one is made, so only
/// the name of the lowest one that is there already can be unsafe, if a program was killed after it had made it.
// rule: S1 v1
fn make(path: &Path) -> Result<()> {
    let above = above(path);
    if is_there(path)? {
        return match above.map_or(Ok(()), sync_names) {
            // Who may not read the folder above has not made this one either.
            Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(()),
            other => other,
        };
    }
    above.map_or(Ok(()), make)?;
    match fs::create_dir(path) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        other => other?,
    }
    above.map_or(Ok(()), sync_names)
}

/// Makes the folder, unless there is a store in it already.
pub(crate) fn prepare(path: &Path) -> Result<()> {
    if is_there(path)? && path.join(DATA).exists() {
        return Ok(());
    }
    make(path)
}

/// Waits until nobody writes there, and for a writer also until nobody reads.
// rule: S9 v1
pub(crate) fn lock(path: &Path, to_write: bool) -> Result<Lock> {
    let folder = File::open(path)?;
    loop {
        match if to_write { folder.lock() } else { folder.lock_shared() } {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            other => return other.map(|()| Lock(folder)),
        }
    }
}

impl Folder {
    pub(crate) fn new(path: &Path, writes: bool) -> Self {
        Folder { path: path.to_path_buf(), writes, open: RefCell::default() }
    }

    fn with<T>(&self, name: &str, step: impl FnOnce(&File) -> Result<T>) -> Result<T> {
        let open = self.open.borrow();
        let file = open.get(name).ok_or(Error::from(ErrorKind::NotFound));
        file.and_then(step).map_err(|e| self.about(name, e))
    }

    /// The same error, and which file it is about.
    fn about(&self, name: &str, e: Error) -> Error {
        Error::new(e.kind(), format!("{}: {e}", self.path.join(name).display()))
    }
}

impl Disk for Folder {
    fn len(&self, name: &str) -> Result<Option<u64>> {
        self.open.borrow_mut().remove(name);
        match OpenOptions::new().read(true).write(self.writes).open(self.path.join(name)) {
            Ok(file) => {
                let len = file.metadata()?.len();
                self.open.borrow_mut().insert(name.into(), file);
                Ok(Some(len))
            }
            Err(e) if missing(&e) => Ok(None),
            Err(e) => Err(self.about(name, e)),
        }
    }

    fn read(&self, name: &str, at: u64, into: &mut [u8]) -> Result<usize> {
        loop {
            match self.with(name, |file| file.read_at(into, at)) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                other => return other,
            }
        }
    }

    fn write(&mut self, name: &str, at: u64, bytes: &[u8]) -> Result<()> {
        if !self.open.borrow().contains_key(name) {
            let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(self.path.join(name));
            self.open.borrow_mut().insert(name.into(), file.map_err(|e| self.about(name, e))?);
        }
        self.with(name, |file| file.write_all_at(bytes, at))
    }

    fn cut(&mut self, name: &str, len: u64) -> Result<()> {
        self.with(name, |file| file.set_len(len))
    }

    // rule: S1 v1
    fn sync(&mut self, name: &str) -> Result<()> {
        self.with(name, File::sync_all)
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        fs::rename(self.path.join(from), self.path.join(to)).map_err(|e| self.about(to, e))?;
        let mut open = self.open.borrow_mut();
        open.remove(to);
        if let Some(file) = open.remove(from) {
            open.insert(to.into(), file);
        }
        Ok(())
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        self.open.borrow_mut().remove(name);
        fs::remove_file(self.path.join(name)).map_err(|e| self.about(name, e))
    }

    // rule: S1 v1
    fn sync_folder(&mut self) -> Result<()> {
        sync_names(&self.path)
    }
}
