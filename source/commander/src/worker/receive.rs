//! `Receive`: a new file in a directory, with content that comes in after the operation's
//! line. It is how a file that a browser uploads gets onto the disk. It changes the disk.
//!
//! The file never takes the place of an item that is there. Its content is written to a
//! file beside it whose name says that it is unfinished (`PARTIAL_ENDING`, as a copy has it),
//! and that file gets the name when every byte has come and is on the disk, so that a file
//! that is there under its name is whole. An upload that breaks off takes its unfinished
//! file away again; one whose worker is killed leaves it, to be deleted.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line};
use crate::worker::copy_tree::PARTIAL_ENDING;
use crate::worker::failure_from;

/// The most bytes of content read and written in one piece.
const PIECE_SIZE: usize = 256 * 1024;

/// Makes a file called `name` in `directory` from the next `length` bytes of `content`:
/// `Received` with where it is, or an `Error`: a name that is not one name of an item, a name
/// that an item has, an unfinished file of that name in the way, content that ends before
/// `length` bytes of it came, or the system's refusal, as in a directory that is not there
/// or may not be written to, and on a disk that is full.
pub fn receive(directory: &AbsolutePath, name: &str, length: u64, content: &mut dyn Read) -> Line {
    let partial_name = format!("{name}{PARTIAL_ENDING}");
    let (Some(to), Some(partial)) = (directory.child(name), directory.child(&partial_name)) else {
        let message = format!("not a name an item can have: {name:?}");
        return Line::error(FailureKind::Other, message);
    };
    if fs::symlink_metadata(to.as_path()).is_ok() {
        return name_is_taken(name, directory);
    }
    // The unfinished file is made only when its name is free, in one step of the disk, so
    // two uploads of one name never write into the same file.
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(partial.as_path());
    let mut unfinished = match made {
        Ok(unfinished) => unfinished,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let message = format!(
                "an unfinished upload or copy is in the way, delete it first: {}",
                partial.as_str()
            );
            return Line::error(FailureKind::Other, message);
        }
        Err(error) => return failure_from(&error, "create", &partial),
    };
    let take_away = |line: Line| {
        let _ = fs::remove_file(partial.as_path());
        line
    };

    match write_content(&mut unfinished, content, length) {
        Ok(Written::All) => {}
        Ok(Written::EndedAfter(came)) => {
            let message = format!(
                "the upload of {name} broke off: {came} of its {length} bytes came, and \
                 nothing of it is kept"
            );
            return take_away(Line::error(FailureKind::Other, message));
        }
        Err(error) => return take_away(failure_from(&error, "write", &partial)),
    }
    // The content is on the disk before the file gets its name.
    if let Err(error) = unfinished.sync_all() {
        return take_away(failure_from(&error, "write", &partial));
    }
    drop(unfinished);

    // The name is looked at again: the upload may have taken a while. The standard library
    // has no call that looks and renames in one step, so an item that appears under the
    // name in the moment between would be replaced.
    if fs::symlink_metadata(to.as_path()).is_ok() {
        let message = format!(
            "an item took the name {name} in {} while the file was uploaded, and the upload \
             is not kept",
            directory.as_str()
        );
        return take_away(Line::error(FailureKind::Other, message));
    }
    match fs::rename(partial.as_path(), to.as_path()) {
        Ok(()) => Line::Received { path: to },
        Err(error) => take_away(failure_from(&error, "create", &to)),
    }
}

/// How the writing of a file's content ended, when the disk took all that came.
enum Written {
    /// Every byte came and was written.
    All,
    /// The content ended after this many bytes, which are fewer than were to come.
    EndedAfter(u64),
}

/// Writes the next `length` bytes of `content` to `file`, piece by piece. An error is the
/// disk's, or one of reading the content.
fn write_content(file: &mut File, content: &mut dyn Read, length: u64) -> std::io::Result<Written> {
    let mut piece = vec![0; PIECE_SIZE];
    let mut came: u64 = 0;
    while came < length {
        let wanted = (length - came).min(PIECE_SIZE as u64) as usize;
        match content.read(&mut piece[..wanted]) {
            Ok(0) => return Ok(Written::EndedAfter(came)),
            Ok(count) => {
                file.write_all(&piece[..count])?;
                came += count as u64;
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(Written::All)
}

/// The `Error` line for a name that an item has.
fn name_is_taken(name: &str, directory: &AbsolutePath) -> Line {
    let message = format!(
        "there is already an item called {name} in {}",
        directory.as_str()
    );
    Line::error(FailureKind::Other, message)
}
