//! `Extract`: what an archive holds, unpacked beside it under a new name.
//!
//! A zip, tar or tgz file is unpacked into a new directory, a gz file into a new file. An
//! archive that holds one directory and nothing beside it, as one made of a directory does,
//! is unpacked as that directory: it gets the new name itself, so that it is not found one
//! level further down, in a directory that holds nothing else. What is unpacked is whole or
//! it is not there: it is made under the new name with `.partial` added, and gets the new
//! name when the program that unpacks has ended well. When the program fails, what it made
//! is removed again and the error says what the program said. A worker that is killed while
//! it unpacks leaves what was unpacked by then behind, under the name that says so.
//!
//! Nothing is unpacked over an item, because it all goes into a directory that was made for
//! it a moment before. And nothing lands outside that directory: `tar` and `unzip` take no
//! path with `..` in it and none from the root, and for a zip file the names are read first
//! and looked at here as well.
//!
//! A tar, tgz or gz file is read by the worker and written to the program through a pipe,
//! so the worker knows how much of it is done, and the program ends when the worker does.
//! `unzip` must open a zip file itself, since it reads it from its end. It writes a line for
//! each item, which it begins with the item's name when it starts on the item and ends
//! when the item is whole, and its list of the archive says how many bytes each item has.
//! From those the worker counts the bytes that are unpacked, and for the item `unzip` is
//! at, it looks at how much of it is on the disk. `unzip` ends at its next line when the
//! worker is gone.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Line};
use crate::worker::archive::{
    kind_of, not_started, remove_unfinished, tool, ArchiveKind, Complaints, ENDINGS_IN_WORDS, PIECE,
};
use crate::worker::copy_tree::PARTIAL_ENDING;
use crate::worker::failure_from;
use crate::worker::progress::{Reporter, PROGRESS_EVERY};

/// How an unpacking ended that did not end well.
enum Ended {
    /// Nobody reads the worker's lines any more. What was unpacked by then stays.
    Stopped,
    /// It failed, for the reason in the text. What was unpacked by then is removed.
    Failed(String),
}

/// Unpacks the archive called `name` in `directory` as `new_name` there, writing a `Total`
/// line, `Progress` lines, and then one `Extracted` line with where the unpacked items are.
/// For a zip file the total and the progress count the items and the bytes that are
/// unpacked; for the other kinds they count the bytes of the archive that were read. One `Error` line instead when a name is not one
/// name of an item, the name does not say a kind of archive, the archive is not a file, the
/// new name or the name of the unfinished unpacking is taken, or the program that unpacks
/// is not installed or fails; then nothing of what was unpacked is left.
pub fn extract(
    directory: &AbsolutePath,
    name: &str,
    new_name: &str,
    output: &mut dyn Write,
) -> ExitCode {
    let partial_name = format!("{new_name}{PARTIAL_ENDING}");
    let (Some(archive), Some(to), Some(partial)) = (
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
    let Some((kind, _)) = kind_of(name) else {
        let message = format!(
            "{name} is not an archive the Commander unpacks: its name does not end in {ENDINGS_IN_WORDS}"
        );
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    };
    let size = match fs::metadata(archive.as_path()) {
        Ok(metadata) if metadata.is_file() => metadata.len(),
        Ok(_) => {
            let message = format!("{name} is not a file");
            return end_with_error(output, &Line::error(FailureKind::NotARegularFile, message));
        }
        Err(error) => return end_with_error(output, &failure_from(&error, "read", &archive)),
    };
    if fs::symlink_metadata(to.as_path()).is_ok() {
        let message = format!(
            "there is already an item called {new_name} in {}",
            directory.as_str()
        );
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }
    if fs::symlink_metadata(partial.as_path()).is_ok() {
        let message = format!(
            "an unfinished unpacking or copy is in the way, delete it first: {}",
            partial.as_str()
        );
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }

    let unpacked = match kind {
        ArchiveKind::Zip => unzip(name, &archive, &partial, output),
        ArchiveKind::Tar | ArchiveKind::TarGz => {
            let made =
                fs::create_dir(partial.as_path()).map_err(|error| cannot_make(&partial, &error));
            made.and_then(|()| {
                let mut command = tool("tar");
                command.arg("-x");
                if kind == ArchiveKind::TarGz {
                    command.arg("-z");
                }
                // The archive comes through the pipe. Nothing is unpacked as another user.
                command
                    .args(["-f", "-", "--no-same-owner", "-C"])
                    .arg(partial.as_path());
                feed(command, "tar", name, &archive, size, output)
            })
        }
        ArchiveKind::Gz => {
            // The file is made only when its name is free; the program writes into it.
            let made = File::options()
                .write(true)
                .create_new(true)
                .open(partial.as_path())
                .map_err(|error| cannot_make(&partial, &error));
            made.and_then(|file| {
                let mut command = tool("gzip");
                command.args(["-d", "-c"]).stdout(Stdio::from(file));
                feed(command, "gzip", name, &archive, size, output)
            })
        }
    };
    let named = unpacked.and_then(|()| {
        // What gets the name: the one directory the archive held, or all that it held.
        let finished = the_one_directory_in(&partial).unwrap_or_else(|| partial.clone());
        give_the_name(&finished, &to, new_name)?;
        // After the one directory got the name, the directory it was unpacked into is empty.
        remove_unfinished(&partial);
        Ok(())
    });
    let line = match named {
        Ok(()) => Line::Extracted { path: to },
        Err(Ended::Stopped) => return ExitCode::FAILURE,
        Err(Ended::Failed(message)) => {
            remove_unfinished(&partial);
            Line::error(FailureKind::Other, message)
        }
    };
    match (write_line(output, &line), &line) {
        (Ok(()), Line::Extracted { .. }) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// The locale `unzip` is started in. With one that takes every character as a letter it
/// writes the name of an item as the name is; in the plain one it writes a `?` for each
/// byte beyond ASCII, and the item could not be found on the disk by what it wrote. On a
/// system without this locale that is what happens, and the bytes of such an item are
/// counted when it is whole.
const LOCALE_OF_UNZIP: &str = "C.UTF-8";

/// A command for `unzip`, as `tool` gives it, in `LOCALE_OF_UNZIP`.
fn unzip_tool() -> Command {
    let mut command = tool("unzip");
    command.env("LC_ALL", LOCALE_OF_UNZIP);
    command
}

/// How far `unzip` is, kept from what it writes: a line for each item, which it begins with
/// the name of the item when it starts on it, and ends when the item is whole.
#[derive(Debug, Default)]
struct Unzipped {
    /// How many bytes each item of the archive has when it is unpacked, in the order of the
    /// archive, which is the order they are unpacked in. Empty when that could not be
    /// read; then the items alone are counted.
    sizes: Vec<u64>,
    /// How many items are whole.
    items: u64,
    /// The bytes of those items.
    bytes_whole: u64,
    /// What `unzip` has written of the line it is at.
    line: Vec<u8>,
}

impl Unzipped {
    /// How many bytes the item has that is the `position`th of the archive, counted from 1.
    fn size_of(&self, position: u64) -> u64 {
        let index = usize::try_from(position)
            .ok()
            .and_then(|at| at.checked_sub(1));
        index
            .and_then(|index| self.sizes.get(index))
            .copied()
            .unwrap_or(0)
    }

    /// Takes in a piece of what `unzip` wrote. Each line that ends in it and names an item
    /// says that the item is whole.
    fn take_in(&mut self, piece: &[u8]) {
        for part in piece.split_inclusive(|byte| *byte == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                if item_unpacked_in(&self.line).is_some() {
                    self.items += 1;
                    self.bytes_whole += self.size_of(self.items);
                }
                self.line.clear();
            }
        }
    }

    /// How many bytes are unpacked: the items that are whole, and as much of the one that
    /// `unzip` is at as is on the disk by now.
    fn bytes(&self) -> u64 {
        let on_the_disk = item_unpacked_in(&self.line)
            .and_then(|path| fs::symlink_metadata(path).ok())
            .map_or(0, |metadata| metadata.len());
        self.bytes_whole + on_the_disk.min(self.size_of(self.items + 1))
    }
}

/// How many bytes each of the `count` items of the zip file at `archive` has when it is
/// unpacked, in the order of the archive. `-lqq` lists the items alone, one to a line that
/// begins with that number. `None` when the list is not `count` such lines, as it is not
/// when a name in the archive has a line break in it.
fn sizes_in(archive: &AbsolutePath, count: usize) -> Option<Vec<u64>> {
    let listed = unzip_tool()
        .arg("-lqq")
        .arg(archive.as_path())
        .stdout(Stdio::piped())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&listed.stdout);
    let sizes: Option<Vec<u64>> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split_whitespace().next()?.parse().ok())
        .collect();
    sizes.filter(|sizes| sizes.len() == count)
}

/// Unpacks the zip file at `archive`, called `name`, into a new directory at `partial`. The
/// names in it are read first, and how many bytes each item has: there is the total to
/// count towards, and an archive with a name that leads out of the directory is not
/// unpacked at all.
fn unzip(
    name: &str,
    archive: &AbsolutePath,
    partial: &AbsolutePath,
    output: &mut dyn Write,
) -> Result<(), Ended> {
    // `-Z1` lists the names alone, one to a line.
    let listed = unzip_tool()
        .arg("-Z1")
        .arg(archive.as_path())
        .stdout(Stdio::piped())
        .output()
        .map_err(|error| Ended::Failed(not_started("unzip", &error)))?;
    if !listed.status.success() {
        let said = String::from_utf8_lossy(&listed.stderr);
        let reason = said
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("it gave no reason");
        return Err(Ended::Failed(format!("unzip cannot read {name}: {reason}")));
    }
    let names: Vec<&[u8]> = listed
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .collect();
    if let Some(outside) = names.iter().find(|name| leads_outside(name)) {
        return Err(Ended::Failed(format!(
            "{name} is not unpacked: an item in it would land outside the directory it is unpacked into: {}",
            String::from_utf8_lossy(outside)
        )));
    }
    let total = names.len() as u64;
    let mut unzipped = Unzipped {
        sizes: sizes_in(archive, names.len()).unwrap_or_default(),
        ..Unzipped::default()
    };
    let said_total = write_line(
        output,
        &Line::Total {
            items: total,
            bytes: unzipped.sizes.iter().sum(),
        },
    );
    if said_total.is_err() {
        return Err(Ended::Stopped);
    }
    fs::create_dir(partial.as_path()).map_err(|error| cannot_make(partial, &error))?;
    // `-n` never writes over a file, which also keeps unzip from asking what to do when two
    // items of the archive have one name. `-P ""` is an empty password, which keeps it from
    // asking for one: an archive that needs a password then fails, and says so.
    let mut child = unzip_tool()
        .args(["-n", "-P", ""])
        .arg(archive.as_path())
        .arg("-d")
        .arg(partial.as_path())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| Ended::Failed(not_started("unzip", &error)))?;
    let complaints = child.stderr.take().map(Complaints::listen);
    let mut reporter = Reporter::new(output);
    if let Some(written) = child.stdout.take() {
        // A large item takes long, and unzip writes nothing while it unpacks it. So what
        // unzip writes is read by a thread of its own, and in between the worker looks at
        // how much of the item is on the disk.
        let (to_the_worker, from_unzip) = mpsc::sync_channel::<Vec<u8>>(PIECES_AHEAD);
        thread::scope(|scope| -> Result<(), Ended> {
            // The scope waits for the thread that reads what unzip writes. It ends when
            // unzip does, so unzip is ended here before the scope is left early.
            let from_unzip = from_unzip;
            let mut end_early = |how: Ended| {
                let _ = child.kill();
                let _ = child.wait();
                Err(how)
            };
            let reading = thread::Builder::new().spawn_scoped(scope, move || {
                let mut written = written;
                let mut piece = [0u8; 4096];
                loop {
                    let count = match written.read(&mut piece) {
                        Ok(0) | Err(_) => break,
                        Ok(count) => count,
                    };
                    if to_the_worker.send(piece[..count].to_vec()).is_err() {
                        break;
                    }
                }
            });
            if let Err(error) = reading {
                return end_early(Ended::Failed(format!("cannot start a thread: {error}")));
            }
            loop {
                match from_unzip.recv_timeout(PROGRESS_EVERY) {
                    Ok(piece) => unzipped.take_in(&piece),
                    Err(RecvTimeoutError::Timeout) => {}
                    // unzip has ended, and everything it wrote is taken in.
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                }
                // The disk is asked only when a line goes out.
                if reporter.is_due()
                    && !reporter.report(unzipped.items.min(total), unzipped.bytes())
                {
                    return end_early(Ended::Stopped);
                }
            }
        })?;
    }
    let status = child.wait();
    let said = complaints.map_or_else(String::new, Complaints::said);
    // unzip ends with 1 when it warned about something and unpacked everything all the same.
    match status.ok().and_then(|status| status.code()) {
        Some(0 | 1) => Ok(()),
        _ => Err(Ended::Failed(format!(
            "unzip could not unpack {name}: {said}"
        ))),
    }
}

/// Whether a name in a zip file leads out of the directory the file is unpacked into: one
/// from the root, or one with `..` as one of its parts.
fn leads_outside(name: &[u8]) -> bool {
    name.first() == Some(&b'/') || name.split(|byte| *byte == b'/').any(|part| part == b"..")
}

/// What `unzip` writes before the name of an item it unpacks, after blanks.
const UNPACKED_AS: [&str; 4] = ["inflating:", "extracting:", "creating:", "linking:"];

/// How many pieces of what `unzip` writes may wait to be taken in before it is made to
/// wait.
const PIECES_AHEAD: usize = 64;

/// Where the item is that a line `unzip` wrote says it unpacks, or the beginning of such
/// a line; `None` for a line that names no item. Such a line begins, after blanks, with what is done to the item, and then
/// says where the item goes, with blanks after it. Of a link it says where the link leads
/// as well, so what is returned for a link is not where it is; a link has no bytes to
/// count.
fn item_unpacked_in(line: &[u8]) -> Option<PathBuf> {
    let line = line.trim_ascii();
    let place = UNPACKED_AS
        .iter()
        .find_map(|done| line.strip_prefix(done.as_bytes()))?;
    Some(PathBuf::from(OsStr::from_bytes(place.trim_ascii())))
}

/// Starts `command`, which is `program` set to read an archive from its standard input, and
/// writes it the `size` bytes of the file at `archive`, called `name`, saying in `Progress`
/// lines how many have gone.
fn feed(
    mut command: Command,
    program: &str,
    name: &str,
    archive: &AbsolutePath,
    size: u64,
    output: &mut dyn Write,
) -> Result<(), Ended> {
    let mut file = File::open(archive.as_path())
        .map_err(|error| Ended::Failed(format!("cannot read {name}: {error}")))?;
    if write_line(
        output,
        &Line::Total {
            items: 1,
            bytes: size,
        },
    )
    .is_err()
    {
        return Err(Ended::Stopped);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|error| Ended::Failed(not_started(program, &error)))?;
    let complaints = child.stderr.take().map(Complaints::listen);
    let mut input = child.stdin.take();
    let mut reporter = Reporter::new(output);
    let mut piece = vec![0u8; PIECE];
    let mut fed = 0u64;
    while let Some(pipe) = input.as_mut() {
        let count = match file.read(&mut piece) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Ended::Failed(format!("cannot read {name}: {error}")));
            }
        };
        // A program that takes no more has ended, and how it ended says why: tar stops
        // reading at the end of the archive, which may come before the end of the file.
        if pipe.write_all(&piece[..count]).is_err() {
            break;
        }
        fed += count as u64;
        if !reporter.report(0, fed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Ended::Stopped);
        }
    }
    // Closing the pipe tells the program that the archive ends here.
    drop(input);
    let status = child.wait();
    let said = complaints.map_or_else(String::new, Complaints::said);
    if status.is_ok_and(|status| status.success()) {
        Ok(())
    } else {
        Err(Ended::Failed(format!(
            "{program} could not unpack {name}: {said}"
        )))
    }
}

/// Why the directory or the file that is unpacked into could not be made.
fn cannot_make(partial: &AbsolutePath, error: &std::io::Error) -> Ended {
    Ended::Failed(format!("cannot make {}: {error}", partial.as_str()))
}

/// The directory that is the one item in the directory at `unpacked`. `None` when that holds
/// more than one item or none, when its one item is a file or a link, and when `unpacked`
/// is itself a file, as what a gz file held is.
fn the_one_directory_in(unpacked: &AbsolutePath) -> Option<AbsolutePath> {
    let mut entries = fs::read_dir(unpacked.as_path()).ok()?;
    let one = entries.next()?.ok()?;
    if entries.next().is_some() {
        return None;
    }
    // A link to a directory is a link, and is not followed.
    if !one.file_type().ok()?.is_dir() {
        return None;
    }
    unpacked.child(one.file_name().to_str()?)
}

/// Gives what was unpacked at `partial` its name, `to`, unless an item took that name while
/// the unpacking went on.
fn give_the_name(partial: &AbsolutePath, to: &AbsolutePath, new_name: &str) -> Result<(), Ended> {
    if fs::symlink_metadata(to.as_path()).is_ok() {
        return Err(Ended::Failed(format!(
            "an item took the name {new_name} while the archive was unpacked"
        )));
    }
    fs::rename(partial.as_path(), to.as_path())
        .map_err(|error| Ended::Failed(format!("cannot name it {new_name}: {error}")))
}

/// Writes an `Error` line; the exit code says that the operation failed.
fn end_with_error(output: &mut dyn Write, line: &Line) -> ExitCode {
    let _ = write_line(output, line);
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_leads_out_of_the_directory_is_seen() {
        for outside in ["/etc/passwd", "../x", "a/../../x", "a/..", ".."] {
            assert!(leads_outside(outside.as_bytes()), "{outside}");
        }
        for inside in ["a.txt", "docs/", "docs/a..b", "..a", "a/.../b", "./a"] {
            assert!(!leads_outside(inside.as_bytes()), "{inside}");
        }
    }

    #[test]
    fn the_lines_of_unzip_that_name_an_item_say_where_it_goes() {
        for (line, place) in [
            ("   creating: /x/photos.partial/d", "/x/photos.partial/d"),
            (
                " extracting: /x/photos.partial/d/a.txt  ",
                "/x/photos.partial/d/a.txt",
            ),
            (
                "  inflating: /x/photos.partial/two words.txt  ",
                "/x/photos.partial/two words.txt",
            ),
            (
                "    linking: /x/photos.partial/link  -> d/a.txt ",
                "/x/photos.partial/link  -> d/a.txt",
            ),
        ] {
            assert_eq!(
                item_unpacked_in(line.as_bytes()),
                Some(PathBuf::from(place)),
                "{line}"
            );
        }
        for other in [
            "Archive:  /x/photos.zip",
            "finishing deferred symbolic links:",
            "  /x/photos.partial/link -> d/a.txt",
            "",
        ] {
            assert_eq!(item_unpacked_in(other.as_bytes()), None, "{other}");
        }
    }

    #[test]
    fn the_bytes_of_a_zip_file_are_counted_item_by_item() {
        let mut unzipped = Unzipped {
            sizes: vec![0, 300, 50],
            ..Unzipped::default()
        };
        assert_eq!((unzipped.items, unzipped.bytes()), (0, 0));
        // A line that names no item changes nothing.
        unzipped.take_in(b"Archive:  /x/photos.zip\n");
        assert_eq!((unzipped.items, unzipped.bytes()), (0, 0));
        // An item is whole when its line ends. The one unzip is at is not there to look
        // at here, and counts nothing yet.
        unzipped.take_in(b"   creating: /nowhere/photos.partial/d\n  inflating: /nowhere/");
        assert_eq!((unzipped.items, unzipped.bytes()), (1, 0));
        unzipped.take_in(b"photos.partial/d/a.txt  ");
        assert_eq!((unzipped.items, unzipped.bytes()), (1, 0));
        unzipped.take_in(b"\n extracting: /nowhere/photos.partial/d/b.txt  ");
        assert_eq!((unzipped.items, unzipped.bytes()), (2, 300));
        // A line more than the list had items counts no bytes.
        unzipped.take_in(b"\n extracting: /nowhere/photos.partial/d/c.txt  \n");
        assert_eq!((unzipped.items, unzipped.bytes()), (4, 350));
    }

    #[test]
    fn of_the_item_unzip_is_at_the_bytes_on_the_disk_are_counted() {
        // This file stands for an item that is being unpacked: it is on the disk with some
        // bytes, and the archive says how many it will have.
        let here = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let on_the_disk = fs::metadata(here).expect("the file is there").len();
        let mut unzipped = Unzipped {
            sizes: vec![40, on_the_disk + 1000, 3],
            ..Unzipped::default()
        };
        unzipped.take_in(b" extracting: /nowhere/a.txt  \n");
        unzipped.take_in(format!("  inflating: {here}  ").as_bytes());
        assert_eq!((unzipped.items, unzipped.bytes()), (1, 40 + on_the_disk));
        // Never more than the item has, also when what is on the disk is something else.
        unzipped.take_in(format!("\n  inflating: {here}  ").as_bytes());
        assert_eq!(
            (unzipped.items, unzipped.bytes()),
            (2, 40 + on_the_disk + 1000 + 3)
        );
    }
}
