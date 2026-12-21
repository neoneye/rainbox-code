//! `Compress`: items of a directory packed into a new archive there.
//!
//! The ending of the archive's name says its kind: `.zip`, `.tgz` or `.tar.gz`, `.tar`, and
//! `.gz` for one file. The archive is whole or it is not there: it is written under its name
//! with `.partial` added, and gets its name when the program that packs has ended well. When
//! the program fails, what it wrote is removed again and the error says what the program
//! said. A worker that is killed while it packs leaves the unfinished archive behind, under
//! the name that says so.
//!
//! For a tar, tgz or gz file the program writes the archive to a pipe and the worker writes
//! it to the disk. So the worker knows how much is written, and the program ends when the
//! worker does. A `.tgz` takes two programs, `tar` and `gzip`, the first writing into the
//! second.
//!
//! `zip` cannot write a link to a pipe, and a link is packed as a link, never followed. So
//! `zip` writes its file itself, into a directory made for it under the name with `.partial`
//! added, where its own temporary file is too. It prints a line for each item and a dot for
//! each megabyte it has read, which is how the worker counts, and it ends at its next dot
//! when the worker is gone.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::process::{Child, ChildStdout, Command, ExitCode, Stdio};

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

/// Packs the items called `names` in `directory` into a new archive called `new_name` there,
/// writing `Progress` lines with the bytes of the archive written so far, and then one
/// `Compressed` line with where the archive is and how many bytes it has. One `Error` line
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

    // Where the finished archive is before it gets its name, and how many bytes it has.
    let packed = match kind {
        ArchiveKind::Zip => zip(directory, names, &partial, output),
        _ => pack(kind, directory, names, &partial, output).map(|bytes| (partial.clone(), bytes)),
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

/// The programs that pack `names` into an archive of `kind` through a pipe, in the order
/// they are joined:
/// each reads what the one before it writes, and the last writes the archive.
///
/// `-` has a program write to its standard output, and what comes after `--` is a name,
/// also when it begins with a dash. A `.tgz` is made by `tar` writing into `gzip`: a `tar`
/// that makes its archive smaller itself fills what it writes to a pipe up with zeros, to a
/// length that tapes want, and `gzip` calls such an end of a file garbage.
fn programs_for(kind: ArchiveKind, names: &[String]) -> Vec<(&'static str, Command)> {
    let with_names = |program: &'static str, arguments: &[&str]| {
        let mut command = tool(program);
        command.args(arguments).args(names);
        (program, command)
    };
    let smaller = || {
        let mut command = tool("gzip");
        command.arg("-c");
        ("gzip", command)
    };
    match kind {
        // `zip` writes its file itself: see `zip`.
        ArchiveKind::Zip => Vec::new(),
        ArchiveKind::Tar => vec![with_names("tar", &["-c", "-f", "-", "--"])],
        ArchiveKind::TarGz => vec![with_names("tar", &["-c", "-f", "-", "--"]), smaller()],
        ArchiveKind::Gz => vec![with_names("gzip", &["-c", "--"])],
    }
}

/// Has the programs for `kind` pack the items called `names` in `directory`, and writes what
/// they give to a new file at `partial`. Returns how many bytes the archive has.
fn pack(
    kind: ArchiveKind,
    directory: &AbsolutePath,
    names: &[String],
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

    // The programs are started in the directory, so the items are in the archive under
    // their names alone.
    let mut started: Vec<Started> = Vec::new();
    let mut written_by_the_last: Option<ChildStdout> = None;
    for (program, mut command) in programs_for(kind, names) {
        if let Some(from_the_one_before) = written_by_the_last.take() {
            command.stdin(Stdio::from(from_the_one_before));
        }
        let spawned = command
            .current_dir(directory.as_path())
            .stdout(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                end_all(&mut started);
                return Err(Ended::Failed(not_started(program, &error)));
            }
        };
        written_by_the_last = child.stdout.take();
        let complaints = child.stderr.take().map(Complaints::listen);
        started.push(Started {
            program,
            child,
            complaints,
        });
    }

    let mut reporter = Reporter::new(output);
    let mut piece = vec![0u8; PIECE];
    let mut written = 0u64;
    if let Some(mut packed) = written_by_the_last {
        loop {
            let count = match packed.read(&mut piece) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            if let Err(error) = archive.write_all(&piece[..count]) {
                end_all(&mut started);
                return Err(cannot_write(error));
            }
            written += count as u64;
            if !reporter.report(0, written) {
                end_all(&mut started);
                return Err(Ended::Stopped);
            }
        }
    }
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

/// Has `zip` pack the items called `names` in `directory` into a file of its own, in a new
/// directory at `partial`. Returns where the finished file is, and how many bytes it has.
/// The `Progress` lines say how many items are packed, and how many bytes are written.
fn zip(
    directory: &AbsolutePath,
    names: &[String],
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
    // `-r` goes into directories, `-y` packs a link as a link, and `-dd -ds 1m` prints a
    // dot for each megabyte read. What comes after `--` is a name, also when it begins with
    // a dash. It is started in the directory, so the items are in the archive under their
    // names alone.
    let mut child = tool("zip")
        .args(["-r", "-y", "-dd", "-ds", "1m"])
        .arg(archive.as_path())
        .arg("--")
        .args(names)
        .current_dir(directory.as_path())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| Ended::Failed(not_started("zip", &error)))?;
    let complaints = child.stderr.take().map(Complaints::listen);
    let mut reporter = Reporter::new(output);
    let mut items = 0u64;
    if let Some(mut said) = child.stdout.take() {
        let mut piece = [0u8; 4096];
        loop {
            let count = match said.read(&mut piece) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            // zip ends the line of an item when the item is packed.
            let lines = piece[..count].iter().filter(|byte| **byte == b'\n');
            items += lines.count() as u64;
            if reporter.is_due() && !reporter.report(items, bytes_in(partial)) {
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

/// How many bytes the files in `directory` have together: what `zip` has written so far.
fn bytes_in(directory: &AbsolutePath) -> u64 {
    let Ok(entries) = fs::read_dir(directory.as_path()) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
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
