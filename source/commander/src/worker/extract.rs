//! `Extract`: what an archive holds, unpacked beside it under a new name.
//!
//! A zip, tar or tgz file is unpacked into a new directory, a gz file into a new file. An
//! archive that holds one directory and nothing beside it, as one made of a directory does,
//! is unpacked as that directory: it gets the new name itself, so that it is not found one
//! level further down, in a directory that holds nothing else. What
//! is unpacked is whole or it is not there: it is made under the new name with `.partial`
//! added, and gets the new name when the program that unpacks has ended well. When the
//! program fails, what it made is removed again and the error says what the program said. A
//! worker that is killed while it unpacks leaves what was unpacked by then behind, under the
//! name that says so.
//!
//! Nothing is unpacked over an item, because it all goes into a directory that was made for
//! it a moment before. And nothing lands outside that directory: `tar` and `unzip` take no
//! path with `..` in it and none from the root, and for a zip file the names are read first
//! and looked at here as well.
//!
//! A tar, tgz or gz file is read by the worker and written to the program through a pipe,
//! so the worker knows how much of it is done, and the program ends when the worker does.
//! `unzip` must open a zip file itself, since it reads it from its end. It writes a line for
//! each item, which is how the worker counts, and it ends at its next line when the worker
//! is gone.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, ExitCode, Stdio};

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Line};
use crate::worker::archive::{
    kind_of, not_started, remove_unfinished, tool, ArchiveKind, Complaints, ENDINGS_IN_WORDS, PIECE,
};
use crate::worker::copy_tree::PARTIAL_ENDING;
use crate::worker::failure_from;
use crate::worker::progress::Reporter;

/// How an unpacking ended that did not end well.
enum Ended {
    /// Nobody reads the worker's lines any more. What was unpacked by then stays.
    Stopped,
    /// It failed, for the reason in the text. What was unpacked by then is removed.
    Failed(String),
}

/// Unpacks the archive called `name` in `directory` as `new_name` there, writing a `Total`
/// line, `Progress` lines, and then one `Extracted` line with where the unpacked items are.
/// For a zip file the total and the progress count items; for the other kinds they count
/// the bytes of the archive that were read. One `Error` line instead when a name is not one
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

/// Unpacks the zip file at `archive`, called `name`, into a new directory at `partial`. The
/// names in it are read first: there is the number of items to count towards, and an
/// archive with a name that leads out of the directory is not unpacked at all.
fn unzip(
    name: &str,
    archive: &AbsolutePath,
    partial: &AbsolutePath,
    output: &mut dyn Write,
) -> Result<(), Ended> {
    // `-Z1` lists the names alone, one to a line.
    let listed = tool("unzip")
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
    let said_total = write_line(
        output,
        &Line::Total {
            items: total,
            bytes: 0,
        },
    );
    if said_total.is_err() {
        return Err(Ended::Stopped);
    }
    fs::create_dir(partial.as_path()).map_err(|error| cannot_make(partial, &error))?;
    // `-n` never writes over a file, which also keeps unzip from asking what to do when two
    // items of the archive have one name. `-P ""` is an empty password, which keeps it from
    // asking for one: an archive that needs a password then fails, and says so.
    let mut child = tool("unzip")
        .args(["-n", "-P", ""])
        .arg(archive.as_path())
        .arg("-d")
        .arg(partial.as_path())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| Ended::Failed(not_started("unzip", &error)))?;
    let complaints = child.stderr.take().map(Complaints::listen);
    let mut reporter = Reporter::new(output);
    let mut items = 0u64;
    if let Some(lines) = child.stdout.take() {
        for line in BufReader::new(lines).split(b'\n') {
            let Ok(line) = line else { break };
            if says_an_item_was_unpacked(&line) {
                items += 1;
            }
            if !reporter.report(items.min(total), 0) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Ended::Stopped);
            }
        }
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

/// Whether a line unzip wrote says that it unpacked an item: it begins with what was done
/// to the item, after blanks.
fn says_an_item_was_unpacked(line: &[u8]) -> bool {
    let text = String::from_utf8_lossy(line);
    let text = text.trim_start();
    ["inflating:", "extracting:", "creating:", "linking:"]
        .iter()
        .any(|done| text.starts_with(done))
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
    fn the_lines_of_unzip_that_name_an_item_are_counted() {
        for counted in [
            "   creating: /x/photos.partial/d",
            " extracting: /x/photos.partial/d/a.txt  ",
            "  inflating: /x/photos.partial/b.txt  ",
            "    linking: /x/photos.partial/link  -> d/a.txt ",
        ] {
            assert!(says_an_item_was_unpacked(counted.as_bytes()), "{counted}");
        }
        for other in [
            "Archive:  /x/photos.zip",
            "finishing deferred symbolic links:",
            "  /x/photos.partial/link -> d/a.txt",
            "",
        ] {
            assert!(!says_an_item_was_unpacked(other.as_bytes()), "{other}");
        }
    }
}
