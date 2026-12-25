//! `Insight`: what reading every byte of a file tells about it. The file is read through
//! once, a piece at a time, and everything is counted as the pieces come: the checksums, what
//! the file is by its content, what its text is made of, and what its bytes are made of.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::process::ExitCode;
use std::thread;

use crate::checksum;
use crate::path::AbsolutePath;
use crate::protocol::{
    write_line, ByteFacts, Checksums, Encoding, FailureKind, FileInsight, Line, Strings, TextFacts,
};
use crate::worker::failure_from;
use crate::worker::file_kind::{content_kind, HEAD};
use crate::worker::progress::Reporter;
use crate::worker::strip::StripCount;
use crate::worker::timeline::TimelineCount;

/// How many bytes are read at a time.
const PIECE: usize = 1024 * 1024;

/// How long a run of printable characters in bytes that are no text is at least, to count.
const SHORTEST_STRING: u64 = 6;
/// How many of those runs are kept, and how many characters of each.
const STRINGS_KEPT: usize = 40;
const LONGEST_STRING_KEPT: usize = 120;

/// Reads the regular file `file` through, writing `Progress` lines and then an `Insight`
/// line, or one `Error` line when it cannot be read. Anything that is not a regular file is
/// refused before it is opened, so a named pipe cannot make the worker wait. The exit code is
/// not zero after an error, and when a line cannot be written, which ends the reading.
pub fn insight(file: &AbsolutePath, output: &mut dyn Write) -> ExitCode {
    let mut opened = match open_regular_file(file) {
        Ok(opened) => opened,
        Err(line) => {
            let _ = write_line(output, &line);
            return ExitCode::FAILURE;
        }
    };
    let mut checksums = checksum::Running::start();
    let size = opened.metadata().map_or(0, |metadata| metadata.len());
    let mut facts = Facts::new(size);
    let mut piece = vec![0u8; PIECE];
    let mut bytes_read: u64 = 0;
    let mut reporter = Reporter::new(output);
    loop {
        let length = match opened.read(&mut piece) {
            Ok(0) => break,
            Ok(length) => length,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => {
                let _ = write_line(reporter.output, &failure_from(&error, "read", file));
                return ExitCode::FAILURE;
            }
        };
        let bytes = &piece[..length];
        // The checksums are most of the work, and are worked out beside the counting.
        thread::scope(|scope| {
            scope.spawn(|| checksums.take(bytes));
            facts.take(bytes);
        });
        bytes_read += length as u64;
        if !reporter.report(0, bytes_read) {
            return ExitCode::FAILURE;
        }
    }
    let name = file.file_name().unwrap_or_default();
    let line = Line::Insight {
        path: file.clone(),
        size: bytes_read,
        insight: Box::new(facts.finish(checksums.finish(), name)),
    };
    match write_line(reporter.output, &line) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Opens `file` for reading when it is a regular file, and says why not otherwise.
fn open_regular_file(file: &AbsolutePath) -> Result<File, Line> {
    let not_regular = || {
        Line::error(
            FailureKind::NotARegularFile,
            format!("not a regular file: {}", file.as_str()),
        )
    };
    let metadata =
        fs::metadata(file.as_path()).map_err(|error| failure_from(&error, "read", file))?;
    if !metadata.is_file() {
        return Err(not_regular());
    }
    let opened = File::open(file.as_path()).map_err(|error| failure_from(&error, "read", file))?;
    // The file may have been replaced between the two looks.
    match opened.metadata() {
        Ok(handle) if handle.is_file() => Ok(opened),
        Ok(_) => Err(not_regular()),
        Err(error) => Err(failure_from(&error, "read", file)),
    }
}

/// What is counted of a file while its bytes come.
struct Facts {
    /// The first bytes of the file, which say what kind of file it is.
    head: Vec<u8>,
    /// How often each value of a byte occurred.
    histogram: [u64; 256],
    /// The bytes read as UTF-8, as far as they are.
    utf8: Utf8Reader,
    /// What is counted of the text they make.
    text: TextCount,
    /// The dates in the lines of that text.
    timeline: TimelineCount,
    /// What the parts of the file are.
    strip: StripCount,
    /// The runs of printable characters among the bytes.
    strings: StringsCount,
}

impl Facts {
    /// Nothing counted yet, of a file that has `size` bytes as the disk says.
    fn new(size: u64) -> Facts {
        Facts {
            head: Vec::new(),
            histogram: [0; 256],
            utf8: Utf8Reader::default(),
            text: TextCount::default(),
            timeline: TimelineCount::default(),
            strip: StripCount::new(size),
            strings: StringsCount::default(),
        }
    }

    /// Takes the next bytes of the file.
    fn take(&mut self, bytes: &[u8]) {
        if self.head.len() < HEAD {
            let wanted = (HEAD - self.head.len()).min(bytes.len());
            self.head.extend_from_slice(&bytes[..wanted]);
        }
        for byte in bytes {
            self.histogram[usize::from(*byte)] += 1;
        }
        self.strings.take(bytes);
        self.strip.take(bytes);
        // Bytes that are no UTF-8, or hold a zero, are no text that is counted here: once
        // that is known, the text is not read on.
        if !self.utf8.broken && self.histogram[0] == 0 {
            let (text, timeline) = (&mut self.text, &mut self.timeline);
            self.utf8.take(bytes, |piece| {
                text.take(piece);
                timeline.take(piece);
            });
        }
    }

    /// How the bytes read as text. `in_utf8` says that all of them are UTF-8.
    fn encoding(&self, in_utf8: bool) -> Encoding {
        let begins_with = |mark: &[u8]| self.head.starts_with(mark);
        // The marks of UTF-32 begin as those of UTF-16 do, or with zeros, so they come first.
        if begins_with(&[0xff, 0xfe, 0, 0]) {
            return Encoding::Utf32LittleEndian;
        }
        if begins_with(&[0, 0, 0xfe, 0xff]) {
            return Encoding::Utf32BigEndian;
        }
        if begins_with(&[0xff, 0xfe]) {
            return Encoding::Utf16LittleEndian;
        }
        if begins_with(&[0xfe, 0xff]) {
            return Encoding::Utf16BigEndian;
        }
        if self.histogram[0] > 0 {
            return Encoding::NoText;
        }
        if in_utf8 {
            let beyond_ascii: u64 = self.histogram[0x80..].iter().sum();
            return if begins_with(&[0xef, 0xbb, 0xbf]) {
                Encoding::Utf8WithMark
            } else if beyond_ascii == 0 {
                Encoding::Ascii
            } else {
                Encoding::Utf8
            };
        }
        // No UTF-8. Text in an older encoding has bytes beyond ASCII, and of the control
        // characters only those that text holds: tab, line feed, form feed, carriage return
        // and escape.
        let is_of_text = |byte: usize| matches!(byte, 0x09 | 0x0a | 0x0c | 0x0d | 0x1b);
        let controls: u64 = (0..0x20usize)
            .filter(|byte| !is_of_text(*byte))
            .map(|byte| self.histogram[byte])
            .sum();
        if controls == 0 && self.histogram[0x7f] == 0 {
            Encoding::EightBit
        } else {
            Encoding::NoText
        }
    }

    /// What the bytes are made of.
    fn byte_facts(&self) -> ByteFacts {
        let all: u64 = self.histogram.iter().sum();
        // Shannon's entropy: for each value, how often it occurs times how many bits it
        // takes to say that it is this one.
        let entropy: f64 = self
            .histogram
            .iter()
            .filter(|count| **count > 0)
            .map(|count| {
                let share = *count as f64 / all as f64;
                -share * share.log2()
            })
            .sum();
        let printable: u64 = self.histogram[0x20..0x7f].iter().sum::<u64>()
            + self.histogram[0x09]
            + self.histogram[0x0a]
            + self.histogram[0x0d];
        ByteFacts {
            entropy,
            zeros: self.histogram[0],
            printable,
            different: self.histogram.iter().filter(|count| **count > 0).count() as u16,
            histogram: self.histogram.to_vec(),
        }
    }

    /// Everything that was found, once the last bytes have come. `name` is the name of the
    /// file, which is set against what the file is by its content.
    fn finish(self, checksums: Checksums, name: &str) -> FileInsight {
        let in_utf8 = self.utf8.finish();
        let encoding = self.encoding(in_utf8);
        let is_text = matches!(
            encoding,
            Encoding::Ascii | Encoding::Utf8 | Encoding::Utf8WithMark
        );
        let bytes = self.byte_facts();
        FileInsight {
            checksums,
            kind: content_kind(&self.head, is_text, name),
            encoding,
            text: is_text.then(|| self.text.finish()),
            bytes,
            strip: self.strip.finish(is_text),
            timeline: is_text.then(|| self.timeline.finish()).flatten(),
            strings: (encoding == Encoding::NoText).then(|| self.strings.finish()),
        }
    }
}

/// Reads bytes that come in pieces as UTF-8. A character may be cut by the end of a piece:
/// its first bytes are kept until the rest comes.
#[derive(Default)]
struct Utf8Reader {
    /// The first bytes of a character whose other bytes have not come yet.
    cut: Vec<u8>,
    /// Whether bytes came that are no UTF-8.
    broken: bool,
}

impl Utf8Reader {
    /// Takes the next bytes, and gives the text they make to `read`, in pieces.
    fn take(&mut self, mut bytes: &[u8], mut read: impl FnMut(&str)) {
        // A character that was cut is ended first, a byte at a time: it has four at most.
        while !self.cut.is_empty() && !bytes.is_empty() {
            self.cut.push(bytes[0]);
            bytes = &bytes[1..];
            match std::str::from_utf8(&self.cut) {
                Ok(character) => {
                    read(character);
                    self.cut.clear();
                }
                // Still cut: its next byte is wanted.
                Err(error) if error.error_len().is_none() => {}
                Err(_) => {
                    self.broken = true;
                    return;
                }
            }
        }
        match std::str::from_utf8(bytes) {
            Ok(text) => read(text),
            Err(error) => {
                let (good, rest) = bytes.split_at(error.valid_up_to());
                read(std::str::from_utf8(good).unwrap_or_default());
                match error.error_len() {
                    // The bytes end inside a character.
                    None => self.cut = rest.to_vec(),
                    Some(_) => self.broken = true,
                }
            }
        }
    }

    /// Whether all the bytes were UTF-8, once the last of them have come: a character that
    /// is still cut then is none.
    fn finish(&self) -> bool {
        !self.broken && self.cut.is_empty()
    }
}

/// What is counted of a text while it comes.
#[derive(Default)]
struct TextCount {
    /// What is known so far. Its lines are counted at the end.
    facts: TextFacts,
    /// How many line feeds came.
    line_feeds: u64,
    /// Whether any character came, the mark at the start of a text aside.
    begun: bool,
    /// Whether the character before was no white space, so that a word is being read.
    in_word: bool,
    /// Whether the character before was a carriage return.
    after_carriage_return: bool,
    /// The line that is being read: how many characters it has, its first one, its last one
    /// and the one before that, and whether it holds anything but white space.
    length: u64,
    first: Option<char>,
    last: Option<char>,
    before_last: Option<char>,
    has_ink: bool,
}

impl TextCount {
    /// Takes the next piece of the text.
    fn take(&mut self, text: &str) {
        for character in text.chars() {
            // A byte-order mark at the very start is no character of the text.
            if !self.begun && character == '\u{feff}' {
                self.begun = true;
                continue;
            }
            self.begun = true;
            self.facts.characters += 1;
            if !character.is_ascii() {
                self.facts.beyond_ascii += 1;
            }
            if character.is_control() && !matches!(character, '\t' | '\n' | '\r') {
                self.facts.control_characters += 1;
            }
            if character.is_whitespace() {
                self.in_word = false;
            } else if !self.in_word {
                self.in_word = true;
                self.facts.words += 1;
            }
            // A carriage return stands alone unless a line feed follows it.
            if self.after_carriage_return && character != '\n' {
                self.facts.line_endings.cr += 1;
            }
            if character == '\n' {
                if self.after_carriage_return {
                    self.facts.line_endings.crlf += 1;
                } else {
                    self.facts.line_endings.lf += 1;
                }
                self.line_feeds += 1;
                self.end_line(self.after_carriage_return);
            } else {
                self.length += 1;
                if self.first.is_none() {
                    self.first = Some(character);
                }
                self.before_last = self.last;
                self.last = Some(character);
                if !character.is_whitespace() {
                    self.has_ink = true;
                }
            }
            self.after_carriage_return = character == '\r';
        }
    }

    /// Counts the line that was being read, and starts the next one. `after_carriage_return`
    /// says that its last character is the carriage return of its line break, which is no
    /// part of the line.
    fn end_line(&mut self, after_carriage_return: bool) {
        let (length, last) = if after_carriage_return {
            (self.length - 1, self.before_last)
        } else {
            (self.length, self.last)
        };
        self.facts.longest_line = self.facts.longest_line.max(length);
        if !self.has_ink {
            self.facts.blank_lines += 1;
        }
        if matches!(last, Some(' ' | '\t')) {
            self.facts.lines_ending_in_space += 1;
        }
        match self.first {
            Some('\t') => self.facts.lines_beginning_with_tab += 1,
            Some(' ') => self.facts.lines_beginning_with_space += 1,
            _ => {}
        }
        self.length = 0;
        self.first = None;
        self.last = None;
        self.before_last = None;
        self.has_ink = false;
    }

    /// What the text is made of, once all of it has come.
    fn finish(mut self) -> TextFacts {
        if self.after_carriage_return {
            self.facts.line_endings.cr += 1;
        }
        // Text after the last line feed is a line too.
        let open = self.length > 0;
        if open {
            self.end_line(false);
        }
        self.facts.lines = self.line_feeds + u64::from(open);
        self.facts.ends_with_line_break = self.facts.characters > 0 && !open;
        self.facts
    }
}

/// The runs of printable characters of ASCII among bytes, counted as the bytes come.
#[derive(Default)]
struct StringsCount {
    found: Strings,
    /// The run that is being read: how long it is, and its first characters.
    length: u64,
    kept: String,
}

impl StringsCount {
    fn take(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if (0x20..0x7f).contains(byte) {
                self.length += 1;
                if self.kept.len() < LONGEST_STRING_KEPT {
                    self.kept.push(char::from(*byte));
                }
            } else {
                self.end_run();
            }
        }
    }

    /// Counts the run that was being read when it is long enough, and starts the next one.
    fn end_run(&mut self) {
        if self.length >= SHORTEST_STRING {
            self.found.count += 1;
            if self.found.first.len() < STRINGS_KEPT {
                self.found.first.push(std::mem::take(&mut self.kept));
            }
        }
        self.length = 0;
        self.kept.clear();
    }

    fn finish(mut self) -> Strings {
        self.end_run();
        self.found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::LineEndings;

    /// What is found in `bytes` of a file called `name`, taken `piece` bytes at a time.
    fn found_in(bytes: &[u8], piece: usize, name: &str) -> FileInsight {
        let mut checksums = checksum::Running::start();
        let mut facts = Facts::new(bytes.len() as u64);
        for part in bytes.chunks(piece) {
            checksums.take(part);
            facts.take(part);
        }
        facts.finish(checksums.finish(), name)
    }

    #[test]
    fn a_text_is_counted_line_by_line() {
        let text = "one two\n\tthree  \n\n   \nlast line";
        let found = found_in(text.as_bytes(), 1000, "notes.txt");
        assert_eq!(found.encoding, Encoding::Ascii);
        assert_eq!(found.kind, None);
        assert_eq!(found.strings, None);
        assert_eq!(
            found.text,
            Some(TextFacts {
                lines: 5,
                words: 5,
                characters: 31,
                longest_line: 9,
                blank_lines: 2,
                lines_ending_in_space: 2,
                lines_beginning_with_tab: 1,
                lines_beginning_with_space: 1,
                beyond_ascii: 0,
                control_characters: 0,
                line_endings: LineEndings {
                    lf: 4,
                    crlf: 0,
                    cr: 0
                },
                ends_with_line_break: false,
            })
        );
    }

    #[test]
    fn the_carriage_return_of_a_line_break_is_no_part_of_its_line() {
        let found = found_in(b"ab \r\ncd\r\nef\n", 1000, "dos.txt");
        let text = found.text.unwrap();
        assert_eq!(
            text.line_endings,
            LineEndings {
                lf: 1,
                crlf: 2,
                cr: 0
            }
        );
        assert_eq!(text.lines, 3);
        assert_eq!(text.longest_line, 3);
        assert_eq!(text.lines_ending_in_space, 1);
        assert!(text.ends_with_line_break);
        // Carriage returns that stand alone are counted, and end no line.
        let old = found_in(b"ab\rcd\r", 1000, "old.txt").text.unwrap();
        assert_eq!(
            old.line_endings,
            LineEndings {
                lf: 0,
                crlf: 0,
                cr: 2
            }
        );
        assert_eq!(old.lines, 1);
        assert!(!old.ends_with_line_break);
    }

    #[test]
    fn the_pieces_a_file_comes_in_do_not_matter() {
        // Characters of two, three and four bytes, cut wherever a piece ends.
        let text = "søde ord\r\n日本語 \u{1f600}\nend\r\n";
        let whole = found_in(text.as_bytes(), 1000, "words.txt");
        assert_eq!(whole.encoding, Encoding::Utf8);
        let facts = whole.text.clone().unwrap();
        assert_eq!(facts.characters, 21);
        assert_eq!(facts.beyond_ascii, 5);
        assert_eq!(facts.words, 5);
        for piece in 1..8 {
            assert_eq!(
                found_in(text.as_bytes(), piece, "words.txt"),
                whole,
                "in pieces of {piece}"
            );
        }
    }

    #[test]
    fn how_the_bytes_read_as_text_is_told_from_the_bytes() {
        let encoding = |bytes: &[u8]| found_in(bytes, 1000, "file").encoding;
        assert_eq!(encoding(b"plain"), Encoding::Ascii);
        assert_eq!(encoding("caf\u{e9}".as_bytes()), Encoding::Utf8);
        assert_eq!(encoding(b"\xef\xbb\xbfplain"), Encoding::Utf8WithMark);
        assert_eq!(encoding(b"\xff\xfeh\x00i\x00"), Encoding::Utf16LittleEndian);
        assert_eq!(encoding(b"\xfe\xff\x00h\x00i"), Encoding::Utf16BigEndian);
        assert_eq!(
            encoding(b"\xff\xfe\x00\x00h\x00\x00\x00"),
            Encoding::Utf32LittleEndian
        );
        assert_eq!(
            encoding(b"\x00\x00\xfe\xff\x00\x00\x00h"),
            Encoding::Utf32BigEndian
        );
        // Latin-1: no UTF-8, and nothing that text does not hold.
        assert_eq!(encoding(b"caf\xe9\n"), Encoding::EightBit);
        assert_eq!(encoding(b"caf\xe9\x01"), Encoding::NoText);
        assert_eq!(encoding(b"plain\x00"), Encoding::NoText);
        // A character that the end of the file cuts is none.
        assert_eq!(encoding(b"caf\xc3"), Encoding::EightBit);
    }

    #[test]
    fn the_mark_at_the_start_of_a_text_is_no_character_of_it() {
        let text = found_in(b"\xef\xbb\xbfhi\n", 1, "marked.txt").text.unwrap();
        assert_eq!(text.characters, 3);
        assert_eq!(text.beyond_ascii, 0);
        assert_eq!(text.words, 1);
    }

    #[test]
    fn the_bytes_say_how_much_they_hold() {
        // Every value as often as any other: a byte holds all its 8 bits.
        let every: Vec<u8> = (0..=255u8).cycle().take(256 * 4).collect();
        let found = found_in(&every, 100, "noise.bin");
        assert_eq!(found.bytes.entropy, 8.0);
        assert_eq!(found.bytes.different, 256);
        assert_eq!(found.bytes.zeros, 4);
        assert_eq!(found.bytes.printable, 4 * (95 + 3));
        assert_eq!(found.bytes.histogram, vec![4u64; 256]);
        // One value alone says nothing, and two values as often as each other one bit.
        assert_eq!(found_in(b"aaaa", 100, "a").bytes.entropy, 0.0);
        assert_eq!(found_in(b"abab", 100, "a").bytes.entropy, 1.0);
        assert_eq!(found_in(b"", 100, "a").bytes.entropy, 0.0);
    }

    #[test]
    fn the_runs_of_characters_in_bytes_that_are_no_text_are_kept() {
        let mut bytes = b"\x00\x01short\x00a longer run\x02".to_vec();
        bytes.extend_from_slice(&[b'x'; 300]);
        let found = found_in(&bytes, 7, "program");
        assert_eq!(found.encoding, Encoding::NoText);
        assert_eq!(found.text, None);
        let strings = found.strings.unwrap();
        assert_eq!(strings.count, 2);
        assert_eq!(
            strings.first,
            vec!["a longer run".to_string(), "x".repeat(LONGEST_STRING_KEPT)]
        );
    }

    #[test]
    fn what_a_file_is_by_its_content_is_set_against_its_name() {
        let found = found_in(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR", 4, "photo.jpg");
        let kind = found.kind.unwrap();
        assert_eq!(kind.what, "a PNG image");
        assert_eq!(kind.name_fits, Some(false));
        // The checksums are those of the bytes.
        assert_eq!(
            found_in(b"abc", 2, "abc").checksums.md5,
            "900150983cd24fb0d6963f7d28e17f72"
        );
    }
}
