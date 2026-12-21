//! `Compress`: items of a directory packed into a new archive there.
//!
//! The ending of the archive's name says its kind: `.zip`, `.tgz` or `.tar.gz`, `.tar`, and
//! `.gz` for one file. The archive is whole or it is not there: it is written under its name
//! with `.partial` added, and gets its name when the program that packs has ended well. When
//! the program fails, what it wrote is removed again and the error says what the program
//! said. A worker that is killed while it packs leaves the unfinished archive behind, under
//! the name that says so.
//!
//! How much there is to pack is counted first, so that the lines can say how far the packing
//! is: the `Total` line has the items and the bytes of the files among them, and each
//! `Progress` line has how many of those bytes have been read.
//!
//! For a tar, tgz or gz file everything goes through the worker. `tar` writes the items as
//! one stream to a pipe, and the worker writes that to the disk; for a `.tgz` it writes it
//! to `gzip` first, and writes to the disk what `gzip` gives back. For a `.gz` file the
//! worker reads the file itself and writes it to `gzip`. So the worker knows how much has
//! been read, and each program ends when the worker does.
//!
//! `zip` cannot write a link to a pipe, and a link is packed as a link, never followed. So
//! `zip` writes its file itself, into a directory made for it under the name with `.partial`
//! added, where its own temporary file is too. It prints a dot for each megabyte it has
//! read and nothing else, which is how the worker counts, and it ends at its next dot when
//! the worker is gone.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Line};
use crate::worker::archive::{
    kind_of, not_started, remove_unfinished, tool, ArchiveKind, Complaints, ENDINGS_IN_WORDS, PIECE,
};
use crate::worker::copy_tree::PARTIAL_ENDING;
use crate::worker::failure_from;
use crate::worker::progress::Reporter;

/// How a packing ended that did not end well.
enum Ended {
    /// Nobody reads the worker's lines any more. What was written by then stays.
    Stopped,
    /// It failed, for the reason in the text. What was written by then is removed.
    Failed(String),
}

/// A tar stream is made of blocks of this many bytes.
const TAR_BLOCK: u64 = 512;

/// What there is to pack, counted before the packing starts.
#[derive(Debug, Default, PartialEq, Eq)]
struct ToPack {
    /// The items, and every item under them.
    items: u64,
    /// The bytes of the files among them.
    bytes: u64,
    /// About how many bytes the stream has that `tar` makes of them: a block that describes
    /// each item, and the bytes of each file, filled up to whole blocks.
    as_tar: u64,
}

impl ToPack {
    /// Counts in the item at `path`, whose own metadata is `of_item`, and everything under
    /// it. A link is one item and is not followed. What cannot be looked at is left out:
    /// the program that packs says what is wrong with it.
    fn count_in(&mut self, path: &Path, of_item: &fs::Metadata) {
        self.items += 1;
        self.as_tar += TAR_BLOCK;
        if of_item.is_file() {
            self.bytes += of_item.len();
            self.as_tar += of_item.len().div_ceil(TAR_BLOCK) * TAR_BLOCK;
        } else if of_item.is_dir() {
            let Ok(entries) = fs::read_dir(path) else {
                return;
            };
            for entry in entries.flatten() {
                if let Ok(below) = entry.metadata() {
                    self.count_in(&entry.path(), &below);
                }
            }
        }
    }

    /// How many bytes of the files have been read when `tar` has written `of_stream` bytes
    /// of its stream: the same share of them as of the stream.
    fn of_the_files(&self, of_stream: u64) -> u64 {
        if self.as_tar == 0 {
            return 0;
        }
        let of_stream = u128::from(of_stream.min(self.as_tar));
        let share = of_stream * u128::from(self.bytes) / u128::from(self.as_tar);
        u64::try_from(share).unwrap_or(self.bytes)
    }
}

/// Packs the items called `names` in `directory` into a new archive called `new_name` there,
/// writing a `Total` line with how much there is to pack, `Progress` lines with how many
/// bytes of it have been read, and then one `Compressed` line with where the archive is and
/// how many bytes it has. One `Error` line
/// instead when a name is not one name of an item, the new name does not say a kind of
/// archive, an item is not there, a `.gz` file is asked to hold more than one file, the new
/// name or the name of the unfinished archive is taken, or the program that packs is not
/// installed or fails; then nothing of the archive is left.
pub fn compress(
    directory: &AbsolutePath,
    names: &[String],
    new_name: &str,
    output: &mut dyn Write,
) -> ExitCode {
    let other = |message: String| Line::error(FailureKind::Other, message);
    let partial_name = format!("{new_name}{PARTIAL_ENDING}");
    let (Some(to), Some(partial)) = (directory.child(new_name), directory.child(&partial_name))
    else {
        let message = format!("not a name an item can have: {new_name:?}");
        return end_with_error(output, &other(message));
    };
    let Some((kind, _)) = kind_of(new_name) else {
        let message = format!("the name of an archive ends in {ENDINGS_IN_WORDS}");
        return end_with_error(output, &other(message));
    };
    if names.is_empty() {
        return end_with_error(output, &other("there is nothing to pack".to_string()));
    }
    // Each item with its own metadata, for the count of what there is to pack.
    let mut looked_at = Vec::new();
    for name in names {
        let Some(item) = directory.child(name) else {
            let message = format!("not a name an item can have: {name:?}");
            return end_with_error(output, &other(message));
        };
        // A link is packed itself, so its own metadata is read, not that of what it leads to.
        let of_item = match fs::symlink_metadata(item.as_path()) {
            Ok(metadata) => metadata,
            Err(error) => return end_with_error(output, &failure_from(&error, "read", &item)),
        };
        if kind == ArchiveKind::Gz && (names.len() > 1 || !of_item.is_file()) {
            let message = "a .gz file holds one file; for several items or a directory, \
                           give the archive a name that ends in .zip, .tgz or .tar"
                .to_string();
            return end_with_error(output, &other(message));
        }
        looked_at.push((item, of_item));
    }
    if fs::symlink_metadata(to.as_path()).is_ok() {
        let message = format!(
            "there is already an item called {new_name} in {}",
            directory.as_str()
        );
        return end_with_error(output, &other(message));
    }
    if fs::symlink_metadata(partial.as_path()).is_ok() {
        let message = format!(
            "an unfinished archive or copy is in the way, delete it first: {}",
            partial.as_str()
        );
        return end_with_error(output, &other(message));
    }

    let mut to_pack = ToPack::default();
    for (item, of_item) in &looked_at {
        to_pack.count_in(item.as_path(), of_item);
    }
    let total = Line::Total {
        items: to_pack.items,
        bytes: to_pack.bytes,
    };
    if write_line(output, &total).is_err() {
        return ExitCode::FAILURE;
    }

    // Where the finished archive is before it gets its name, and how many bytes it has.
    let packed = match kind {
        ArchiveKind::Zip => zip(directory, names, &to_pack, &partial, output),
        _ => pack(kind, directory, names, &to_pack, &partial, output)
            .map(|bytes| (partial.clone(), bytes)),
    };
    let named = packed.and_then(|(finished, bytes)| {
        give_the_name(&finished, &to, new_name)?;
        // The directory a zip file was made in is empty now.
        remove_unfinished(&partial);
        Ok(bytes)
    });
    let line = match named {
        Ok(bytes) => Line::Compressed { path: to, bytes },
        Err(Ended::Stopped) => return ExitCode::FAILURE,
        Err(Ended::Failed(message)) => {
            remove_unfinished(&partial);
            other(message)
        }
    };
    match (write_line(output, &line), &line) {
        (Ok(()), Line::Compressed { .. }) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// A program that was started, with what it says when it fails.
struct Started {
    /// What the program is called.
    program: &'static str,
    /// The running program.
    child: Child,
    /// What it writes to its standard error; `None` when that could not be listened to.
    complaints: Option<Complaints>,
}

/// Ends every program in `started`, and waits until each is gone.
fn end_all(started: &mut [Started]) {
    for one in started {
        let _ = one.child.kill();
        let _ = one.child.wait();
    }
}

/// `tar` set to write the items called `names` as one stream to its standard output: `-`
/// is the standard output, and what comes after `--` is a name, also when it begins with a
/// dash.
fn tar_writing_a_stream(names: &[String]) -> Command {
    let mut command = tool("tar");
    command.args(["-c", "-f", "-", "--"]).args(names);
    command
}

/// `gzip` set to make smaller what it reads from its standard input, and to write that to
/// its standard output.
///
/// A `.tgz` is made by `tar` and by `gzip` after it: a `tar` that makes its archive smaller
/// itself fills what it writes to a pipe up with zeros, to a length that tapes want, and
/// `gzip` calls such an end of a file garbage.
fn gzip_making_smaller() -> Command {
    let mut command = tool("gzip");
    command.arg("-c").stdin(Stdio::piped());
    command
}

/// Starts `command`, which is `program`, in `directory`, with a pipe for what it writes, and
/// adds it to `started`. Returns the pipe it reads from, when it was given one, and the pipe
/// it writes to. When it cannot be started, the programs started before it are ended.
fn start(
    program: &'static str,
    mut command: Command,
    directory: &AbsolutePath,
    started: &mut Vec<Started>,
) -> Result<(Option<ChildStdin>, ChildStdout), Ended> {
    // Started in the directory, a program finds the items under their names alone, and so
    // they are in the archive.
    let spawned = command
        .current_dir(directory.as_path())
        .stdout(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            end_all(started);
            return Err(Ended::Failed(not_started(program, &error)));
        }
    };
    let reads_from = child.stdin.take();
    let writes_to = child.stdout.take();
    let complaints = child.stderr.take().map(Complaints::listen);
    started.push(Started {
        program,
        child,
        complaints,
    });
    match writes_to {
        Some(writes_to) => Ok((reads_from, writes_to)),
        None => {
            end_all(started);
            Err(Ended::Failed(format!("cannot read what {program} writes")))
        }
    }
}

/// Writes to `gzip` what is read from `plain`, piece by piece, and counts in `taken` the
/// bytes `gzip` has taken. It ends at the end of what there is to read, and when `gzip`
/// takes no more; the pipe closes then, which tells `gzip` that this is all. An error says
/// that `plain` could not be read to its end: what `gzip` made of it is not all of it.
fn pass_on(
    mut plain: Box<dyn Read + Send>,
    mut into_gzip: ChildStdin,
    taken: &AtomicU64,
) -> Result<(), String> {
    let mut piece = vec![0u8; PIECE];
    loop {
        let count = match plain.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("cannot read what is packed: {error}")),
        };
        // A gzip that takes no more has ended, and how it ended says why.
        if into_gzip.write_all(&piece[..count]).is_err() {
            return Ok(());
        }
        taken.fetch_add(count as u64, Ordering::Relaxed);
    }
}

/// Packs the items called `names` in `directory` into a new file at `partial`, a tar, tgz or
/// gz file as `kind` says, and returns how many bytes the archive has. The `Progress` lines
/// say how many bytes of the files in `to_pack` have been read.
fn pack(
    kind: ArchiveKind,
    directory: &AbsolutePath,
    names: &[String],
    to_pack: &ToPack,
    partial: &AbsolutePath,
    output: &mut dyn Write,
) -> Result<u64, Ended> {
    // The file is made only when its name is free.
    let mut archive = File::options()
        .write(true)
        .create_new(true)
        .open(partial.as_path())
        .map_err(|error| Ended::Failed(format!("cannot make {}: {error}", partial.as_str())))?;
    let cannot_write = |error: std::io::Error| {
        Ended::Failed(format!("cannot write {}: {error}", partial.as_str()))
    };
    let mut started: Vec<Started> = Vec::new();

    // What is packed, before it is made smaller: the one file of a `.gz`, or the stream
    // that `tar` makes of the items.
    let plain: Box<dyn Read + Send> = if kind == ArchiveKind::Gz {
        let name = names.first().map_or("", String::as_str);
        let cannot_read = |reason: String| Ended::Failed(format!("cannot read {name}: {reason}"));
        let file = directory
            .child(name)
            .ok_or_else(|| cannot_read("it is not a name an item can have".to_string()))?;
        Box::new(File::open(file.as_path()).map_err(|error| cannot_read(error.to_string()))?)
    } else {
        let (_, stream) = start("tar", tar_writing_a_stream(names), directory, &mut started)?;
        Box::new(stream)
    };
    // What `gzip` reads from and what it writes to, for the kinds that are made smaller.
    let gzip = if kind == ArchiveKind::Tar {
        None
    } else {
        match start("gzip", gzip_making_smaller(), directory, &mut started)? {
            (Some(into_gzip), smaller) => Some((into_gzip, smaller)),
            (None, _) => {
                end_all(&mut started);
                return Err(Ended::Failed("cannot write to gzip".to_string()));
            }
        }
    };

    let taken_by_gzip = AtomicU64::new(0);
    let mut reporter = Reporter::new(output);
    let written = thread::scope(|scope| -> Result<u64, Ended> {
        // The worker writes to the disk what `tar` wrote, or what `gzip` made of it. `gzip`
        // is written to by a thread of its own, since it gives back while it takes.
        let (mut for_the_disk, passing): (Box<dyn Read + Send>, _) = match gzip {
            Some((into_gzip, smaller)) => {
                let taken = &taken_by_gzip;
                let passing = thread::Builder::new()
                    .spawn_scoped(scope, move || pass_on(plain, into_gzip, taken));
                match passing {
                    Ok(passing) => (Box::new(smaller), Some(passing)),
                    Err(error) => {
                        end_all(&mut started);
                        return Err(Ended::Failed(format!("cannot start a thread: {error}")));
                    }
                }
            }
            None => (plain, None),
        };
        let mut piece = vec![0u8; PIECE];
        let mut written = 0u64;
        loop {
            let count = match for_the_disk.read(&mut piece) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            if let Err(error) = archive.write_all(&piece[..count]) {
                end_all(&mut started);
                return Err(cannot_write(error));
            }
            written += count as u64;
            // What was read of what is packed: what `gzip` took, or the stream that went
            // to the disk as it was.
            let plain_read = match passing {
                Some(_) => taken_by_gzip.load(Ordering::Relaxed),
                None => written,
            };
            let of_the_files = match kind {
                ArchiveKind::Gz => plain_read,
                _ => to_pack.of_the_files(plain_read),
            };
            if !reporter.report(0, of_the_files) {
                end_all(&mut started);
                return Err(Ended::Stopped);
            }
        }
        if let Some(Ok(Err(message))) = passing.map(thread::ScopedJoinHandle::join) {
            end_all(&mut started);
            return Err(Ended::Failed(message));
        }
        Ok(written)
    })?;

    // Every program has ended, or ends now that nothing reads what it writes. The first
    // that did not end well is the one to tell of: those after it only got less to read.
    let mut failure: Option<String> = None;
    for one in started {
        let Started {
            program,
            mut child,
            complaints,
        } = one;
        let status = child.wait();
        let said = complaints.map_or_else(String::new, Complaints::said);
        if failure.is_none() && !status.is_ok_and(|status| status.success()) {
            let what = if names.len() == 1 { "it" } else { "them" };
            failure = Some(format!("{program} could not pack {what}: {said}"));
        }
    }
    if let Some(message) = failure {
        return Err(Ended::Failed(message));
    }
    // The archive is on the disk before it gets its name.
    archive.sync_all().map_err(cannot_write)?;
    Ok(written)
}

/// The name a zip file has while it is made, in the directory that is made for it.
const ZIP_IN_WORK: &str = "archive.zip";

/// How many bytes `zip` reads for each dot it prints.
const BYTES_FOR_A_DOT: u64 = 1024 * 1024;

/// Has `zip` pack the items called `names` in `directory` into a file of its own, in a new
/// directory at `partial`. Returns where the finished file is, and how many bytes it has.
/// The `Progress` lines say how many bytes of the files in `to_pack` have been read.
fn zip(
    directory: &AbsolutePath,
    names: &[String],
    to_pack: &ToPack,
    partial: &AbsolutePath,
    output: &mut dyn Write,
) -> Result<(AbsolutePath, u64), Ended> {
    fs::create_dir(partial.as_path())
        .map_err(|error| Ended::Failed(format!("cannot make {}: {error}", partial.as_str())))?;
    let Some(archive) = partial.child(ZIP_IN_WORK) else {
        return Err(Ended::Failed(format!(
            "cannot make a file in {}",
            partial.as_str()
        )));
    };
    // `-r` goes into directories and `-y` packs a link as a link. `-q -dg -ds 1m` prints
    // nothing but a dot for each megabyte read, of all the items together. What comes after
    // `--` is a name, also when it begins with a dash. It is started in the directory, so
    // the items are in the archive under their names alone.
    let mut child = tool("zip")
        .args(["-q", "-r", "-y", "-dg", "-ds", "1m"])
        .arg(archive.as_path())
        .arg("--")
        .args(names)
        .current_dir(directory.as_path())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| Ended::Failed(not_started("zip", &error)))?;
    let complaints = child.stderr.take().map(Complaints::listen);
    let mut reporter = Reporter::new(output);
    let mut dots = 0u64;
    if let Some(mut said) = child.stdout.take() {
        let mut piece = [0u8; 4096];
        loop {
            let count = match said.read(&mut piece) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            dots += piece[..count].iter().filter(|byte| **byte == b'.').count() as u64;
            // The last megabyte of the files is seldom a whole one, and gets no dot.
            let read = (dots * BYTES_FOR_A_DOT).min(to_pack.bytes);
            if !reporter.report(0, read) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Ended::Stopped);
            }
        }
    }
    let status = child.wait();
    let said = complaints.map_or_else(String::new, Complaints::said);
    if !status.is_ok_and(|status| status.success()) {
        let what = if names.len() == 1 { "it" } else { "them" };
        return Err(Ended::Failed(format!("zip could not pack {what}: {said}")));
    }
    let bytes = fs::metadata(archive.as_path())
        .map_err(|error| Ended::Failed(format!("zip made no archive: {error}")))?
        .len();
    Ok((archive, bytes))
}

/// Gives the archive at `partial` its name, `to`, unless an item took that name while the
/// packing went on.
fn give_the_name(partial: &AbsolutePath, to: &AbsolutePath, new_name: &str) -> Result<(), Ended> {
    if fs::symlink_metadata(to.as_path()).is_ok() {
        return Err(Ended::Failed(format!(
            "an item took the name {new_name} while the archive was made"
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
    fn what_tar_has_written_says_how_many_bytes_of_the_files_are_read() {
        // Two files of 1000 and 24 bytes and a directory: three blocks that describe them,
        // and two and one blocks of bytes.
        let to_pack = ToPack {
            items: 3,
            bytes: 1024,
            as_tar: 6 * TAR_BLOCK,
        };
        assert_eq!(to_pack.of_the_files(0), 0);
        assert_eq!(to_pack.of_the_files(3 * TAR_BLOCK), 512);
        assert_eq!(to_pack.of_the_files(6 * TAR_BLOCK), 1024);
        // What tar writes after the items, to end its stream, counts nothing more.
        assert_eq!(to_pack.of_the_files(26 * TAR_BLOCK), 1024);
        // Nothing to pack, nothing read.
        assert_eq!(ToPack::default().of_the_files(10_240), 0);
    }
}
