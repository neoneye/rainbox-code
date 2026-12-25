//! When the lines of a log were written: the date and time in each line, counted into bars of
//! equal length, with how many of the lines speak of an error.

use std::collections::BTreeMap;

use crate::protocol::Timeline;

/// The most bars there are, and the fewest seconds a bar may stand for, going up. Each step is
/// a multiple of the one before, so that bars can be put together into longer ones.
const MOST_BARS: i64 = 240;
const STEPS: [i64; 10] = [
    1,
    10,
    60,
    600,
    3600,
    6 * 3600,
    DAY,
    7 * DAY,
    28 * DAY,
    364 * DAY,
];
const DAY: i64 = 24 * 3600;
/// How many bars that hold something are kept while the lines come.
const BARS_KEPT: usize = 4096;
/// How much of the start of a line is looked at, and how far into it a date may begin.
const LINE_KEPT: usize = 1024;
const DATE_WITHIN: usize = 160;
/// After so many lines without one date, no more are looked for.
const LINES_TRIED: u64 = 10_000;
/// How many lines must have a date for the text to be a log, and one line in how many.
const FEWEST_DATED: u64 = 8;
const DATED_ONE_IN: u64 = 10;

/// The words that say an error, in lower case, beside those that end in "error" or "exception".
const ERROR_WORDS: [&str; 9] = [
    "err",
    "fatal",
    "critical",
    "crit",
    "panic",
    "severe",
    "emerg",
    "emergency",
    "traceback",
];

const MONTHS: [&[u8; 3]; 12] = [
    b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov", b"Dec",
];

/// A date with a time, as a line has it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    /// `None` when the line leaves it out, as syslog does.
    year: Option<i64>,
    month: i64,
    day: i64,
    /// The seconds since midnight.
    time: i64,
    /// Whether it is written as web servers do.
    of_web_server: bool,
}

/// Counts the lines of a text by their dates as the text comes.
#[derive(Default)]
pub struct TimelineCount {
    /// The start of the line that is being read.
    line: Vec<u8>,
    lines: u64,
    dated: u64,
    /// Whether any date had no year.
    without_year: bool,
    /// For dates without a year: how many years have passed since the first, and the month
    /// of the line before.
    years_passed: i64,
    month_before: i64,
    /// Which of `STEPS` a bar is long.
    step: usize,
    /// The bars that hold something, by their number since 1970: lines, and lines of errors.
    bars: BTreeMap<i64, (u64, u64)>,
}

impl TimelineCount {
    /// Takes the next piece of the text.
    pub fn take(&mut self, text: &str) {
        if self.gave_up() {
            return;
        }
        let mut pieces = text.as_bytes().split(|byte| *byte == b'\n');
        // The first piece goes on with the line before; each one after it begins a line.
        if let Some(first) = pieces.next() {
            self.keep(first);
        }
        for piece in pieces {
            self.end_line();
            if self.gave_up() {
                return;
            }
            self.keep(piece);
        }
    }

    fn gave_up(&self) -> bool {
        self.dated == 0 && self.lines >= LINES_TRIED
    }

    fn keep(&mut self, piece: &[u8]) {
        let room = LINE_KEPT - self.line.len();
        self.line.extend_from_slice(&piece[..piece.len().min(room)]);
    }

    fn end_line(&mut self) {
        self.lines += 1;
        if let Some(moment) = moment_in(&self.line) {
            let year = moment.year.unwrap_or_else(|| {
                self.without_year = true;
                // From December to January the year is another one. A line that is a little
                // out of order is not.
                if self.month_before - moment.month > 6 {
                    self.years_passed += 1;
                }
                self.month_before = moment.month;
                YEAR_OF_NONE + self.years_passed
            });
            let seconds = days_from_civil(year, moment.month, moment.day) * DAY + moment.time;
            self.dated += 1;
            let is_error = if moment.of_web_server {
                has_server_error(&self.line)
            } else {
                speaks_of_an_error(&self.line)
            };
            let bar = self
                .bars
                .entry(seconds.div_euclid(STEPS[self.step]))
                .or_default();
            bar.0 += 1;
            bar.1 += u64::from(is_error);
            while self.bars.len() > BARS_KEPT && self.step + 1 < STEPS.len() {
                self.lengthen();
            }
        }
        self.line.clear();
    }

    /// Puts the bars together into those of the next step.
    fn lengthen(&mut self) {
        let times = STEPS[self.step + 1] / STEPS[self.step];
        self.step += 1;
        for (number, (lines, errors)) in std::mem::take(&mut self.bars) {
            let bar = self.bars.entry(number.div_euclid(times)).or_default();
            bar.0 += lines;
            bar.1 += errors;
        }
    }

    /// The timeline, once all of the text has come; `None` when it is no log.
    pub fn finish(mut self) -> Option<Timeline> {
        if !self.line.is_empty() && !self.gave_up() {
            self.end_line();
        }
        if self.dated < FEWEST_DATED || self.dated * DATED_ONE_IN < self.lines {
            return None;
        }
        let (first, last) = loop {
            let first = *self.bars.first_key_value()?.0;
            let last = *self.bars.last_key_value()?.0;
            if last - first < MOST_BARS || self.step + 1 == STEPS.len() {
                break (first, last);
            }
            self.lengthen();
        };
        if first == last {
            return None;
        }
        let of = |number: i64| self.bars.get(&number).copied().unwrap_or_default();
        Some(Timeline {
            start: first * STEPS[self.step],
            step: STEPS[self.step] as u64,
            lines: (first..=last).map(|number| of(number).0).collect(),
            errors: (first..=last).map(|number| of(number).1).collect(),
            dated: self.dated,
            without_year: self.without_year,
        })
    }
}

/// The year that dates without one are counted in: a leap year, so that it has every date.
const YEAR_OF_NONE: i64 = 1972;

/// The first date with a time in the start of a line.
fn moment_in(line: &[u8]) -> Option<Moment> {
    let moment = moment_without_year(line).or_else(|| {
        (0..line.len().min(DATE_WITHIN))
            .filter(|at| line[*at].is_ascii_digit())
            .filter(|at| *at == 0 || !line[at - 1].is_ascii_digit())
            .find_map(|at| {
                let rest = &line[at..];
                moment_in_numbers(rest).or_else(|| moment_of_web_server(rest))
            })
    })?;
    let is_date = (1970..2200).contains(&moment.year.unwrap_or(YEAR_OF_NONE))
        && (1..=12).contains(&moment.month)
        && (1..=31).contains(&moment.day);
    is_date.then_some(moment)
}

/// The number of exactly `length` digits at `at`.
fn number(text: &[u8], at: usize, length: usize) -> Option<i64> {
    let digits = text.get(at..at + length)?;
    digits.iter().all(u8::is_ascii_digit).then(|| {
        digits
            .iter()
            .fold(0, |sum, digit| sum * 10 + i64::from(digit - b'0'))
    })
}

/// `1999-12-31 23:59:58`, also with `/` in the date, with a `T` before the time, and without
/// the seconds.
fn moment_in_numbers(text: &[u8]) -> Option<Moment> {
    let year = number(text, 0, 4)?;
    let between = *text.get(4)?;
    if !matches!(between, b'-' | b'/') || *text.get(7)? != between {
        return None;
    }
    if !matches!(text.get(10)?, b' ' | b'T' | b't' | b'_') {
        return None;
    }
    Some(Moment {
        year: Some(year),
        month: number(text, 5, 2)?,
        day: number(text, 8, 2)?,
        time: time_of_day(text, 11)?,
        of_web_server: false,
    })
}

/// `31/Dec/1999:23:59:58`.
fn moment_of_web_server(text: &[u8]) -> Option<Moment> {
    let day = number(text, 0, 2)?;
    let month = month_called(text.get(3..6)?)?;
    if text[2] != b'/' || *text.get(6)? != b'/' || *text.get(11)? != b':' {
        return None;
    }
    Some(Moment {
        year: Some(number(text, 7, 4)?),
        month,
        day,
        time: time_of_day(text, 12)?,
        of_web_server: true,
    })
}

/// `Dec 31 23:59:58` at the very start of a line, with a day under 10 as ` 9` or `09`.
fn moment_without_year(line: &[u8]) -> Option<Moment> {
    let month = month_called(line.get(0..3)?)?;
    let day = match line.get(4)? {
        b' ' => number(line, 5, 1)?,
        _ => number(line, 4, 2)?,
    };
    if line[3] != b' ' || *line.get(6)? != b' ' {
        return None;
    }
    Some(Moment {
        year: None,
        month,
        day,
        time: time_of_day(line, 7)?,
        of_web_server: false,
    })
}

fn month_called(name: &[u8]) -> Option<i64> {
    let at = MONTHS.iter().position(|month| month.as_slice() == name)?;
    Some(at as i64 + 1)
}

/// `23:59:58` or `23:59` at `at`, in seconds since midnight.
fn time_of_day(text: &[u8], at: usize) -> Option<i64> {
    let (hour, minute) = (number(text, at, 2)?, number(text, at + 3, 2)?);
    if text[at + 2] != b':' || hour > 23 || minute > 59 {
        return None;
    }
    let second = match text.get(at + 5) {
        Some(b':') => number(text, at + 6, 2)?,
        _ => 0,
    };
    (second <= 60).then_some(hour * 3600 + minute * 60 + second)
}

/// The days from 1970-01-01 to a date of the Gregorian calendar. The year is counted from
/// March, so that the leap day is its last.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Whether a line holds a word that says an error.
fn speaks_of_an_error(line: &[u8]) -> bool {
    line.split(|byte| !byte.is_ascii_alphanumeric())
        .filter(|word| word.len() >= 3)
        .any(|word| {
            ERROR_WORDS
                .iter()
                .any(|error| word.eq_ignore_ascii_case(error.as_bytes()))
                || ends_in(word, b"error")
                || ends_in(word, b"exception")
        })
}

fn ends_in(word: &[u8], ending: &[u8]) -> bool {
    word.len() >= ending.len() && word[word.len() - ending.len()..].eq_ignore_ascii_case(ending)
}

/// Whether the line of a web server has a status of 500 to 599: the number after the request,
/// which stands in quotes.
fn has_server_error(line: &[u8]) -> bool {
    line.windows(6).any(|part| {
        part[0] == b'"'
            && part[1] == b' '
            && part[2] == b'5'
            && part[3].is_ascii_digit()
            && part[4].is_ascii_digit()
            && part[5] == b' '
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline_of(text: &str) -> Option<Timeline> {
        let mut count = TimelineCount::default();
        count.take(text);
        count.finish()
    }

    /// The seconds since 1970 of a date and a time.
    fn at(year: i64, month: i64, day: i64, seconds: i64) -> i64 {
        days_from_civil(year, month, day) * DAY + seconds
    }

    #[test]
    fn days_are_counted_from_1970() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1999, 12, 31), 10_956);
        assert_eq!(days_from_civil(2000, 2, 29), 11_016);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    }

    #[test]
    fn a_date_is_found_in_the_ways_logs_write_it() {
        let expected = at(1999, 12, 31, 86_398);
        for line in [
            "1999-12-31 23:59:58,123 INFO started",
            "1999-12-31T23:59:58.123Z started",
            "[1999/12/31 23:59:58] started",
            r#"{"level":"info","time":"1999-12-31T23:59:58Z"}"#,
            r#"10.0.0.1 - - [31/Dec/1999:23:59:58 +0100] "GET / HTTP/1.0" 200 5"#,
        ] {
            let found = moment_in(line.as_bytes()).expect(line);
            let seconds = at(found.year.unwrap(), found.month, found.day, found.time);
            assert_eq!(seconds, expected, "{line}");
        }
        for line in [
            "",
            "no date here",
            "1999-12-31",
            "1999-13-31 10:00:00",
            "1999-12-31 25:00:00",
            "11999-12-31 10:00:00",
            "Dec 31",
            "31/Dec/1999",
        ] {
            assert_eq!(moment_in(line.as_bytes()), None, "{line}");
        }
    }

    #[test]
    fn the_lines_are_counted_into_bars_with_their_errors() {
        let mut text = String::new();
        for second in 0..10 {
            text.push_str(&format!("1999-01-02 10:00:0{second} INFO fine, 0 errors\n"));
        }
        text.push_str("1999-01-02 10:00:09 ERROR it broke\n  a line without a date\n");
        text.push_str("1999-01-02 10:00:09 ValueError: no");
        let found = timeline_of(&text).expect("a log");
        assert_eq!((found.start, found.step), (at(1999, 1, 2, 36_000), 1));
        assert_eq!(found.lines, [1, 1, 1, 1, 1, 1, 1, 1, 1, 3]);
        assert_eq!(found.errors, [0, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!((found.dated, found.without_year), (12, false));
    }

    #[test]
    fn a_long_log_has_longer_bars_and_loses_no_line() {
        let mut text = String::new();
        for day in 1..=28 {
            for minute in 0..60 {
                text.push_str(&format!("1999-02-{day:02} 12:{minute:02}:30 fine\n"));
            }
        }
        let found = timeline_of(&text).expect("a log");
        assert_eq!(found.step, 6 * 3600);
        assert!(found.lines.len() <= MOST_BARS as usize);
        assert_eq!(found.lines.iter().sum::<u64>(), 28 * 60);
    }

    #[test]
    fn a_log_without_years_goes_on_from_december_into_january() {
        let mut text = String::new();
        for day in 25..=31 {
            text.push_str(&format!("Dec {day} 10:00:00 host cron: fine\n"));
        }
        for day in 1..=7 {
            text.push_str(&format!("Jan  {day} 10:00:00 host cron: fine\n"));
        }
        let found = timeline_of(&text).expect("a log");
        assert!(found.without_year);
        assert_eq!(found.step, 6 * 3600);
        assert_eq!(found.lines.len(), 13 * 4 + 1);
        assert_eq!(found.lines.iter().sum::<u64>(), 14);
    }

    #[test]
    fn a_web_servers_errors_are_those_of_its_status() {
        assert!(has_server_error(br#"x "GET /a HTTP/1.0" 503 12"#));
        assert!(!has_server_error(br#"x "GET /error 500 HTTP/1.0" 200 512"#));
    }

    #[test]
    fn a_text_that_is_no_log_has_no_timeline() {
        assert_eq!(timeline_of("nothing\n"), None);
        // Dates in one line of twenty, and dates that are all the same second.
        let letter = "words\n".repeat(19) + "1999-01-02 10:00:00 a date\n";
        assert_eq!(timeline_of(&letter.repeat(20)), None);
        assert_eq!(timeline_of(&"1999-01-02 10:00:00 x\n".repeat(20)), None);
    }

    #[test]
    fn the_pieces_a_text_comes_in_do_not_matter() {
        let text: String = (10..60)
            .map(|second| format!("1999-01-02 10:00:{second} søde ord\n"))
            .collect();
        let mut count = TimelineCount::default();
        for character in text.chars() {
            count.take(&character.to_string());
        }
        assert_eq!(count.finish(), timeline_of(&text));
    }
}
