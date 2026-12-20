//! `Search`: the items below a directory whose name has a text, or the lines of the files
//! there that have it. It only reads.
//!
//! The worker does the looking around itself and has another program do the matching:
//! ripgrep (`rg`) when it is installed, the system's `grep` otherwise. That program never
//! opens a file. It is started once, as a filter: the worker writes it lines, and it writes
//! back which of them have the text. For a search in names the lines are the names of the
//! items, one directory after another. For a search in content they are the lines of the
//! files, one file after another. The worker notes at which line each directory or file
//! began, and so knows where a find belongs.
//!
//! Having the worker do the reading keeps three things in its hands. What is searched is the
//! same with either program: every level below the directory, hidden items too, no link
//! followed, no file that is not text, and nothing whose content is still in the cloud,
//! which reading would fetch. The matching program ends when the worker does, because the
//! lines stop coming: a search that is stopped leaves nothing running. And both programs
//! answer in the same form, `LINE:NAME` for names and `LINE:BYTE:FOUND` for content, so one
//! reading of their answer serves both.
//!
//! Directories are gone through level by level, the nearest first, so the finds near the
//! top come before those deep down. A file counts as text when its first bytes hold no zero
//! byte. After `MOST_HITS` finds the search stops and says that there may be more.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::path::AbsolutePath;
use crate::protocol::{
    write_line, EntryKind, FailureKind, HitPlace, Line, SearchAs, SearchEngine, SearchIn,
};
use crate::worker::failure_from;
use crate::worker::measure::in_the_cloud;

/// How many finds a search gives before it stops.
pub const MOST_HITS: u64 = 1000;

/// How often a `Progress` line goes out.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// How many bytes of a file are read at a time.
const CHUNK: usize = 64 * 1024;

/// How many of a file's first bytes are looked at for a zero byte, which text does not have.
const LOOKED_AT_FOR_ZERO: usize = 8192;

/// How many characters of a line are shown before a find, and how many after it.
const SHOWN_BEFORE: usize = 40;
const SHOWN_AFTER: usize = 120;

/// How many characters of the find itself are shown.
const SHOWN_OF_FIND: usize = 120;

/// The most bytes a character takes in UTF-8, by which the counts of characters above are
/// turned into bytes to read.
const BYTES_OF_A_CHARACTER: usize = 4;

/// The program that does the matching, and where it is.
#[derive(Clone, Debug)]
pub struct Matcher {
    /// Which program it is.
    pub engine: SearchEngine,
    /// The file to start.
    program: PathBuf,
}

impl Matcher {
    /// ripgrep when it is installed, the system's grep otherwise, `None` when neither is.
    pub fn find() -> Option<Matcher> {
        Matcher::ripgrep().or_else(Matcher::grep)
    }

    /// ripgrep, where it is installed: in a directory of `PATH`, or in one of the places a
    /// package manager puts it, since the Commander may be started with a short `PATH`.
    pub fn ripgrep() -> Option<Matcher> {
        let mut places = directories_of_path();
        places.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
        if let Some(home) = std::env::var_os("HOME") {
            places.push(Path::new(&home).join(".cargo/bin"));
        }
        let program = places
            .iter()
            .map(|place| place.join("rg"))
            .find(|file| file.is_file())?;
        Some(Matcher {
            engine: SearchEngine::Ripgrep,
            program,
        })
    }

    /// The system's grep: the one the system comes with, before another of that name in
    /// `PATH`.
    pub fn grep() -> Option<Matcher> {
        let mut places: Vec<PathBuf> = ["/usr/bin", "/bin"].map(PathBuf::from).to_vec();
        places.extend(directories_of_path());
        let program = places
            .iter()
            .map(|place| place.join("grep"))
            .find(|file| file.is_file())?;
        Some(Matcher {
            engine: SearchEngine::Grep,
            program,
        })
    }

    /// The command that reads lines and writes which of them have `text`: `LINE:NAME` for a
    /// search in names, where a whole line is a name, and `LINE:BYTE:FOUND` for a search in
    /// content, once for each find on a line, `BYTE` being where the find begins, counted
    /// from the first byte the command read.
    ///
    /// Both programs are told to take every byte as text, since the worker has chosen what
    /// is text, to tell capital letters from small ones, and to use no colors. ripgrep is
    /// kept from reading the user's settings for it, and grep from the settings it takes
    /// from the environment. ripgrep is also told to take the bytes as they are: left to
    /// itself it drops a byte-order mark at the start, and counts the bytes without it.
    fn command(&self, text: &str, looks_in: SearchIn, reads_as: SearchAs) -> Command {
        let mut command = Command::new(&self.program);
        let in_content = looks_in == SearchIn::Content;
        match self.engine {
            SearchEngine::Ripgrep => {
                command.args([
                    "--no-config",
                    "--text",
                    "--case-sensitive",
                    "--color",
                    "never",
                ]);
                command.args(["--encoding", "none"]);
                command.args(["--no-filename", "--no-heading", "--line-number"]);
                if in_content {
                    command.args(["--byte-offset", "--only-matching"]);
                }
                if reads_as == SearchAs::Exact {
                    command.arg("--fixed-strings");
                }
                // "-" is the standard input.
                command.arg("-e").arg(text).arg("-");
            }
            SearchEngine::Grep => {
                command.args(["-a", "--color=never", "-n"]);
                if in_content {
                    command.args(["-b", "-o"]);
                }
                command.arg(if reads_as == SearchAs::Exact {
                    "-F"
                } else {
                    "-E"
                });
                command.arg("-e").arg(text);
                for setting in ["GREP_OPTIONS", "GREP_COLOR", "GREP_COLORS"] {
                    command.env_remove(setting);
                }
            }
        }
        command
    }

    /// Why the program does not take `text` as a regular expression, in its own words, or
    /// `None` when it does. It is asked by matching against nothing, which ends at once.
    fn refuses(&self, text: &str) -> Option<String> {
        let asked = self
            .command(text, SearchIn::Names, SearchAs::Regex)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        let answer = match asked {
            Ok(answer) => answer,
            Err(error) => return Some(crate::worker::reason_of(&error)),
        };
        // 0 is a find and 1 is none: either way the expression was understood.
        if matches!(answer.status.code(), Some(0) | Some(1)) {
            return None;
        }
        Some(last_words_of(&String::from_utf8_lossy(&answer.stderr)))
    }
}

/// The directories of the `PATH` this process has.
fn directories_of_path() -> Vec<PathBuf> {
    match std::env::var_os("PATH") {
        Some(path) => std::env::split_paths(&path).collect(),
        None => Vec::new(),
    }
}

/// The last line a program wrote about an error, without the name it puts before it:
/// "unclosed group" of "rg: regex parse error: … error: unclosed group".
fn last_words_of(written: &str) -> String {
    let last = written.lines().rev().find(|line| !line.trim().is_empty());
    let mut words = last.unwrap_or("it gave no reason").trim();
    for before in ["rg: ", "grep: ", "error: "] {
        words = words.strip_prefix(before).unwrap_or(words);
    }
    words.to_string()
}

/// What the lines from `first_line` on are: the names of what is in the directory `path`,
/// or the lines of the file `path`.
struct Fed {
    /// The number the matching program has for the first of these lines.
    first_line: u64,
    /// How many bytes the matching program was written before these lines.
    first_byte: u64,
    /// The directory, or the file.
    path: PathBuf,
}

/// One line of the matching program's answer.
#[derive(Debug, PartialEq, Eq)]
struct Matched {
    /// The number of the line that has the text, among all the lines it was written.
    line: u64,
    /// Where the find begins, in bytes from the first byte it was written; only a search
    /// in content has it.
    byte: Option<u64>,
    /// The name, for a search in names; the text that was found, for one in content.
    text: Vec<u8>,
}

/// What the two threads beside the main one tell it. A `Fed` is sent before the lines it is
/// about are written, so it is there before any find in them.
enum Event {
    /// These lines are written next.
    Fed(Fed),
    /// So many names or files were gone through, and so many bytes written.
    Progress { items: u64, bytes: u64 },
    /// The matching program has a find.
    Matched(Matched),
}

/// How much a search went through.
#[derive(Default)]
struct Reach {
    /// The names looked at, or the files read.
    searched: u64,
    /// The directories that could not be read, or were not because they are in the cloud.
    unread: u64,
}

/// Searches below `directory` for `text`, with the matching program this machine has.
/// Writes `Progress` lines, a `Hit` line for each find, and then a `Searched` line; or one
/// `Error` line when the search cannot be made. The exit code is not zero after an error,
/// and when a line cannot be written, which ends the search.
pub fn search(
    directory: &AbsolutePath,
    text: &str,
    looks_in: SearchIn,
    reads_as: SearchAs,
    output: &mut dyn Write,
) -> ExitCode {
    let Some(matcher) = Matcher::find() else {
        let line = Line::error(
            FailureKind::Other,
            "cannot search: neither ripgrep (rg) nor grep is installed",
        );
        return end_with_error(output, &line);
    };
    search_with(&matcher, directory, text, looks_in, reads_as, output)
}

/// Searches as `search` does, with the matching program `matcher`.
pub fn search_with(
    matcher: &Matcher,
    directory: &AbsolutePath,
    text: &str,
    looks_in: SearchIn,
    reads_as: SearchAs,
    output: &mut dyn Write,
) -> ExitCode {
    let engine = matcher.engine.name();
    if text.is_empty() {
        let line = Line::error(FailureKind::Other, "cannot search for nothing");
        return end_with_error(output, &line);
    }
    // The matching program takes a line break in what it looks for as two things to find.
    if text.contains(['\n', '\r', '\0']) {
        let message = "cannot search for a text with a line break in it";
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }
    if let Err(error) = fs::read_dir(directory.as_path()) {
        return end_with_error(output, &failure_from(&error, "open", directory));
    }
    if reads_as == SearchAs::Regex {
        if let Some(reason) = matcher.refuses(text) {
            let message = format!("{engine} does not take this regular expression: {reason}");
            return end_with_error(output, &Line::error(FailureKind::Other, message));
        }
    }
    let started = matcher
        .command(text, looks_in, reads_as)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(error) => {
            let reason = crate::worker::reason_of(&error);
            let message = format!("cannot start {engine}: {reason}");
            return end_with_error(output, &Line::error(FailureKind::Other, message));
        }
    };
    let (Some(lines_in), Some(answer_out)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        let message = format!("cannot talk to {engine}");
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    };

    // One thread goes through the directories and writes the matching program its lines,
    // one reads what it answers, and this one writes the lines of the protocol.
    let (events, received) = mpsc::channel::<Event>();
    let stop = Arc::new(AtomicBool::new(false));
    let top = directory.as_path().to_path_buf();
    let feeding = {
        let (events, stop) = (events.clone(), Arc::clone(&stop));
        thread::spawn(move || Feeder::new(lines_in, events, stop).feed(&top, looks_in))
    };
    let reading = thread::spawn(move || read_answer(answer_out, looks_in, &events));

    // What the matching program was written and may still have a find in.
    let mut fed: VecDeque<Fed> = VecDeque::new();
    let mut hits = 0u64;
    let mut cut_short = false;
    let mut can_write = true;
    // In content, the line of the last find, by the number the matching program has for
    // it: a line with the text twice is one find.
    let mut last_line: Option<u64> = None;
    // The loop ends when both threads have ended, and with them the ways to send here.
    for event in received {
        // After the stop the threads are only waited for.
        if stop.load(Relaxed) {
            continue;
        }
        let line = match event {
            Event::Fed(lines) => {
                fed.push_back(lines);
                None
            }
            Event::Progress { items, bytes } => Some(Line::Progress { items, bytes }),
            Event::Matched(matched) => hit_of(&mut fed, &matched, looks_in, &mut last_line),
        };
        let Some(line) = line else { continue };
        let is_hit = matches!(line, Line::Hit { .. });
        can_write = write_line(output, &line).is_ok();
        if can_write && is_hit {
            hits += 1;
            cut_short = hits == MOST_HITS;
        }
        if !can_write || cut_short {
            // Nobody reads the lines any more, or there are finds enough.
            stop.store(true, Relaxed);
            let _ = child.kill();
        }
    }
    let reach = feeding.join().unwrap_or_default();
    let _ = reading.join();
    let _ = child.wait();
    if !can_write {
        return ExitCode::FAILURE;
    }
    let answer = Line::Searched {
        engine: matcher.engine,
        searched: reach.searched,
        unread: reach.unread,
        hits,
        cut_short,
    };
    match write_line(output, &answer) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Writes `line`, which is an error, and gives the exit code for one.
fn end_with_error(output: &mut dyn Write, line: &Line) -> ExitCode {
    let _ = write_line(output, line);
    ExitCode::FAILURE
}

/// Goes through the directories and writes the matching program its lines.
struct Feeder {
    /// The matching program's standard input.
    lines_in: BufWriter<ChildStdin>,
    /// Where the main thread is told what is written.
    events: Sender<Event>,
    /// Set by the main thread when the search is to stop.
    stop: Arc<AtomicBool>,
    /// The number the matching program has for the line that is written next.
    next_line: u64,
    /// How many bytes were written so far.
    next_byte: u64,
    /// How much was gone through.
    reach: Reach,
    /// When the last `Progress` went out.
    last_progress: Instant,
    /// The bytes of a file that are read at a time.
    chunk: Vec<u8>,
}

/// Why the feeding ended before the last directory: the matching program takes no more
/// lines, or the search was stopped.
struct Ended;

impl Feeder {
    fn new(lines_in: ChildStdin, events: Sender<Event>, stop: Arc<AtomicBool>) -> Feeder {
        Feeder {
            lines_in: BufWriter::with_capacity(CHUNK, lines_in),
            events,
            stop,
            next_line: 1,
            next_byte: 0,
            reach: Reach::default(),
            last_progress: Instant::now(),
            chunk: vec![0; CHUNK],
        }
    }

    /// Goes through `top` and everything below it, level by level, and says how much it
    /// went through. Dropping the feeder at the end closes the matching program's input,
    /// which is how that program learns that there is no more.
    fn feed(mut self, top: &Path, looks_in: SearchIn) -> Reach {
        let mut waiting = VecDeque::from([top.to_path_buf()]);
        while let Some(directory) = waiting.pop_front() {
            if self
                .feed_directory(&directory, looks_in, &mut waiting)
                .is_err()
            {
                break;
            }
        }
        let _ = self.lines_in.flush();
        self.reach
    }

    /// Writes what one directory has to be matched, and puts the directories in it at the
    /// end of `waiting`. The items are gone through in the order of their names.
    fn feed_directory(
        &mut self,
        directory: &Path,
        looks_in: SearchIn,
        waiting: &mut VecDeque<PathBuf>,
    ) -> Result<(), Ended> {
        let Ok(read) = fs::read_dir(directory) else {
            self.reach.unread += 1;
            return Ok(());
        };
        let mut entries: Vec<fs::DirEntry> = read.filter_map(Result::ok).collect();
        entries.sort_by_key(fs::DirEntry::file_name);
        if looks_in == SearchIn::Names {
            self.feed_names(directory, &entries)?;
        }
        for entry in &entries {
            // Asked at every item, since many in a row may be passed over without a word
            // to the matching program: files that are not text.
            self.report()?;
            // What the entry itself is: a link to a directory is a link, and is not followed.
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                if in_the_cloud(&metadata) {
                    self.reach.unread += 1;
                } else {
                    waiting.push_back(entry.path());
                }
            } else if looks_in == SearchIn::Content && metadata.is_file() {
                let has_content = metadata.len() > 0 && !in_the_cloud(&metadata);
                if has_content {
                    self.feed_file(&entry.path())?;
                }
            }
        }
        // What is written is handed on now, so that a find is not held back by the next
        // directory, which may take long to read.
        self.lines_in.flush().map_err(|_| Ended)
    }

    /// Writes the names of what is in `directory`, one to a line. A name with a line break
    /// in it would be taken as two, and is left out.
    fn feed_names(&mut self, directory: &Path, entries: &[fs::DirEntry]) -> Result<(), Ended> {
        self.tell(Event::Fed(Fed {
            first_line: self.next_line,
            first_byte: self.next_byte,
            path: directory.to_path_buf(),
        }))?;
        for entry in entries {
            let name = entry.file_name();
            let name = name.as_bytes();
            if name.contains(&b'\n') {
                continue;
            }
            self.write(name)?;
            self.write(b"\n")?;
            self.next_line += 1;
            self.reach.searched += 1;
            self.report()?;
        }
        Ok(())
    }

    /// Writes the lines of the file at `path`, when it is text and can be read. A last line
    /// without a line break gets one, so that the next file begins on a line of its own.
    fn feed_file(&mut self, path: &Path) -> Result<(), Ended> {
        let Ok(mut file) = File::open(path) else {
            return Ok(());
        };
        let Ok(mut length) = file.read(&mut self.chunk) else {
            return Ok(());
        };
        let looked_at = &self.chunk[..length.min(LOOKED_AT_FOR_ZERO)];
        if length == 0 || looked_at.contains(&0) {
            return Ok(());
        }
        self.tell(Event::Fed(Fed {
            first_line: self.next_line,
            first_byte: self.next_byte,
            path: path.to_path_buf(),
        }))?;
        let mut ends_with_line_break = true;
        while length > 0 {
            // The chunk is taken out for the writing, which needs the whole feeder.
            let chunk = std::mem::take(&mut self.chunk);
            let written = self.write(&chunk[..length]);
            let line_breaks = chunk[..length]
                .iter()
                .filter(|byte| **byte == b'\n')
                .count();
            ends_with_line_break = chunk[length - 1] == b'\n';
            self.chunk = chunk;
            written?;
            self.next_line += line_breaks as u64;
            self.report()?;
            length = file.read(&mut self.chunk).unwrap_or(0);
        }
        if !ends_with_line_break {
            self.write(b"\n")?;
            self.next_line += 1;
        }
        self.reach.searched += 1;
        Ok(())
    }

    /// Writes bytes to the matching program and counts them.
    fn write(&mut self, bytes: &[u8]) -> Result<(), Ended> {
        self.lines_in.write_all(bytes).map_err(|_| Ended)?;
        self.next_byte += bytes.len() as u64;
        Ok(())
    }

    /// Tells the main thread something, and learns from it whether the search goes on.
    fn tell(&mut self, event: Event) -> Result<(), Ended> {
        if self.stop.load(Relaxed) {
            return Err(Ended);
        }
        self.events.send(event).map_err(|_| Ended)
    }

    /// Tells how far the search is, when it is time to, and learns whether the search goes
    /// on, each time it is asked.
    fn report(&mut self) -> Result<(), Ended> {
        if self.stop.load(Relaxed) {
            return Err(Ended);
        }
        if self.last_progress.elapsed() < PROGRESS_EVERY {
            return Ok(());
        }
        self.last_progress = Instant::now();
        self.tell(Event::Progress {
            items: self.reach.searched,
            bytes: self.next_byte,
        })
    }
}

/// Reads the matching program's answer, line by line, and hands each find on. It ends when
/// the program closes its output, or when nobody takes the finds any more.
fn read_answer(answer_out: ChildStdout, looks_in: SearchIn, events: &Sender<Event>) {
    let mut reader = BufReader::new(answer_out);
    let mut line = Vec::new();
    loop {
        line.clear();
        if !matches!(reader.read_until(b'\n', &mut line), Ok(length) if length > 0) {
            return;
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        let Some(matched) = matched_in(&line, looks_in) else {
            continue;
        };
        if events.send(Event::Matched(matched)).is_err() {
            return;
        }
    }
}

/// What one line of the matching program's answer says: `LINE:NAME` for a search in names,
/// `LINE:BYTE:FOUND` for one in content. `None` for a line that is not of that form, and
/// for a find of nothing, which a regular expression like `x*` makes at every place.
fn matched_in(answer: &[u8], looks_in: SearchIn) -> Option<Matched> {
    let (line, rest) = number_before_colon(answer)?;
    if looks_in == SearchIn::Names {
        return Some(Matched {
            line,
            byte: None,
            text: rest.to_vec(),
        });
    }
    let (byte, found) = number_before_colon(rest)?;
    if found.is_empty() {
        return None;
    }
    Some(Matched {
        line,
        byte: Some(byte),
        text: found.to_vec(),
    })
}

/// The number that `bytes` begin with, and what follows the colon after it.
fn number_before_colon(bytes: &[u8]) -> Option<(u64, &[u8])> {
    let colon = bytes.iter().position(|byte| *byte == b':')?;
    let number = std::str::from_utf8(&bytes[..colon]).ok()?.parse().ok()?;
    Some((number, &bytes[colon + 1..]))
}

/// The `Hit` line for a find, or `None` when there is none to write: the find is on a line
/// that has one already, or its path cannot be written as text. `fed` is what was written
/// to the matching program, in the order it was written, and `last_line` the line of the
/// last find in content.
///
/// The finds come in the order of the lines, so what was written before the lines of this
/// find has no find to come, and is taken out of `fed`: a search through very many files
/// keeps few of their paths.
fn hit_of(
    fed: &mut VecDeque<Fed>,
    matched: &Matched,
    looks_in: SearchIn,
    last_line: &mut Option<u64>,
) -> Option<Line> {
    // The lines of the find are those that began last at or before it.
    let index = fed
        .partition_point(|lines| lines.first_line <= matched.line)
        .checked_sub(1)?;
    fed.drain(..index);
    let lines = fed.front()?;
    if looks_in == SearchIn::Names {
        let path = lines.path.join(OsStr::from_bytes(&matched.text));
        let kind = match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => EntryKind::Dir,
            Ok(metadata) if metadata.is_file() => EntryKind::File,
            _ => EntryKind::Other,
        };
        return Some(Line::Hit {
            path: AbsolutePath::from_resolved(&path)?,
            kind,
            place: None,
        });
    }
    if *last_line == Some(matched.line) {
        return None;
    }
    *last_line = Some(matched.line);
    let line = matched.line - lines.first_line + 1;
    let byte = matched.byte?.checked_sub(lines.first_byte)?;
    let (before, found, after) = around_in_file(&lines.path, byte, &matched.text);
    Some(Line::Hit {
        path: AbsolutePath::from_resolved(&lines.path)?,
        kind: EntryKind::File,
        place: Some(Box::new(HitPlace {
            line,
            before,
            matched: found,
            after,
        })),
    })
}

/// What stands around a find in the file at `path`: the end of its line before the find,
/// the find, and the start of its line after it. `byte` is where the find begins in the
/// file and `found` what was found. When the file cannot be read any more, or holds
/// something else there by now, the find stands alone.
fn around_in_file(path: &Path, byte: u64, found: &[u8]) -> (String, String, String) {
    let alone = || {
        (
            String::new(),
            shown(found, SHOWN_OF_FIND, Cut::AtEnd),
            String::new(),
        )
    };
    let before = (SHOWN_BEFORE * BYTES_OF_A_CHARACTER) as u64;
    let after = SHOWN_AFTER * BYTES_OF_A_CHARACTER;
    let from = byte.saturating_sub(before);
    // Where the find begins among the bytes that are read.
    let at = (byte - from) as usize;
    let mut around = vec![0; at + found.len() + after];
    let Ok(mut file) = File::open(path) else {
        return alone();
    };
    if file.seek(SeekFrom::Start(from)).is_err() {
        return alone();
    }
    let mut length = 0;
    while length < around.len() {
        match file.read(&mut around[length..]) {
            Ok(0) | Err(_) => break,
            Ok(more) => length += more,
        }
    }
    around.truncate(length);
    if around.get(at..at + found.len()) != Some(found) {
        return alone();
    }
    excerpt(&around, at, found.len())
}

/// Which end of a text is cut when it is longer than what is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// The start: the end of the text is kept.
    AtStart,
    /// The end: the start of the text is kept.
    AtEnd,
}

/// The three parts of a find as they are shown, from the bytes `around` it: what is on its
/// line before it, the find itself, which begins at `at` and is `length` bytes long, and
/// what is on its line after it. Each part is cut to the characters that are shown, with an
/// ellipsis where it was cut. The line is not shown from an indent on, nor to spaces at its
/// end.
fn excerpt(around: &[u8], at: usize, length: usize) -> (String, String, String) {
    let is_line_break = |byte: &u8| *byte == b'\n' || *byte == b'\r';
    let end = (at + length).min(around.len());
    let before = &around[..at.min(end)];
    let before = match before.iter().rposition(is_line_break) {
        Some(line_break) => &before[line_break + 1..],
        None => before,
    };
    let after = &around[end..];
    let after = match after.iter().position(is_line_break) {
        Some(line_break) => &after[..line_break],
        None => after,
    };
    let before = shown(before, SHOWN_BEFORE, Cut::AtStart);
    let after = shown(after, SHOWN_AFTER, Cut::AtEnd);
    (
        before.trim_start().to_string(),
        shown(&around[at.min(end)..end], SHOWN_OF_FIND, Cut::AtEnd),
        after.trim_end().to_string(),
    )
}

/// Bytes as the text that is shown: at most `most` characters, cut at one end with an
/// ellipsis there, and with a space for every character that does not print, as a tab.
/// Bytes that are not UTF-8 show as the character that stands for such.
fn shown(bytes: &[u8], most: usize, cut: Cut) -> String {
    let text = String::from_utf8_lossy(bytes);
    let characters: Vec<char> = text
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    if characters.len() <= most {
        return characters.into_iter().collect();
    }
    match cut {
        Cut::AtStart => {
            let kept = &characters[characters.len() - most..];
            std::iter::once('…').chain(kept.iter().copied()).collect()
        }
        Cut::AtEnd => {
            let kept = &characters[..most];
            kept.iter().copied().chain(std::iter::once('…')).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_of_the_matching_program_is_read_by_its_form() {
        assert_eq!(
            matched_in(b"12:notes: old.md", SearchIn::Names),
            Some(Matched {
                line: 12,
                byte: None,
                text: b"notes: old.md".to_vec(),
            })
        );
        assert_eq!(
            matched_in(b"3:40:Error: full", SearchIn::Content),
            Some(Matched {
                line: 3,
                byte: Some(40),
                text: b"Error: full".to_vec(),
            })
        );
        // A find of nothing is none, and so is a line of another form.
        assert_eq!(matched_in(b"1:0:", SearchIn::Content), None);
        assert_eq!(matched_in(b"Binary file matches", SearchIn::Content), None);
        assert_eq!(matched_in(b"3:x:Error", SearchIn::Content), None);
        assert_eq!(matched_in(b"", SearchIn::Names), None);
    }

    #[test]
    fn a_find_is_shown_with_what_stands_around_it_on_its_line() {
        let around = b"first line\n    let total = count_errors(log);  \nnext";
        let at = around.iter().position(|byte| *byte == b'c').unwrap();
        assert_eq!(
            excerpt(around, at, "count_errors".len()),
            (
                "let total = ".into(),
                "count_errors".into(),
                "(log);".into()
            )
        );
        // A tab shows as a space, and bytes that are not text as the character for such.
        assert_eq!(
            excerpt(b"a\tb\xFFfind", 4, 4),
            ("a b\u{FFFD}".into(), "find".into(), String::new())
        );
        // A long line is cut on both sides, with an ellipsis where it was cut.
        let long = format!(
            "{}FIND{}",
            "b".repeat(SHOWN_BEFORE + 60),
            "a".repeat(SHOWN_AFTER + 60)
        );
        let (before, found, after) = excerpt(long.as_bytes(), SHOWN_BEFORE + 60, 4);
        assert_eq!(before, format!("…{}", "b".repeat(SHOWN_BEFORE)));
        assert_eq!(found, "FIND");
        assert_eq!(after, format!("{}…", "a".repeat(SHOWN_AFTER)));
        // So is a long find.
        let (_, found, _) = excerpt("x".repeat(500).as_bytes(), 0, 500);
        assert_eq!(found, format!("{}…", "x".repeat(SHOWN_OF_FIND)));
    }

    #[test]
    fn the_last_words_of_a_program_are_its_reason() {
        let ripgrep = "rg: regex parse error:\n    (?:a()\n    ^\nerror: unclosed group\n";
        assert_eq!(last_words_of(ripgrep), "unclosed group");
        assert_eq!(
            last_words_of("grep: parentheses not balanced\n"),
            "parentheses not balanced"
        );
        assert_eq!(last_words_of("\n"), "it gave no reason");
    }
}
