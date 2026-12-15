//! What [`crate::Fs`] needs of the archive code to show archives as folders: places in archives
//! ([`ArchivePath`]) are listed and read through [`ArchiveFs`]. `RoutingFs` in arke-remote sends
//! them here, as it sends servers' to the connections.

use std::io;

use rust_i18n::t;

use crate::Entry;
use crate::archive_path::ArchivePath;
use crate::fs::{DirIter, ReadSeek};

pub use crate::fs::Stale;

/// Lists and reads what is inside archives. Background threads only, like [`crate::Fs`]; several
/// threads may ask at once, for the same archive too.
///
/// Errors are the file system's: `NotFound` for an archive or an item that isn't there,
/// `NotADirectory` for a listing of a file, `PermissionDenied` for an archive file that can't be
/// opened. Anything else is shown to the user as the error words it, so its text is a localized
/// one (or a [`crate::net::LocationError`]).
pub trait ArchiveFs: Send + Sync + 'static {
    /// The items in `folder`, its subfolders as folders and nothing of what is in them. Names are
    /// what [`ArchivePath::join`] takes: one name, no separator, no `..`.
    ///
    /// Asked again each time the folder is shown and each time the archive file changed, so an
    /// archive that was read already and hasn't changed since answers from memory.
    fn list(&self, folder: &ArchivePath) -> io::Result<DirIter>;

    /// [`Self::list`] for somebody who looks at the folder: an archive that takes long to read
    /// gives the items as they come, until `stale` says that they aren't wanted any more, and the
    /// user may be asked for the password its names take.
    fn list_until(&self, folder: &ArchivePath, stale: Stale) -> io::Result<DirIter> {
        drop(stale);
        self.list(folder)
    }

    /// One item, as [`Self::list`] gives it. The archive itself is a folder with its name.
    fn stat(&self, item: &ArchivePath) -> io::Result<Entry>;

    /// All of a file's bytes; an error, without reading them, when there are more than `max_len`.
    fn read(&self, file: &ArchivePath, max_len: u64) -> io::Result<Vec<u8>>;

    /// Up to `len` bytes from a file's start, unpacking no more than it has to.
    fn read_head(&self, file: &ArchivePath, len: u64) -> io::Result<Vec<u8>>;

    /// A file for reading in any order.
    fn open(&self, file: &ArchivePath) -> io::Result<Box<dyn ReadSeek>>;
}

/// The message for what can't be done with an item in an archive.
pub fn not_available() -> String {
    t!("io.not_in_archive").into_owned()
}

/// Stands where the archive code isn't plugged in: every place says it isn't available.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoArchives;

impl NoArchives {
    fn unsupported() -> io::Error {
        io::Error::new(io::ErrorKind::Unsupported, not_available())
    }
}

impl ArchiveFs for NoArchives {
    fn list(&self, _: &ArchivePath) -> io::Result<DirIter> {
        Err(Self::unsupported())
    }
    fn stat(&self, _: &ArchivePath) -> io::Result<Entry> {
        Err(Self::unsupported())
    }
    fn read(&self, _: &ArchivePath, _: u64) -> io::Result<Vec<u8>> {
        Err(Self::unsupported())
    }
    fn read_head(&self, _: &ArchivePath, _: u64) -> io::Result<Vec<u8>> {
        Err(Self::unsupported())
    }
    fn open(&self, _: &ArchivePath) -> io::Result<Box<dyn ReadSeek>> {
        Err(Self::unsupported())
    }
}

/// Archives in memory, for tests.
#[cfg(any(test, feature = "test-support"))]
pub mod fake {
    use std::sync::Arc;

    use super::{ArchiveFs, ArchivePath, DirIter, Entry, ReadSeek, io};
    use crate::fake::FakeFs;
    use crate::fs::Fs as _;
    use crate::{EntryKind, archive_path};

    /// Places in archives kept in a [`FakeFs`] of their own, under their canonical paths: fill it,
    /// make it hang or fail through [`Self::files`].
    #[derive(Default)]
    pub struct FakeArchives {
        files: Arc<FakeFs>,
    }

    impl FakeArchives {
        /// No archives.
        pub fn new() -> Arc<Self> {
            Arc::default()
        }

        /// The file system the places are in.
        pub fn files(&self) -> &FakeFs {
            &self.files
        }

        /// Adds `entries` to the folder `place` (a canonical path) and makes the folders above
        /// it. Panics when `place` isn't in an archive.
        pub fn insert(&self, place: &str, entries: Vec<Entry>) {
            let path = std::path::Path::new(place);
            assert!(archive_path::in_archive(path), "{place} is in no archive");
            self.files.insert_dir(path, entries);
        }
    }

    impl ArchiveFs for FakeArchives {
        fn list(&self, folder: &ArchivePath) -> io::Result<DirIter> {
            self.files.read_dir(&folder.to_path())
        }
        fn stat(&self, item: &ArchivePath) -> io::Result<Entry> {
            if item.is_root() {
                drop(self.files.read_dir(&item.to_path())?);
                return Ok(Entry::new(item.name(), EntryKind::Dir, 0, None, 0));
            }
            self.files.stat(&item.to_path())
        }
        fn read(&self, file: &ArchivePath, max_len: u64) -> io::Result<Vec<u8>> {
            self.files.read(&file.to_path(), max_len)
        }
        fn read_head(&self, file: &ArchivePath, len: u64) -> io::Result<Vec<u8>> {
            self.files.read_head(&file.to_path(), len)
        }
        fn open(&self, file: &ArchivePath) -> io::Result<Box<dyn ReadSeek>> {
            self.files.open(&file.to_path())
        }
    }
}
