//! `Duplicate`: a copy of one item of a directory, beside it, under another name.
//!
//! The copy is whole or it is not there. It is made under the new name with `.partial` added,
//! and gets the new name when everything is copied. When something cannot be copied, what was
//! made is removed again and the error says what it was. A worker that is killed while it
//! copies leaves the unfinished copy behind, under the name that says so.
//!
//! A file is copied by the system's own call for that; on a disk that can, the copy shares
//! its bytes with the original until one of them changes, so it takes no time and no room. A
//! directory is copied with everything under it. A link is copied as a link to wherever it
//! led; it is not followed. What is neither (a socket, a device, a pipe) cannot be copied,
//! and neither can a directory on another disk or one whose content is still in the cloud: a
//! copy with holes in it would look whole.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{symlink, DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Line};
use crate::worker::measure::in_the_cloud;
use crate::worker::{failure_from, reason_of};

/// How often a `Progress` line goes out.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
/// What the name of a copy ends with while it is being made.
const PARTIAL_ENDING: &str = ".partial";
/// The mode of a directory of the copy while it is filled: its owner's alone, and open to
/// the owner, whatever the original's mode is. The original's mode is given at the end.
const MODE_WHILE_FILLED: u32 = 0o700;

/// Why the copying ended before it was done.
enum Ended {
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

/// An `Ended::Failed` for a disk call on `path`, for `map_err`.
fn failed_at(path: &Path) -> impl FnOnce(std::io::Error) -> Ended + '_ {
    move |error| Ended::Failed {
        path: path.to_path_buf(),
        error,
    }
}

/// The copying as it goes on: what was copied so far, and what is still owed.
struct Copying<'output> {
    /// Where the `Progress` lines go.
    output: &'output mut dyn Write,
    /// When the last one went out.
    last_report: Instant,
    /// The disk the copy is made on. A directory on another one is not copied.
    device: u64,
    /// How many items were copied.
    items: u64,
    /// The bytes of the files among them.
    bytes: u64,
    /// The directories of the copy and the modes they are to get, in the order they were
    /// made: a directory before those in it.
    modes_owed: Vec<(PathBuf, fs::Permissions)>,
}

impl Copying<'_> {
    /// Counts one copied item, and writes a `Progress` line when it is time for one.
    fn copied_one(&mut self) -> Result<(), Ended> {
        self.items += 1;
        if self.last_report.elapsed() < PROGRESS_EVERY {
            return Ok(());
        }
        self.last_report = Instant::now();
        let progress = Line::Progress {
            items: self.items,
            bytes: self.bytes,
        };
        write_line(self.output, &progress).map_err(|_| Ended::NobodyReads)
    }

    /// Copies the item at `from`, whose own metadata is `of_item`, to `to`, where nothing is.
    fn copy_item(&mut self, from: &Path, to: &Path, of_item: &fs::Metadata) -> Result<(), Ended> {
        let kind = of_item.file_type();
        if kind.is_symlink() {
            let leads_to = fs::read_link(from).map_err(failed_at(from))?;
            symlink(leads_to, to).map_err(failed_at(to))?;
        } else if kind.is_file() {
            fs::copy(from, to).map_err(failed_at(from))?;
            self.bytes += of_item.len();
        } else if kind.is_dir() {
            self.copy_directory(from, to, of_item)?;
        } else {
            return Err(Ended::NotCopied {
                path: from.to_path_buf(),
                reason: "it is neither a file, a directory nor a link",
            });
        }
        self.copied_one()
    }

    /// Makes the directory `to` and copies into it everything in the directory `from`.
    fn copy_directory(
        &mut self,
        from: &Path,
        to: &Path,
        of_directory: &fs::Metadata,
    ) -> Result<(), Ended> {
        let why_not = if of_directory.dev() != self.device {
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
        self.modes_owed
            .push((to.to_path_buf(), of_directory.permissions()));
        for entry in fs::read_dir(from).map_err(failed_at(from))? {
            let entry = entry.map_err(failed_at(from))?;
            let inside = entry.path();
            // An entry's metadata is its own: a link is not followed.
            let of_inside = entry.metadata().map_err(failed_at(&inside))?;
            self.copy_item(&inside, &to.join(entry.file_name()), &of_inside)?;
        }
        Ok(())
    }

    /// Gives the directories of the copy the modes of the originals, those inside before the
    /// one they are in, so that a directory nobody may enter does not lock out its own.
    fn give_modes(&self) -> Result<(), Ended> {
        for (directory, mode) in self.modes_owed.iter().rev() {
            fs::set_permissions(directory, mode.clone()).map_err(failed_at(directory))?;
        }
        Ok(())
    }

    /// Opens the directories of the copy to their owner again, the one they are in before
    /// those in it, so that a copy that already has its modes can be removed.
    fn open_directories_again(&self) {
        for (directory, _) in &self.modes_owed {
            let _ = fs::set_permissions(directory, fs::Permissions::from_mode(MODE_WHILE_FILLED));
        }
    }
}

/// Copies the item called `name` in `directory` to `new_name` there, writing `Progress` lines
/// and then one `Duplicated` line with where the copy is. One `Error` line instead when a
/// name is not one name of an item, the item is not there, the new name or the name of the
/// unfinished copy is taken, or something cannot be copied; then nothing of the copy is left.
///
/// Whether the new name is free is looked at before the copying and again just before the
/// copy gets it. The standard library has no call that gives a name only when it is free, so
/// an item that appears under the name in the moment after the second look would be replaced.
pub fn duplicate(
    directory: &AbsolutePath,
    name: &str,
    new_name: &str,
    output: &mut dyn Write,
) -> ExitCode {
    let partial_name = format!("{new_name}{PARTIAL_ENDING}");
    let (Some(from), Some(to), Some(partial)) = (
        directory.child(name),
        directory.child(new_name),
        directory.child(&partial_name),
    ) else {
        let not_a_name = if directory.child(name).is_none() {
            name
        } else {
            new_name
        };
        let message = format!("not a name an item can have: {not_a_name:?}");
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    };
    if name == new_name {
        let message = format!("{name} is the name of the item itself");
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }
    // A link is copied itself, so its own metadata is read, not that of what it leads to.
    let of_item = match fs::symlink_metadata(from.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => return end_with_error(output, &failure_from(&error, "copy", &from)),
    };
    let of_directory = match fs::metadata(directory.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => return end_with_error(output, &failure_from(&error, "read", directory)),
    };
    if fs::symlink_metadata(to.as_path()).is_ok() {
        return end_with_error(output, &name_is_taken(new_name, directory));
    }
    if fs::symlink_metadata(partial.as_path()).is_ok() {
        let message = format!(
            "an unfinished copy is in the way, delete it first: {}",
            partial.as_str()
        );
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }

    let mut copying = Copying {
        output,
        last_report: Instant::now(),
        device: of_directory.dev(),
        items: 0,
        bytes: 0,
        modes_owed: Vec::new(),
    };
    let outcome = copying
        .copy_item(from.as_path(), partial.as_path(), &of_item)
        .and_then(|()| copying.give_modes())
        .and_then(|()| give_the_name(&partial, &to));
    let line = match outcome {
        Ok(()) => Line::Duplicated { path: to },
        Err(ended) => {
            copying.open_directories_again();
            remove_what_was_made(partial.as_path());
            match ended {
                Ended::NobodyReads => return ExitCode::FAILURE,
                Ended::Failed { path, error } => match AbsolutePath::from_resolved(&path) {
                    Some(path) => failure_from(&error, "copy", &path),
                    None => not_copied(&path, &reason_of(&error)),
                },
                Ended::NotCopied { path, reason } => not_copied(&path, reason),
            }
        }
    };
    match (write_line(copying.output, &line), &line) {
        (Ok(()), Line::Duplicated { .. }) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Gives the finished copy at `partial` its name, `to`, unless an item took that name while
/// the copying went on.
fn give_the_name(partial: &AbsolutePath, to: &AbsolutePath) -> Result<(), Ended> {
    if fs::symlink_metadata(to.as_path()).is_ok() {
        return Err(Ended::NotCopied {
            path: to.as_path().to_path_buf(),
            reason: "an item took that name while the copy was made",
        });
    }
    fs::rename(partial.as_path(), to.as_path()).map_err(failed_at(to.as_path()))
}

/// The `Error` line for a new name that an item has.
fn name_is_taken(new_name: &str, directory: &AbsolutePath) -> Line {
    let message = format!(
        "there is already an item called {new_name} in {}",
        directory.as_str()
    );
    Line::error(FailureKind::Other, message)
}

/// The `Error` line for an item that cannot be copied.
fn not_copied(path: &Path, reason: &str) -> Line {
    let message = format!("cannot copy {}: {reason}", path.display());
    Line::error(FailureKind::Other, message)
}

/// Removes the unfinished copy at `partial`, as far as it goes. Its directories are open to
/// their owner, so nothing in it is in the way of that.
fn remove_what_was_made(partial: &Path) {
    let Ok(metadata) = fs::symlink_metadata(partial) else {
        return;
    };
    let _ = if metadata.is_dir() {
        fs::remove_dir_all(partial)
    } else {
        fs::remove_file(partial)
    };
}

/// Writes an `Error` line; the exit code says that the operation failed.
fn end_with_error(output: &mut dyn Write, line: &Line) -> ExitCode {
    let _ = write_line(output, line);
    ExitCode::FAILURE
}
