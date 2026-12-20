//! `Assess`: what moving some items of one directory to the Trash would take with it, and
//! what stands in the way. It only reads.
//!
//! It counts the items themselves and everything under them: directories, files, and what is
//! neither. The bytes are those of the files, as a listing shows them, so the figure is the
//! one the user sees in the panel. Beside it goes what the items take on this disk, as `du`
//! counts it (blocks of 512 bytes), which is less when files are kept in the cloud: such a
//! file has its size and takes no room here. A file with several names is counted once.
//! Links are not followed, and a directory on another disk, or one whose content is still in
//! the cloud, is counted but not read.
//!
//! What stands in the way is a forecast, made from what moving an item to the Trash takes:
//! leave to change the directory it is in, and for a directory also leave to change the
//! directory itself. The system has the last word when the items are moved.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, Kept, Line};
use crate::worker::access::{access_of, is_locked, user_id, STICKY};
use crate::worker::failure_from;
use crate::worker::items::{items_of, why_not_looked_at, Item, NeverTrashed};
use crate::worker::measure::in_the_cloud;
use crate::worker::progress::Reporter;

/// What has been counted.
#[derive(Default)]
struct Count {
    /// Directories.
    directories: u64,
    /// Regular files.
    files: u64,
    /// Links, sockets, devices: what is neither.
    others: u64,
    /// The bytes of the files, as their sizes say.
    bytes: u64,
    /// What all of them take on this disk.
    on_disk: u64,
    /// The files whose content is in the cloud, not on this disk.
    in_cloud: u64,
    /// Directories that were not read.
    unread: u64,
    /// The files with several names that were counted, by device and inode.
    linked: HashSet<(u64, u64)>,
}

impl Count {
    /// Adds one item.
    fn add(&mut self, metadata: &fs::Metadata) {
        if metadata.is_dir() {
            self.directories += 1;
        } else if metadata.is_file() {
            self.files += 1;
            let seen_before =
                metadata.nlink() > 1 && !self.linked.insert((metadata.dev(), metadata.ino()));
            if seen_before {
                return;
            }
            self.bytes += metadata.len();
            if in_the_cloud(metadata) {
                self.in_cloud += 1;
            }
        } else {
            self.others += 1;
        }
        self.on_disk += metadata.blocks() * 512;
    }

    /// How many items there are.
    fn items(&self) -> u64 {
        self.directories + self.files + self.others
    }
}

/// Assesses the items called `names` in `directory`, writing `Progress` lines and then one
/// `Assessment` line; one `Error` line instead when the names are not names of items or the
/// directory cannot be looked at. The exit code is not zero after an error, and when a line
/// cannot be written, which ends the counting.
pub fn assess(
    directory: &AbsolutePath,
    names: &[String],
    home: &AbsolutePath,
    output: &mut dyn Write,
) -> ExitCode {
    let items = match items_of(directory, names) {
        Ok(items) => items,
        Err(line) => return end_with_error(output, &line),
    };
    let of_directory = match fs::metadata(directory.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => {
            return end_with_error(output, &failure_from(&error, "read", directory));
        }
    };
    let never = NeverTrashed::in_directory(directory, home);
    let mut count = Count::default();
    let mut reporter = Reporter::new(output);
    // Each item with its own metadata, or with why it cannot be looked at.
    let mut looked_at = Vec::with_capacity(items.len());
    for item in &items {
        let metadata = fs::symlink_metadata(item.path.as_path());
        if let Ok(metadata) = &metadata {
            count.add(metadata);
            if metadata.is_dir() && !count_below(&item.path, metadata, &mut count, &mut reporter) {
                return ExitCode::FAILURE;
            }
        }
        looked_at.push((item, metadata));
    }
    let closed = why_closed(directory, &of_directory, &never);
    let kept = if closed.is_some() {
        // Nothing leaves the directory, so there is nothing to say about one item or another.
        Vec::new()
    } else {
        items_that_stay(&of_directory, &never, &looked_at)
    };
    let assessment = Line::Assessment {
        directories: count.directories,
        files: count.files,
        others: count.others,
        bytes: count.bytes,
        on_disk: count.on_disk,
        in_cloud: count.in_cloud,
        unread: count.unread,
        closed,
        kept,
    };
    match write_line(reporter.output, &assessment) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Writes an `Error` line; the exit code says that the operation failed.
fn end_with_error(output: &mut dyn Write, line: &Line) -> ExitCode {
    let _ = write_line(output, line);
    ExitCode::FAILURE
}

/// Counts everything under the directory `top`, whose metadata is `of_top`. `false` means
/// that a `Progress` line could not be written, and the counting stopped.
fn count_below(
    top: &AbsolutePath,
    of_top: &fs::Metadata,
    count: &mut Count,
    reporter: &mut Reporter,
) -> bool {
    if in_the_cloud(of_top) {
        count.unread += 1;
        return true;
    }
    let device = of_top.dev();
    let mut to_read: Vec<PathBuf> = vec![top.as_path().to_path_buf()];
    while let Some(directory) = to_read.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            count.unread += 1;
            continue;
        };
        for entry in entries.flatten() {
            // An entry's metadata is its own: a link is not followed.
            let Ok(metadata) = entry.metadata() else {
                count.others += 1;
                continue;
            };
            count.add(&metadata);
            if !metadata.is_dir() {
                continue;
            }
            if metadata.dev() != device || in_the_cloud(&metadata) {
                count.unread += 1;
            } else {
                to_read.push(entry.path());
            }
        }
        if !reporter.report(count.items(), count.bytes) {
            return false;
        }
    }
    true
}

/// Why nothing can be taken out of `directory`, when that is so.
fn why_closed(
    directory: &AbsolutePath,
    of_directory: &fs::Metadata,
    never: &NeverTrashed,
) -> Option<String> {
    if let Some(reason) = never.for_the_directory() {
        return Some(reason.to_string());
    }
    if is_locked(of_directory) {
        return Some("it is locked".to_string());
    }
    let access = access_of(&[directory.as_path()])?;
    let may_change = access.first().is_some_and(|access| access.may_change());
    (!may_change).then(|| {
        "you have no permission to change it, or it is on a disk that is read-only".to_string()
    })
}

/// The items that would stay where they are, each with the reason.
fn items_that_stay(
    of_directory: &fs::Metadata,
    never: &NeverTrashed,
    looked_at: &[(&Item, std::io::Result<fs::Metadata>)],
) -> Vec<Kept> {
    // Moving a directory changes the directory itself, so the user must be let to.
    let directories: Vec<&Path> = looked_at
        .iter()
        .filter(|(_, metadata)| metadata.as_ref().is_ok_and(|metadata| metadata.is_dir()))
        .map(|(item, _)| item.path.as_path())
        .collect();
    let mut access_of_directories = access_of(&directories).unwrap_or_default().into_iter();
    // In a directory with the sticky bit, only an item's owner takes it out.
    let owner_only = of_directory.mode() & STICKY != 0;
    let user = if owner_only { user_id() } else { None };
    let mut kept = Vec::new();
    for (item, metadata) in looked_at {
        let reason = match metadata {
            Err(error) => Some(why_not_looked_at(error)),
            Ok(metadata) => {
                let may_change_it = if metadata.is_dir() {
                    access_of_directories
                        .next()
                        .is_none_or(|access| access.write)
                } else {
                    true
                };
                let is_someone_elses = user.is_some_and(|user| {
                    user != 0 && user != metadata.uid() && user != of_directory.uid()
                });
                if let Some(reason) = never.for_item(item, metadata) {
                    Some(reason.to_string())
                } else if is_locked(metadata) {
                    Some("it is locked".to_string())
                } else if is_someone_elses {
                    Some("it is someone else's, and only its owner may remove it".to_string())
                } else if !may_change_it {
                    Some("you have no permission to change it".to_string())
                } else {
                    None
                }
            }
        };
        if let Some(reason) = reason {
            kept.push(Kept {
                name: item.name.clone(),
                reason,
            });
        }
    }
    kept
}
