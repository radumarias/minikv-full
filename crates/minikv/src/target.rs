//! The folder that a backup makes. It stands under another name beside its place until it is whole.

use crate::copying::BEGUN;
use crate::folder::{above, lock_now, make_names_safe, Lock};
use crate::store::{DATA, NEW, NOTE};
use std::ffi::OsString;
use std::fs::{self, DirBuilder, DirEntry, File, Metadata, Permissions};
use std::io::{Error, ErrorKind, Result};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// A folder in which a copy is made. Nobody else can open it, and no other backup works in it.
pub(crate) struct Target {
    /// Where it is now.
    pub path: PathBuf,
    /// The name that it gets at the end.
    to: PathBuf,
    _lock: Lock,
}

fn refused<T>(what: String) -> Result<T> {
    Err(Error::other(what))
}

/// Finds out whether a copy of this folder can be made there. Makes nothing.
// rule: S24 v1
pub(crate) fn check(dir: &Path, to: &Path) -> Result<()> {
    let Some(name) = to.file_name() else { return refused(format!("{} is there already", to.display())) };
    let above = above(to);
    // The name alone, so that a slash behind it makes no difference.
    match fs::symlink_metadata(above.join(name)) {
        Ok(_) => return refused(format!("{} is there already", to.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(Error::new(e.kind(), format!("{}: {e}", to.display()))),
    }
    let whole = fs::canonicalize(above).map_err(|e| Error::new(e.kind(), format!("the folder {} for the copy: {e}", above.display())))?;
    if whole.starts_with(fs::canonicalize(dir)?) {
        return refused(format!("{} would stand inside the store itself", to.display()));
    }
    Ok(())
}

impl Target {
    /// Makes the folder, or goes on with one that an earlier backup had only begun.
    // rule: S24 v1, S25 v1
    pub(crate) fn begin(to: &Path) -> Result<Target> {
        let name = to.file_name().unwrap_or_default();
        let to = above(to).join(name);
        let path = to.with_file_name([name, ".unfinished".as_ref()].into_iter().collect::<OsString>());
        let is_new = match DirBuilder::new().mode(0o700).create(&path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
            other => other.map(|()| true).map_err(|e| about(&path, e))?,
        };
        let lock = lock_now(&path).map_err(|e| about(&path, e))?;
        let Some(lock) = lock else { return refused(format!("another backup is working in {}", path.display())) };
        // Another one can have finished it, and given it its name, before we held it.
        if !lock.is_still_at(&path) {
            return refused(format!("another backup was working in {}", path.display()));
        }
        let target = Target { path, to, _lock: lock };
        if !is_new {
            target.take_over()?;
        }
        Ok(target)
    }

    /// Changes nothing if there is anything in it that no backup has begun.
    // rule: S24 v1, S25 v1
    fn take_over(&self) -> Result<()> {
        if self.path.join(DATA).symlink_metadata().is_ok() {
            return refused(format!("there is a whole copy in {} already. Give it another name or delete it", self.path.display()));
        }
        if !self.is_only_begun()? {
            return refused(format!("there is something in {} that no backup has begun", self.path.display()));
        }
        // On a disk that knows no rights this does nothing.
        let _ = fs::set_permissions(&self.path, Permissions::from_mode(0o700));
        self.clear()
    }

    /// Whether it is ours, and holds nothing but what a backup writes before it is whole.
    fn is_only_begun(&self) -> Result<bool> {
        let mut names = self.names()?;
        names.sort();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let is_known = names.is_empty() || names == [NOTE] && self.has_begun(true)? || names == [NEW, NOTE] && self.has_begun(false)?;
        Ok(is_known && self.is_ours()?)
    }

    /// The names of all files in it, and `?` for anything that is no file.
    fn names(&self) -> Result<Vec<String>> {
        let name = |entry: Result<DirEntry>| {
            let entry = entry?;
            Ok(if entry.file_type()?.is_file() { entry.file_name().to_string_lossy().into_owned() } else { "?".into() })
        };
        fs::read_dir(&self.path)?.map(name).collect()
    }

    /// If the folder is somebody else's, they could open it again while the copy is made.
    fn is_ours(&self) -> Result<bool> {
        Ok(fs::symlink_metadata(&self.path)?.uid() == fs::metadata("/proc/self")?.uid())
    }

    /// Whether the sentence for people is the one of a backup. It can be cut short if nothing else is there yet.
    fn has_begun(&self, may_be_short: bool) -> Result<bool> {
        let text = fs::read(self.path.join(NOTE))?;
        Ok(text == BEGUN || may_be_short && BEGUN.starts_with(&text))
    }

    fn clear(&self) -> Result<()> {
        // The sentence goes last. As long as it is there, nobody takes what is left for a store.
        [DATA, NEW, NOTE].into_iter().try_for_each(|name| match fs::remove_file(self.path.join(name)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(about(&self.path, e)),
            _ => Ok(()),
        })
    }

    /// Takes away what was made, as far as that is still possible.
    // rule: S24 v1
    pub(crate) fn give_up(&self) {
        let _ = self.clear().and_then(|()| fs::remove_dir(&self.path));
    }

    /// The copy of the store with this data is whole and safe. Gives it its name and its rights.
    // rule: S24 v1, S25 v1
    pub(crate) fn finish(&self, data: &Path) -> Result<()> {
        let rights = rights_like(data, fs::metadata(&self.path)?.gid())?;
        // If the disk knows no rights, there are none to give. Nobody else gets to the files as long as the folder is closed.
        let _ = self.open_files(rights);
        if self.to.symlink_metadata().is_ok() {
            return refused(format!("{} is there already", self.to.display()));
        }
        fs::rename(&self.path, &self.to).map_err(|e| about(&self.to, e))?;
        make_names_safe(&self.to).and_then(|()| self.open_folder(rights)).inspect_err(|_| {
            let _ = fs::set_permissions(&self.to, Permissions::from_mode(0o700)).and_then(|()| fs::rename(&self.to, &self.path));
        })
    }

    fn open_files(&self, rights: u32) -> Result<()> {
        [DATA, NOTE].into_iter().try_for_each(|name| {
            let file = File::open(self.path.join(name))?;
            let mode = file.metadata()?.mode() & 0o7777 & (rights & 0o066 | 0o600);
            file.set_permissions(Permissions::from_mode(mode))?;
            file.sync_all()
        })
    }

    /// Only once its name is safe. Otherwise it could come back under the other name after a loss of power, and open.
    // rule: S24 v1, S25 v1
    fn open_folder(&self, rights: u32) -> Result<()> {
        let folder = File::open(&self.to)?;
        let keeps = folder.metadata()?.mode() & 0o7000;
        let _ = folder.set_permissions(Permissions::from_mode(keeps | rights & 0o077 & !umask() | 0o700));
        folder.sync_all()
    }
}

fn about(path: &Path, e: Error) -> Error {
    Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// Which rights the program takes away from everything that it makes. If nobody can say, all but those of the owner.
fn umask() -> u32 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let digits = status.lines().find_map(|line| line.strip_prefix("Umask:"));
    digits.and_then(|digits| u32::from_str_radix(digits.trim(), 8).ok()).unwrap_or(0o077)
}

/// What others than the owner may do in a copy of the store whose data is in this file, if the copy has this group. Nothing, if
/// one of the folders above it or the file itself is closed to them.
// rule: S25 v1
fn rights_like(data: &Path, group: u32) -> Result<u32> {
    let dir = fs::canonicalize(above(data))?;
    let outer: Vec<Metadata> = dir.ancestors().skip(1).map(fs::metadata).collect::<Result<_>>()?;
    let (dir, file) = (fs::metadata(&dir)?, fs::metadata(data)?);
    let rights = |of: &dyn Fn(&Metadata) -> u32| {
        let is_open = outer.iter().all(|folder| of(folder) & 1 == 1) && of(&file) & 4 == 4;
        if is_open { of(&dir) } else { 0 }
    };
    // Somebody in the group of the store has perhaps less rights there than all others, and can be one of the others here.
    let as_other = |what: &Metadata| what.mode() & 7 & if what.gid() == group { 7 } else { what.mode() >> 3 };
    let as_group = |what: &Metadata| if what.gid() == group { what.mode() >> 3 & 7 } else { as_other(what) };
    Ok(rights(&as_group) << 3 | rights(&as_other))
}
