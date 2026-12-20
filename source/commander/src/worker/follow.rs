//! Following a file: its end, and then what is added to it, for as long as somebody reads.
//! It only reads.
//!
//! The worker looks at the file five times a second, and writes at least one `Followed` line
//! for every look: with the bytes that came since the look before, or with none. A line for
//! every look is how the reader tells a file that nothing is written to from a disk that
//! does not answer: while the disk answers, the lines keep coming.
//!
//! The worker never has a result. It ends when a line does not go out, which is when nobody
//! reads any more, or with an `Error` line when the file cannot be read.
//!
//! A file that is followed is often a log, and logs are rotated, so the worker goes by the
//! name and not only by the file it opened:
//!
//! - The file got shorter than what was read of it: it was emptied, and is begun again.
//! - Another file has the name: what was still written to the old file goes out first, then
//!   the new one is begun.
//! - Nothing has the name: the old file stays open, since the program that writes it may go
//!   on writing, and the worker waits for the name to come back.
//!
//! To begin a file is to send its last `BEGINS_WITH` bytes, from the first whole line in
//! them; a shorter file is sent whole.

use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use crate::base64::Base64Text;
use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, FollowChange, Line, MAX_PART};
use crate::worker::failure_from;

/// How long the worker rests between two looks at the file.
pub const LOOKS_EVERY: Duration = Duration::from_millis(200);

/// How much of a file is sent when it is begun: at most this many bytes, from its end.
pub const BEGINS_WITH: u64 = 64 * 1024;

/// Which file a file is, whatever it is called: the disk it is on, and its number there.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    device: u64,
    number: u64,
}

impl Identity {
    fn of(metadata: &Metadata) -> Identity {
        Identity {
            device: metadata.dev(),
            number: metadata.ino(),
        }
    }
}

/// The file that is read.
struct Reading {
    opened: File,
    identity: Identity,
    /// Where in the file the next read starts.
    position: u64,
}

/// Why a file was not opened.
enum NotOpened {
    /// Nothing has the name.
    NotThere(Line),
    /// Anything else: it is not a regular file, or the disk refused.
    Refused(Line),
}

/// Why the following ended.
enum Ended {
    /// A line did not go out: nobody reads any more.
    NobodyReads,
    /// The file cannot be followed any longer; the line says why.
    Failed(Line),
}

/// The following of the file called `path`.
struct Follower<'a> {
    path: &'a AbsolutePath,
    reading: Reading,
    /// Whether nothing had the name at the last look.
    gone: bool,
}

/// Follows `file` until nobody reads or it cannot be read, writing `Followed` lines to
/// `output`, and an `Error` line when it is the file that ends it.
pub fn follow(file: &AbsolutePath, output: &mut dyn Write) -> ExitCode {
    let ended = match Follower::begin(file, output) {
        Ok(mut follower) => loop {
            thread::sleep(LOOKS_EVERY);
            if let Err(ended) = follower.look(output) {
                break ended;
            }
        },
        Err(ended) => ended,
    };
    if let Ended::Failed(line) = ended {
        let _ = write_line(output, &line);
    }
    ExitCode::FAILURE
}

impl<'a> Follower<'a> {
    /// Opens the file and writes its beginning.
    fn begin(path: &'a AbsolutePath, output: &mut dyn Write) -> Result<Follower<'a>, Ended> {
        let reading = match open_regular(path) {
            Ok(reading) => reading,
            Err(NotOpened::NotThere(line)) | Err(NotOpened::Refused(line)) => {
                return Err(Ended::Failed(line))
            }
        };
        let mut follower = Follower {
            path,
            reading,
            gone: false,
        };
        follower.write_beginning(None, output)?;
        Ok(follower)
    }

    /// One look: finds out which file has the name now, and writes what there is to tell.
    fn look(&mut self, output: &mut dyn Write) -> Result<(), Ended> {
        let found = match fs::metadata(self.path.as_path()) {
            Ok(metadata) => Some(metadata),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(Ended::Failed(failure_from(&error, "read", self.path))),
        };
        let Some(metadata) = found else {
            return self.look_without_the_name(output);
        };
        if !metadata.is_file() {
            return Err(Ended::Failed(not_a_regular_file(self.path)));
        }
        if Identity::of(&metadata) == self.reading.identity {
            // The file that is read has the name, as before or again.
            let change = self.gone.then_some(FollowChange::Back);
            self.gone = false;
            return self.write_added(change, output);
        }
        // Another file has the name.
        match open_regular(self.path) {
            Ok(new) => {
                // What was still written to the old file goes out before the new one starts.
                self.write_added(None, output)?;
                self.reading = new;
                self.gone = false;
                self.write_beginning(Some(FollowChange::Replaced), output)
            }
            // It went away between the two looks at the name.
            Err(NotOpened::NotThere(_)) => self.look_without_the_name(output),
            Err(NotOpened::Refused(line)) => Err(Ended::Failed(line)),
        }
    }

    /// A look when nothing has the name. The file that was opened is read on: a program that
    /// has it open may still write to it. The first such look says that the file is gone,
    /// after what was written to it until then.
    fn look_without_the_name(&mut self, output: &mut dyn Write) -> Result<(), Ended> {
        if self.gone {
            return self.write_added(None, output);
        }
        self.write_added(None, output)?;
        self.gone = true;
        self.write_added(Some(FollowChange::Gone), output)
    }

    /// Writes what the file has got since it was last read, in at least one line; the first
    /// line tells of `change`. A file that is shorter than what was read of it was emptied,
    /// and is begun again.
    fn write_added(
        &mut self,
        change: Option<FollowChange>,
        output: &mut dyn Write,
    ) -> Result<(), Ended> {
        let size = self.size()?;
        if size < self.reading.position {
            return self.write_beginning(Some(FollowChange::Emptied), output);
        }
        self.write_up_to(size, change, output)
    }

    /// Begins the file that is open: writes its last `BEGINS_WITH` bytes from the first
    /// whole line in them, or all of a shorter file. The first line tells of `change`.
    fn write_beginning(
        &mut self,
        change: Option<FollowChange>,
        output: &mut dyn Write,
    ) -> Result<(), Ended> {
        let size = self.size()?;
        self.reading.position = size.saturating_sub(BEGINS_WITH);
        if self.reading.position > 0 {
            let end = self.read(self.reading.position, BEGINS_WITH)?;
            self.reading.position += start_of_first_whole_line(&end) as u64;
        }
        self.write_up_to(size, change, output)
    }

    /// Writes the bytes from where the reading stands up to `size`, in lines of at most
    /// `MAX_PART` bytes, and one line with no bytes when there are none. The first line
    /// tells of `change`.
    fn write_up_to(
        &mut self,
        size: u64,
        change: Option<FollowChange>,
        output: &mut dyn Write,
    ) -> Result<(), Ended> {
        let mut change = change;
        loop {
            let offset = self.reading.position;
            let wanted = size.saturating_sub(offset).min(MAX_PART);
            let bytes = self.read(offset, wanted)?;
            let line = Line::Followed {
                change: change.take(),
                offset,
                size,
                data: Base64Text::encode(&bytes),
            };
            if write_line(output, &line).is_err() {
                return Err(Ended::NobodyReads);
            }
            self.reading.position += bytes.len() as u64;
            // A read that gives nothing ends it too: the file may have got shorter meanwhile.
            if bytes.is_empty() || self.reading.position >= size {
                return Ok(());
            }
        }
    }

    /// How large the file that is open is now.
    fn size(&self) -> Result<u64, Ended> {
        match self.reading.opened.metadata() {
            Ok(metadata) => Ok(metadata.len()),
            Err(error) => Err(Ended::Failed(failure_from(&error, "read", self.path))),
        }
    }

    /// Up to `most` bytes of the file that is open, from `offset`.
    fn read(&mut self, offset: u64, most: u64) -> Result<Vec<u8>, Ended> {
        let mut bytes = Vec::new();
        let opened = &mut self.reading.opened;
        let read = opened
            .seek(SeekFrom::Start(offset))
            .and_then(|_| opened.take(most).read_to_end(&mut bytes));
        match read {
            Ok(_) => Ok(bytes),
            Err(error) => Err(Ended::Failed(failure_from(&error, "read", self.path))),
        }
    }
}

/// Opens the regular file `path`, to be read from its start. Anything that is not a regular
/// file is refused before it is opened, so a named pipe cannot make the worker wait.
fn open_regular(path: &AbsolutePath) -> Result<Reading, NotOpened> {
    let refusal = |error: &std::io::Error| {
        let line = failure_from(error, "read", path);
        if error.kind() == ErrorKind::NotFound {
            NotOpened::NotThere(line)
        } else {
            NotOpened::Refused(line)
        }
    };
    let metadata = fs::metadata(path.as_path()).map_err(|error| refusal(&error))?;
    if !metadata.is_file() {
        return Err(NotOpened::Refused(not_a_regular_file(path)));
    }
    let opened = File::open(path.as_path()).map_err(|error| refusal(&error))?;
    // The file may have been replaced between the two looks, so it is the opened one that
    // says what it is.
    let metadata = opened.metadata().map_err(|error| refusal(&error))?;
    if !metadata.is_file() {
        return Err(NotOpened::Refused(not_a_regular_file(path)));
    }
    Ok(Reading {
        opened,
        identity: Identity::of(&metadata),
        position: 0,
    })
}

/// The `Error` line for a path that is something other than a regular file.
fn not_a_regular_file(path: &AbsolutePath) -> Line {
    Line::error(
        FailureKind::NotARegularFile,
        format!("not a regular file: {}", path.as_str()),
    )
}

/// How many bytes at the start of `bytes`, which were cut out of a file at any place, belong
/// to a line that started before them: those up to and with the first line break. Without a
/// line break in them it is only the rest of a character in UTF-8 that was cut in two, which
/// is at most three bytes.
fn start_of_first_whole_line(bytes: &[u8]) -> usize {
    if let Some(line_break) = bytes.iter().position(|&byte| byte == b'\n') {
        return line_break + 1;
    }
    let is_inside_a_character = |byte: &u8| byte & 0b1100_0000 == 0b1000_0000;
    bytes
        .iter()
        .take(3)
        .take_while(|byte| is_inside_a_character(byte))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_starts_after_the_line_it_fell_in() {
        assert_eq!(start_of_first_whole_line(b"lf of a line\nwhole\n"), 13);
        assert_eq!(start_of_first_whole_line(b"\nwhole\n"), 1);
        // The cut fell in the last line: nothing of it is whole.
        assert_eq!(start_of_first_whole_line(b"the rest\n"), 9);
    }

    #[test]
    fn a_cut_without_a_line_break_starts_at_a_whole_character() {
        assert_eq!(start_of_first_whole_line(b"no line break"), 0);
        assert_eq!(start_of_first_whole_line(b""), 0);
        // "é" is two bytes and "€" is three; the cut fell after the first byte of each.
        assert_eq!(start_of_first_whole_line(&"é".as_bytes()[1..]), 1);
        assert_eq!(start_of_first_whole_line(&"€uro".as_bytes()[1..]), 2);
        // Bytes that are no text are not skipped past the length of a character.
        assert_eq!(start_of_first_whole_line(&[0x80; 8]), 3);
    }
}
