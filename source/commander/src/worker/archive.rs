//! What `Extract` and `Compress` share: which kind of archive a name says, and how the program
//! that unpacks or packs is started and listened to.
//!
//! The Commander unpacks and packs nothing itself. It starts the programs a system has for
//! it: `unzip` and `zip`, `tar`, and `gzip`. A program that is not installed is said by name.
//! Each program is joined to the worker by a pipe that its work goes through, so it ends
//! when the worker does: a worker that is killed leaves no program running.

use std::fs;
use std::io::Read;
use std::process::{ChildStderr, Command, Stdio};
use std::thread::JoinHandle;

use crate::path::AbsolutePath;

/// The kinds of archive the Commander unpacks and packs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveKind {
    /// A zip file: several items, each packed on its own.
    Zip,
    /// A tar file: several items, not made smaller.
    Tar,
    /// A tar file made smaller with gzip.
    TarGz,
    /// One file made smaller with gzip.
    Gz,
}

/// The endings of a name and the kind each says. The longer ending comes first, so that
/// `.tar.gz` is not taken for `.gz`.
const ENDINGS: [(&str, ArchiveKind); 5] = [
    (".tar.gz", ArchiveKind::TarGz),
    (".tgz", ArchiveKind::TarGz),
    (".tar", ArchiveKind::Tar),
    (".zip", ArchiveKind::Zip),
    (".gz", ArchiveKind::Gz),
];

/// The endings, for a sentence that says which there are.
pub const ENDINGS_IN_WORDS: &str = ".zip, .tgz, .tar.gz, .tar or .gz";

/// How many bytes go through a pipe at a time.
pub const PIECE: usize = 256 * 1024;

/// How many of the first bytes a program wrote to its standard error are kept. What comes
/// after them is read, so that the program never waits, and thrown away.
const COMPLAINTS_KEPT: usize = 64 * 1024;

/// The kind of archive that `name` says by its ending, in capitals or not, and the name
/// without the ending. `None` for a name with another ending, and for one that is nothing
/// but the ending.
pub fn kind_of(name: &str) -> Option<(ArchiveKind, &str)> {
    // Lowering the ASCII letters keeps every byte where it is, so the lengths agree.
    let lower = name.to_ascii_lowercase();
    ENDINGS.iter().find_map(|(ending, kind)| {
        (lower.len() > ending.len() && lower.ends_with(ending))
            .then(|| (*kind, &name[..name.len() - ending.len()]))
    })
}

/// A command for `program` that reads nothing and writes nothing unless it is given a pipe
/// for it, and whose standard error is a pipe. It speaks plain English, so that what it
/// says reads the same on every machine, and the tar of macOS is told not to add a `._`
/// file beside each item for what only macOS keeps about it.
pub fn tool(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env("LC_ALL", "C")
        .env("COPYFILE_DISABLE", "1");
    command
}

/// Why `program` could not be started, in words for the user.
pub fn not_started(program: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!("{program} is not installed on the machine the Commander runs on")
    } else {
        format!("cannot start {program}: {error}")
    }
}

/// Removes what an unpacking or a packing that failed left at `partial`: a file, or a
/// directory with all that is in it. A link in it is removed, never followed.
pub fn remove_unfinished(partial: &AbsolutePath) {
    let is_directory =
        fs::symlink_metadata(partial.as_path()).is_ok_and(|metadata| metadata.is_dir());
    let _ = if is_directory {
        fs::remove_dir_all(partial.as_path())
    } else {
        fs::remove_file(partial.as_path())
    };
}

/// What a program writes to its standard error, read on a thread of its own so that the
/// program never waits for it to be read.
pub struct Complaints {
    /// The thread, which gives the bytes that were kept when the program has closed its end;
    /// `None` when the thread could not be started.
    reading: Option<JoinHandle<Vec<u8>>>,
}

impl Complaints {
    /// Starts to read `stderr`.
    pub fn listen(mut stderr: ChildStderr) -> Complaints {
        let reading = std::thread::Builder::new().spawn(move || {
            let mut kept = Vec::new();
            let mut piece = [0u8; 4096];
            while let Ok(count) = stderr.read(&mut piece) {
                if count == 0 {
                    break;
                }
                let room = COMPLAINTS_KEPT.saturating_sub(kept.len());
                kept.extend_from_slice(&piece[..count.min(room)]);
            }
            kept
        });
        Complaints {
            reading: reading.ok(),
        }
    }

    /// What the program said about why it failed, see `reason_in`. Called when the program
    /// has ended, it does not wait.
    pub fn said(self) -> String {
        let bytes = self
            .reading
            .and_then(|reading| reading.join().ok())
            .unwrap_or_default();
        reason_in(&bytes)
    }
}

/// The reason in what a program wrote to its standard error: its first line that is not
/// blank, which most often names what went wrong, and its last, when that is another line,
/// which most often says what the program did about it. A plain sentence when it wrote
/// nothing.
fn reason_in(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return "it gave no reason".to_string();
    };
    match lines.next_back() {
        Some(last) if last != first => format!("{first}; {last}"),
        _ => first.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ending_of_a_name_says_the_kind_of_archive() {
        assert_eq!(kind_of("photos.zip"), Some((ArchiveKind::Zip, "photos")));
        assert_eq!(kind_of("Photos.ZIP"), Some((ArchiveKind::Zip, "Photos")));
        assert_eq!(kind_of("src.tar.gz"), Some((ArchiveKind::TarGz, "src")));
        assert_eq!(kind_of("src.tgz"), Some((ArchiveKind::TarGz, "src")));
        assert_eq!(kind_of("src.tar"), Some((ArchiveKind::Tar, "src")));
        assert_eq!(
            kind_of("notes.txt.gz"),
            Some((ArchiveKind::Gz, "notes.txt"))
        );
        assert_eq!(
            kind_of("r\u{e9}sum\u{e9}.zip"),
            Some((ArchiveKind::Zip, "r\u{e9}sum\u{e9}"))
        );
        for other in ["", "zip", ".zip", "notes.txt", "photos.zip.partial", "a.7z"] {
            assert_eq!(kind_of(other), None, "{other:?}");
        }
        // A name that is nothing but the longer ending has the shorter one after a stem: it
        // is a file called `.tar`, made smaller.
        assert_eq!(kind_of(".tar.gz"), Some((ArchiveKind::Gz, ".tar")));
    }

    #[test]
    fn the_first_and_the_last_thing_a_program_said_are_its_reason() {
        assert_eq!(
            reason_in(b"tar: Error opening archive: truncated gzip input\n\n"),
            "tar: Error opening archive: truncated gzip input"
        );
        assert_eq!(
            reason_in(b"tar: notes.txt: Permission denied\ntar: skipped\n  tar: Error exit\n"),
            "tar: notes.txt: Permission denied; tar: Error exit"
        );
        assert_eq!(reason_in(b"same\nsame\n"), "same");
        assert_eq!(reason_in(b" \n"), "it gave no reason");
        assert_eq!(reason_in(b""), "it gave no reason");
    }
}
