//! `Save`: a text written as the whole content of a file. It changes the disk.
//!
//! A save can be written in two ways, and each loses something the other keeps.
//!
//! **Swapped in.** The text is written to a new file beside the old one, and the new file is
//! then given the old one's name in one step of the disk. The file is never half written: a
//! crash or a full disk leaves the old content. But it is another file afterwards, so this
//! way is taken only when the new file can stand in for the old one in everything else.
//!
//! **In place.** The text is written into the file itself. It stays the same file, with all
//! it has; a crash or a full disk in the middle of the write can leave it cut short or mixed.
//!
//! The swap is tried first, and the save is written in place when the swap would lose
//! something or cannot be done:
//!
//! - the path is a link: the swap would put a file where the link is;
//! - the file has other names (hard links): they would keep the old content;
//! - the file has something a copy does not carry over: an access control list on macOS,
//!   and an access control list or extended attributes elsewhere, also when the system
//!   cannot be asked about them;
//! - the new file cannot be made beside the old one, or does not come out with the old
//!   one's owner, group, permissions and date of creation;
//! - the disk refuses to put it in the old one's place.
//!
//! The new file starts as a copy of the old one made by the standard library, which on
//! macOS is a clone that has the old one's permissions, flags, extended attributes and
//! dates, and elsewhere a file with its permission bits.
//!
//! A save that says which version of the file it expects is refused when the file is another
//! version by now, so that what somebody else wrote meanwhile is not written over unseen.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{ErrorKind, Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, FileVersion, Line, Written, MAX_EDITED};
use crate::worker::desktop::Desktop;
use crate::worker::failure_from;
use crate::worker::permissions::list_and_attributes;
use crate::worker::read_text::{not_a_regular_file, version_of};

/// The longest name an item can have on the disks of macOS and Linux, in bytes.
const LONGEST_NAME: usize = 255;

/// Writes `text` as the content of `file`: `Saved` with the file's new version and the way
/// it was written, or an `Error`. With `expected`, the file must be that version still; an
/// `Error` of the kind `ChangedMeanwhile` says that it is not. Without it, whatever is there
/// is written over, and a file that is gone is made again.
pub fn save(file: &AbsolutePath, text: &str, expected: Option<FileVersion>) -> Line {
    if let Some(refusal) = refusal_of_the_text(file, text) {
        return refusal;
    }
    let of_path = match fs::symlink_metadata(file.as_path()) {
        Ok(of_path) => of_path,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return match expected {
                Some(_) => changed_meanwhile(file, "it is not there any more"),
                None => make_anew(file, text),
            };
        }
        Err(error) => return failure_from(&error, "write", file),
    };
    // What is written to: for a link, the file it points at.
    let metadata = match fs::metadata(file.as_path()) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return not_a_regular_file(file),
        Err(error) => return failure_from(&error, "write", file),
    };
    if expected.is_some_and(|expected| expected != version_of(&metadata)) {
        return changed_meanwhile(file, "it was changed on the disk after it was opened");
    }
    // Opening the file for writing asks the system whether it may be written to, with all
    // that decides it: the permissions, an access control list, a flag, a disk that is
    // read-only. Nothing is written yet, and nothing is made beside a file that may not be.
    let mut opened = match OpenOptions::new().write(true).open(file.as_path()) {
        Ok(opened) => opened,
        Err(error) => return failure_from(&error, "write", file),
    };

    let may_be_swapped = !of_path.file_type().is_symlink()
        && metadata.nlink() == 1
        && a_copy_carries_everything(&metadata, file);
    if may_be_swapped {
        match swap_in(file, text, &metadata, expected) {
            Swap::Done(version) => {
                return Line::Saved {
                    path: file.clone(),
                    version,
                    written: Written::SwappedIn,
                }
            }
            Swap::Failed(line) => return line,
            Swap::NotPossible => {}
        }
    }
    match write_in_place(&mut opened, text) {
        Ok(version) => Line::Saved {
            path: file.clone(),
            version,
            written: Written::InPlace,
        },
        Err(error) => failure_from(&error, "write", file),
    }
}

/// Why `text` is not saved to `file` whatever is on the disk, if it is not: only what can be
/// opened for editing again is written.
fn refusal_of_the_text(file: &AbsolutePath, text: &str) -> Option<Line> {
    if text.len() as u64 > MAX_EDITED {
        let message = format!(
            "the text for {} is {} bytes, and more than {MAX_EDITED} are not saved here",
            file.as_str(),
            text.len()
        );
        return Some(Line::error(FailureKind::Other, message));
    }
    if text.contains('\0') {
        let message = format!(
            "the text for {} has a zero byte in it, and is not saved",
            file.as_str()
        );
        return Some(Line::error(FailureKind::Other, message));
    }
    None
}

/// The `Error` line of a save that expected another version of `file` than is there.
fn changed_meanwhile(file: &AbsolutePath, what_happened: &str) -> Line {
    Line::error(
        FailureKind::ChangedMeanwhile,
        format!("{} is not saved: {what_happened}", file.as_str()),
    )
}

/// Makes `file`, which is not there, with `text` in it. It is made only when its name is
/// free, so an item that appears in the same moment is not written over.
fn make_anew(file: &AbsolutePath, text: &str) -> Line {
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file.as_path())
        .and_then(|mut made| {
            made.write_all(text.as_bytes())?;
            made.sync_all()?;
            made.metadata()
        });
    match written {
        Ok(metadata) => Line::Saved {
            path: file.clone(),
            version: version_of(&metadata),
            written: Written::InPlace,
        },
        Err(error) => failure_from(&error, "write", file),
    }
}

/// Whether a copy of the file made by the standard library has everything the file has
/// beside its content, as far as the worker can find out. `metadata` is the file's.
fn a_copy_carries_everything(metadata: &Metadata, file: &AbsolutePath) -> bool {
    let (access_control, extended_attributes) = list_and_attributes(metadata, file);
    // Only a list that was read and is empty counts as none: what could not be asked about
    // may be there.
    let has_none = |found: Option<Vec<String>>| found.is_some_and(|entries| entries.is_empty());
    match Desktop::of_this_build() {
        // The copy is a clone there: it has the attributes, but not the list.
        Desktop::MacOs => has_none(access_control),
        // Elsewhere the copy has the permission bits and nothing more.
        Desktop::Other | Desktop::Windows => {
            has_none(access_control) && has_none(extended_attributes)
        }
    }
}

/// How an attempt to swap a new file in ended.
enum Swap {
    /// The new file has the name; this is its version.
    Done(FileVersion),
    /// The swap cannot be done, or would lose something; nothing was changed, and the save
    /// can be written in place.
    NotPossible,
    /// The save failed, and the file is as it was; the line says why.
    Failed(Line),
}

/// Writes `text` to a new file beside `file` and gives it the name of `file`, whose
/// `metadata` this is. The new file is removed again whenever it does not get the name.
fn swap_in(
    file: &AbsolutePath,
    text: &str,
    metadata: &Metadata,
    expected: Option<FileVersion>,
) -> Swap {
    let Some(new_file) = path_of_the_new_file(file) else {
        return Swap::NotPossible;
    };
    // A copy onto a name that is taken would write over what has it.
    if fs::symlink_metadata(new_file.as_path()).is_ok() {
        return Swap::NotPossible;
    }
    match fs::copy(file.as_path(), new_file.as_path()) {
        Ok(_) => {}
        // Nothing may be added to the directory: the file itself can still be written to.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return Swap::NotPossible,
        Err(error) => {
            let _ = fs::remove_file(new_file.as_path());
            return Swap::Failed(failure_from(&error, "write", file));
        }
    }
    let give_up = |outcome: Swap| {
        let _ = fs::remove_file(new_file.as_path());
        outcome
    };

    match fs::metadata(new_file.as_path()) {
        Ok(of_new) if stands_in_for(&of_new, metadata) => {}
        _ => return give_up(Swap::NotPossible),
    }
    let written = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(new_file.as_path())
        .and_then(|mut new| {
            new.write_all(text.as_bytes())?;
            // The text is on the disk before the new file gets the name.
            new.sync_all()
        });
    if let Err(error) = written {
        return give_up(Swap::Failed(failure_from(&error, "write", file)));
    }

    // The last look before the old file goes: it must still be the version that is expected.
    if let Some(expected) = expected {
        let still_expected = fs::symlink_metadata(file.as_path())
            .is_ok_and(|now| now.is_file() && version_of(&now) == expected);
        if !still_expected {
            let line = changed_meanwhile(file, "it was changed on the disk after it was opened");
            return give_up(Swap::Failed(line));
        }
    }
    match fs::rename(new_file.as_path(), file.as_path()) {
        Ok(()) => {}
        // The directory or the file does not let the file be taken out of its place.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            return give_up(Swap::NotPossible)
        }
        Err(error) => return give_up(Swap::Failed(failure_from(&error, "write", file))),
    }
    // The new name is on the disk too once the directory is; a disk that cannot be told to
    // write a directory out keeps it all the same.
    if let Some(directory) = file.parent() {
        let _ = File::open(directory.as_path()).and_then(|directory| directory.sync_all());
    }
    match fs::metadata(file.as_path()) {
        Ok(of_saved) => Swap::Done(version_of(&of_saved)),
        Err(error) => Swap::Failed(failure_from(&error, "write", file)),
    }
}

/// Where the new file of a swap is written: beside `file`, hidden, under a name that says
/// what it is and that no other save has. `None` when that name would be too long.
fn path_of_the_new_file(file: &AbsolutePath) -> Option<AbsolutePath> {
    let name = file.file_name()?;
    let moment = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.subsec_nanos())
        .unwrap_or_default();
    let new_name = format!(".{name}.saving-{}-{moment}", std::process::id());
    if new_name.len() > LONGEST_NAME {
        return None;
    }
    file.parent()?.child(&new_name)
}

/// Whether the new file, which `new` is of, can take the place of the old one, which `old`
/// is of: it has the same owner, group and permissions, and the same date of creation where
/// the system tells one.
fn stands_in_for(new: &Metadata, old: &Metadata) -> bool {
    let same_creation = match (new.created(), old.created()) {
        (Ok(of_new), Ok(of_old)) => of_new == of_old,
        // A system that tells no date of creation has none to lose.
        _ => true,
    };
    new.uid() == old.uid() && new.gid() == old.gid() && new.mode() == old.mode() && same_creation
}

/// Writes `text` into the file `opened`, from its start, and cuts the file off after it.
/// Gives the file's version afterwards.
fn write_in_place(opened: &mut File, text: &str) -> std::io::Result<FileVersion> {
    opened.seek(SeekFrom::Start(0))?;
    opened.write_all(text.as_bytes())?;
    opened.set_len(text.len() as u64)?;
    opened.sync_all()?;
    Ok(version_of(&opened.metadata()?))
}
