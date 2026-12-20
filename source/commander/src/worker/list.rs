//! Listing a directory.

use std::fs::{self, DirEntry, Metadata};
use std::os::unix::fs::MetadataExt;
use std::time::UNIX_EPOCH;

use crate::path::AbsolutePath;
use crate::protocol::{Entry, EntryKind, Line, LinkTimes};
use crate::worker::failure_from;

/// Everything in `directory`, hidden files included: directories first, then the rest,
/// each in name order without regard to case.
pub fn list(directory: &AbsolutePath) -> Line {
    let reader = match fs::read_dir(directory.as_path()) {
        Ok(reader) => reader,
        Err(error) => return failure_from(&error, "open", directory),
    };
    let mut entries = Vec::new();
    for item in reader {
        match item {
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
    }
}

/// One row. A link reports what it points at, and its own times beside; a link that points
/// at nothing reports itself, as `broken`. An item that vanished while the directory was
/// read has no size and no time.
fn entry_of(item: &DirEntry) -> Entry {
    let mut entry = Entry {
        name: item.file_name().to_string_lossy().into_owned(),
        kind: EntryKind::Other,
        size: None,
        mtime: None,
        created: None,
        link: None,
        link_times: None,
        broken: false,
    };
    let path = item.path();
    let is_link = item
        .file_type()
        .map(|kind| kind.is_symlink())
        .unwrap_or(false);
    if is_link {
        entry.link = fs::read_link(&path)
            .ok()
            .map(|target| target.to_string_lossy().into_owned());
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
    }
    entry
}

/// The modification time as seconds since 1970, with the fraction.
fn seconds_since_1970(metadata: &Metadata) -> f64 {
    metadata.mtime() as f64 + metadata.mtime_nsec() as f64 / 1e9
}

/// When the item was made, as seconds since 1970 with the fraction: negative for a time
/// before then, and `None` where the system or the disk does not keep the time.
fn created_since_1970(metadata: &Metadata) -> Option<f64> {
    let created = metadata.created().ok()?;
    Some(match created.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    })
}
