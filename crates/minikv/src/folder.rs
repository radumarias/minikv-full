//! A real folder on the disk.

use crate::store::Disk;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Error, ErrorKind, Result};
use std::os::unix::fs::{FileExt, MetadataExt};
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
fn above(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn sync_names(path: &Path) -> Result<()> {
    File::open(path)?.sync_all()
}

/// Whether only somebody else can have made something in this folder, if we may not read it: only its owner may make
/// something there, and its owner may read it.
fn is_foreign(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|what| what.mode() & 0o400 != 0 && what.mode() & 0o022 == 0)
}

fn unsafe_name(path: &Path, e: Error) -> Error {
    Error::new(e.kind(), format!("the names in {} can't be made safe: {e}", path.display()))
}

/// Makes the name of a folder safe, and the names of all above it, whoever made them. Otherwise a loss of power could
/// take the whole folder away.
// rule: S1 v1
pub(crate) fn make_names_safe(path: &Path) -> Result<()> {
    fs::canonicalize(path)?.ancestors().skip(1).try_for_each(|above| match sync_names(above) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied && is_foreign(above) => Ok(()),
        other => other.map_err(|e| unsafe_name(above, e)),
    })
}

/// Makes the folder, and those above it that are missing. The name of each is safe before the next one is made.
// rule: S1 v1
pub(crate) fn make(path: &Path) -> Result<()> {
    if is_there(path)? {
        return make_names_safe(path);
    }
    let above = above(path);
    make(above)?;
    // Opened before anything is made, so that nothing is left behind if its names can't be made safe.
    let names = File::open(above).map_err(|e| unsafe_name(above, e))?;
    match fs::create_dir(path) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        other => other?,
    }
    names.sync_all().map_err(|e| unsafe_name(above, e))
}

/// Waits until nobody else is in the folder. Those who only look wait in the same line as those who write. If they
/// could look together, new ones would always come in before somebody who wants to write.
// rule: S9 v1
pub(crate) fn lock(path: &Path) -> Result<Lock> {
    let folder = File::open(path)?;
    loop {
        match folder.lock() {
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
