//! Listing a directory.

use std::fs::{self, DirEntry, Metadata};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use crate::path::AbsolutePath;
use crate::protocol::{Entry, EntryKind, Line, LinkTimes, SpecialKind};
use crate::worker::desktop::Desktop;
use crate::worker::failure_from;

/// Everything in `directory`, hidden files included: directories first, then the rest,
/// each in name order without regard to case. What is there only because the directory is
/// being read is left out (`is_the_reading_itself`).
pub fn list(directory: &AbsolutePath) -> Line {
    let reader = match fs::read_dir(directory.as_path()) {
        Ok(reader) => reader,
        Err(error) => return failure_from(&error, "open", directory),
    };
    let of_directory = fs::metadata(directory.as_path()).ok();
    let mut entries = Vec::new();
    for item in reader {
        match item {
            Ok(item) if is_the_reading_itself(&item, of_directory.as_ref()) => {}
            Ok(item) => entries.push(entry_of(&item)),
            Err(error) => return failure_from(&error, "open", directory),
        }
    }
    entries.sort_by_cached_key(|entry| {
        (
            entry.kind != EntryKind::Dir,
            entry.name.to_lowercase(),
            entry.name.clone(),
        )
    });
    Line::Listing {
        path: directory.clone(),
        parent: directory.parent(),
        entries,
        writable: may_be_changed(directory),
    }
}

/// Whether this worker may change `directory`: add an item to it, take one out of it, give
/// one another name. `None` when the system could not be asked.
///
/// The system is asked, with `test -w`, and nothing is tried: the answer counts the
/// permission letters for the user the worker runs as, the access control list, and a disk
/// that takes no writing. The letters alone would miss the last two. It does not say that
/// every change will go well: in a directory where only the owner of an item may remove it,
/// as in `/tmp`, the answer is yes, and removing the item of another user is still refused.
fn may_be_changed(directory: &AbsolutePath) -> Option<bool> {
    let program = match Desktop::of_this_build() {
        Desktop::MacOs => "/bin/test",
        Desktop::Other => "test",
        Desktop::Windows => return None,
    };
    let status = Command::new(program)
        .arg("-w")
        .arg(directory.as_path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    // 0 is yes and 1 is no; anything else is the program failing.
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

/// Whether `item` is there only because its directory is being read.
///
/// `/dev/fd` holds no items of a disk: it shows the files that the program looking at it
/// has open, each under its number. To read the directory this worker has to open it, and
/// that open directory is then one of the files the worker has open, so it shows up in its
/// own listing, as a directory with the next free number for a name. When the listing is
/// done it is closed, and the name means nothing to the next worker: asked about the item,
/// the system answers "Bad file descriptor". An item that cannot be asked about afterwards
/// is no item to show.
///
/// It is told by what it is and not by where: an item that is no link and is the very
/// directory being listed, the same file on the same device. No directory of a disk holds
/// itself under a name; `.` does, and the listing has no `.`.
fn is_the_reading_itself(item: &DirEntry, of_directory: Option<&Metadata>) -> bool {
    let Some(of_directory) = of_directory else {
        return false;
    };
    // The kind comes with the name on most disks, so only directories cost a look.
    if !item.file_type().is_ok_and(|kind| kind.is_dir()) {
        return false;
    }
    fs::symlink_metadata(item.path()).is_ok_and(|of_item| {
        of_item.is_dir()
            && of_item.dev() == of_directory.dev()
            && of_item.ino() == of_directory.ino()
    })
}

/// The absolute path of what the link at `link` points at; `target` is where it points as
/// the link has it written. Every link on the way is followed, as the system follows them,
/// so the answer is where the item really is.
///
/// When nothing is there the answer is the path where it would be. It is found by going the
/// way the link has written, name by name, from the directory the link is in: the part of
/// the way that is there is followed as the system would follow it, so `..` after a link
/// goes up from where that link leads, and the names from the first one that is missing are
/// added as they are written.
fn where_it_leads(link: &Path, target: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(link) {
        return real;
    }
    let directory = link.parent().unwrap_or(Path::new("/"));
    let mut at = fs::canonicalize(directory).unwrap_or_else(|_| directory.to_path_buf());
    for component in target.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => at = PathBuf::from("/"),
            Component::CurDir => {}
            Component::ParentDir => {
                at.pop();
            }
            Component::Normal(name) => {
                at.push(name);
                if let Ok(real) = fs::canonicalize(&at) {
                    at = real;
                }
            }
        }
    }
    at
}

/// One row. A link reports what it points at, and its own times beside; a link that points
/// at nothing reports itself, as `broken`. An item that vanished while the directory was
/// read has no size and no time.
fn entry_of(item: &DirEntry) -> Entry {
    let mut entry = Entry {
        name: item.file_name().to_string_lossy().into_owned(),
        kind: EntryKind::Other,
        special: None,
        size: None,
        mtime: None,
        created: None,
        link: None,
        link_path: None,
        link_times: None,
        broken: false,
    };
    let path = item.path();
    let is_link = item
        .file_type()
        .map(|kind| kind.is_symlink())
        .unwrap_or(false);
    if is_link {
        let target = fs::read_link(&path).ok();
        entry.link_path = target
            .as_deref()
            .map(|target| where_it_leads(&path, target).to_string_lossy().into_owned());
        entry.link = target.map(|target| target.to_string_lossy().into_owned());
        entry.link_times = fs::symlink_metadata(&path).ok().map(|of_link| LinkTimes {
            mtime: seconds_since_1970(&of_link),
            created: created_since_1970(&of_link),
        });
    }
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(_) => {
            entry.broken = entry.link.is_some();
            match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => return entry,
            }
        }
    };
    entry.mtime = Some(seconds_since_1970(&metadata));
    entry.created = created_since_1970(&metadata);
    if metadata.is_dir() {
        entry.kind = EntryKind::Dir;
    } else if metadata.is_file() {
        entry.kind = EntryKind::File;
        entry.size = Some(metadata.len());
    } else {
        entry.special = special_kind_of(&metadata);
    }
    entry
}

/// Which special kind an item is that is neither a directory nor a regular file; `None`
/// for a link that points at nothing, and for a kind this list does not have.
fn special_kind_of(metadata: &Metadata) -> Option<SpecialKind> {
    let kind = metadata.file_type();
    if kind.is_char_device() {
        Some(SpecialKind::CharacterDevice)
    } else if kind.is_block_device() {
        Some(SpecialKind::BlockDevice)
    } else if kind.is_fifo() {
        Some(SpecialKind::Pipe)
    } else if kind.is_socket() {
        Some(SpecialKind::Socket)
    } else {
        None
    }
}

/// The modification time as seconds since 1970, with the fraction.
fn seconds_since_1970(metadata: &Metadata) -> f64 {
    metadata.mtime() as f64 + metadata.mtime_nsec() as f64 / 1e9
}

/// When the item was made, as seconds since 1970 with the fraction: negative for a time
/// before then, and `None` where the system or the disk does not keep the time. A disk that
/// keeps none may answer with the very start of 1970 instead of refusing, as `/dev` does;
/// that is no time either.
fn created_since_1970(metadata: &Metadata) -> Option<f64> {
    let created = metadata.created().ok()?;
    if created == UNIX_EPOCH {
        return None;
    }
    Some(match created.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    })
}
