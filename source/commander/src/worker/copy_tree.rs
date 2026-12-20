//! Copying one item with everything under it, for `Duplicate` and for a copy or a move to
//! another directory.
//!
//! A file is copied by the system's own call for that, which takes along what belongs to the
//! file besides its bytes (permissions, dates, extended attributes). On a disk that can, the
//! copy shares its bytes with the original until one of them changes, so it takes no time
//! and no room. A directory is made anew and filled, and gets the original's permissions
//! and date when it is full. A link is copied as a link to wherever it led; it is not
//! followed. What is neither (a socket, a device, a pipe) cannot be copied, and neither can
//! a directory on another disk or one whose content is still in the cloud: a copy with holes
//! in it would look whole.
//!
//! The caller makes the copy under a name that says it is unfinished (`PARTIAL_ENDING`) and
//! gives it its name when everything is copied, so that a copy that is there is whole.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line};
use crate::worker::measure::in_the_cloud;
use crate::worker::progress::Reporter;
use crate::worker::{failure_from, reason_of};

/// What the name of a copy ends with while it is being made.
pub const PARTIAL_ENDING: &str = ".partial";
/// The mode of a directory of the copy while it is filled: its owner's alone, and open to
/// the owner, whatever the original's mode is. The original's mode is given at the end.
const MODE_WHILE_FILLED: u32 = 0o700;
/// A file of this size or more is watched while it is copied to another disk, so that the
/// `Progress` lines move during it.
const WATCHED_FROM: u64 = 8 * 1024 * 1024;
/// How often the size of a watched copy is read.
const WATCH_EVERY: Duration = Duration::from_millis(100);

/// Why the copying ended before it was done.
pub enum Ended {
    /// A disk call failed for the item at `path`.
    Failed {
        path: PathBuf,
        error: std::io::Error,
    },
    /// The item at `path` cannot be copied, and `reason` says why.
    NotCopied { path: PathBuf, reason: &'static str },
    /// A `Progress` line could not be written: nobody reads the lines any more.
    NobodyReads,
}

impl Ended {
    /// The `Error` line for it: "cannot copy PATH: REASON". `None` when nobody reads the
    /// lines, so that there is nobody to tell.
    pub fn into_line(self) -> Option<Line> {
        match self {
            Ended::NobodyReads => None,
            Ended::Failed { path, error } => Some(match AbsolutePath::from_resolved(&path) {
                Some(path) => failure_from(&error, "copy", &path),
                None => not_copied(&path, &reason_of(&error)),
            }),
            Ended::NotCopied { path, reason } => Some(not_copied(&path, reason)),
        }
    }
}

/// An `Ended::Failed` for a disk call on `path`, for `map_err`.
pub fn failed_at(path: &Path) -> impl FnOnce(std::io::Error) -> Ended + '_ {
    move |error| Ended::Failed {
        path: path.to_path_buf(),
        error,
    }
}

/// The `Error` line for an item that cannot be copied.
fn not_copied(path: &Path, reason: &str) -> Line {
    let message = format!("cannot copy {}: {reason}", path.display());
    Line::error(FailureKind::Other, message)
}

/// What a directory of the copy is given when it is full.
struct OwedToDirectory {
    /// The directory of the copy.
    directory: PathBuf,
    /// The permissions of the original.
    permissions: fs::Permissions,
    /// When the original was last changed, where the disk tells.
    modified: Option<SystemTime>,
}

/// The copying as it goes on: what was copied so far, and what is still owed.
pub struct TreeCopy<'output> {
    /// Writes the `Progress` lines.
    pub reporter: Reporter<'output>,
    /// The disk the originals are on. A directory on another one is not copied.
    source_device: u64,
    /// Whether large files are watched while they are copied (`WATCHED_FROM`).
    watch_large_files: bool,
    /// How many items were copied.
    pub items: u64,
    /// The bytes of the files among them.
    pub bytes: u64,
    /// The directories of the copy and what they are to get, in the order they were made: a
    /// directory before those in it.
    owed: Vec<OwedToDirectory>,
}

impl<'output> TreeCopy<'output> {
    /// A copying of items on the disk `source_device`, which reports to `output`. With
    /// `watch_large_files` the lines move while a large file is copied; that is for a copy
    /// to another disk, where a file takes as long as its bytes take to write.
    pub fn new(
        output: &'output mut dyn Write,
        source_device: u64,
        watch_large_files: bool,
    ) -> TreeCopy<'output> {
        TreeCopy {
            reporter: Reporter::new(output),
            source_device,
            watch_large_files,
            items: 0,
            bytes: 0,
            owed: Vec::new(),
        }
    }

    /// Counts one more item as done, and writes a `Progress` line when it is time for one.
    pub fn one_more_item(&mut self) -> Result<(), Ended> {
        self.items += 1;
        if self.reporter.report(self.items, self.bytes) {
            Ok(())
        } else {
            Err(Ended::NobodyReads)
        }
    }

    /// Copies the item at `from`, whose own metadata is `of_item`, to `to`, where nothing is.
    /// The directories it makes are open to their owner only until `finish_directories`.
    pub fn copy_item(
        &mut self,
        from: &Path,
        to: &Path,
        of_item: &fs::Metadata,
    ) -> Result<(), Ended> {
        let kind = of_item.file_type();
        if kind.is_symlink() {
            let leads_to = fs::read_link(from).map_err(failed_at(from))?;
            symlink(leads_to, to).map_err(failed_at(to))?;
        } else if kind.is_file() {
            self.copy_file(from, to, of_item)?;
        } else if kind.is_dir() {
            self.copy_directory(from, to, of_item)?;
        } else {
            return Err(Ended::NotCopied {
                path: from.to_path_buf(),
                reason: "it is neither a file, a directory nor a link",
            });
        }
        self.one_more_item()
    }

    /// Copies the file at `from` to `to`, and makes sure that the copy has all the bytes and
    /// the date of the original.
    fn copy_file(&mut self, from: &Path, to: &Path, of_file: &fs::Metadata) -> Result<(), Ended> {
        let copied = if self.watch_large_files && of_file.len() >= WATCHED_FROM {
            self.copy_watched(from, to)?
        } else {
            fs::copy(from, to).map_err(failed_at(from))?
        };
        if copied != of_file.len() {
            return Err(Ended::NotCopied {
                path: from.to_path_buf(),
                reason: "it changed while it was copied",
            });
        }
        self.bytes += copied;
        // The system's call keeps the date on some systems and not on others.
        if let Ok(modified) = of_file.modified() {
            let of_copy = fs::metadata(to).and_then(|metadata| metadata.modified());
            if of_copy.ok() != Some(modified) {
                give_date(to, modified).map_err(failed_at(to))?;
            }
        }
        Ok(())
    }

    /// Copies a large file on a thread of its own, and meanwhile reads how far the copy has
    /// grown and reports it. Answers with how many bytes were copied.
    fn copy_watched(&mut self, from: &Path, to: &Path) -> Result<u64, Ended> {
        let (items, bytes_before) = (self.items, self.bytes);
        let reporter = &mut self.reporter;
        let (outcome, somebody_reads) = std::thread::scope(|scope| {
            let copying = scope.spawn(|| fs::copy(from, to));
            let mut somebody_reads = true;
            while !copying.is_finished() {
                std::thread::sleep(WATCH_EVERY);
                let so_far = fs::metadata(to).map_or(0, |metadata| metadata.len());
                // Once nobody reads, the file is still copied to its end: the system's call
                // cannot be stopped halfway, and the worker is killed if it matters.
                somebody_reads = somebody_reads && reporter.report(items, bytes_before + so_far);
            }
            (copying.join(), somebody_reads)
        });
        if !somebody_reads {
            return Err(Ended::NobodyReads);
        }
        match outcome {
            Ok(copied) => copied.map_err(failed_at(from)),
            Err(_) => Err(Ended::NotCopied {
                path: from.to_path_buf(),
                reason: "the copying broke off",
            }),
        }
    }

    /// Makes the directory `to` and copies into it everything in the directory `from`.
    fn copy_directory(
        &mut self,
        from: &Path,
        to: &Path,
        of_directory: &fs::Metadata,
    ) -> Result<(), Ended> {
        let why_not = if of_directory.dev() != self.source_device {
            Some("it is on another disk")
        } else if in_the_cloud(of_directory) {
            Some("its content is still in the cloud")
        } else {
            None
        };
        if let Some(reason) = why_not {
            return Err(Ended::NotCopied {
                path: from.to_path_buf(),
                reason,
            });
        }
        fs::DirBuilder::new()
            .mode(MODE_WHILE_FILLED)
            .create(to)
            .map_err(failed_at(to))?;
        self.owed.push(OwedToDirectory {
            directory: to.to_path_buf(),
            permissions: of_directory.permissions(),
            modified: of_directory.modified().ok(),
        });
        for entry in fs::read_dir(from).map_err(failed_at(from))? {
            let entry = entry.map_err(failed_at(from))?;
            let inside = entry.path();
            // An entry's metadata is its own: a link is not followed.
            let of_inside = entry.metadata().map_err(failed_at(&inside))?;
            self.copy_item(&inside, &to.join(entry.file_name()), &of_inside)?;
        }
        Ok(())
    }

    /// Gives the directories that were made the dates and the permissions of the originals,
    /// those inside before the one they are in: a directory is full by then, so its date
    /// stays, and one that nobody may enter does not lock out its own.
    pub fn finish_directories(&mut self) -> Result<(), Ended> {
        for owed in self.owed.iter().rev() {
            if let Some(modified) = owed.modified {
                give_date(&owed.directory, modified).map_err(failed_at(&owed.directory))?;
            }
            fs::set_permissions(&owed.directory, owed.permissions.clone())
                .map_err(failed_at(&owed.directory))?;
        }
        self.owed.clear();
        Ok(())
    }

    /// Removes the unfinished copy at `partial`, as far as it goes. The directories that
    /// were made since the last `finish_directories` are opened to their owner first, the
    /// one they are in before those in it, so that nothing in them is in the way.
    pub fn remove_unfinished(&mut self, partial: &Path) {
        for owed in self.owed.drain(..) {
            let open = fs::Permissions::from_mode(MODE_WHILE_FILLED);
            let _ = fs::set_permissions(&owed.directory, open);
        }
        let Ok(metadata) = fs::symlink_metadata(partial) else {
            return;
        };
        let _ = if metadata.is_dir() {
            fs::remove_dir_all(partial)
        } else {
            fs::remove_file(partial)
        };
    }
}

/// Sets when the item at `path` was last changed. It takes owning the item, not leave to
/// write to it, so a file that is read-only gets its date too.
fn give_date(path: &Path, modified: SystemTime) -> std::io::Result<()> {
    fs::File::open(path)?.set_modified(modified)
}
