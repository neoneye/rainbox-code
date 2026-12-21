//! `Progress` lines, written while an operation goes through many items.

use std::io::Write;
use std::time::{Duration, Instant};

use crate::protocol::{write_line, Line};

/// How often a `Progress` line goes out.
pub const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// Writes `Progress` lines, not more often than `PROGRESS_EVERY`.
pub struct Reporter<'output> {
    /// Where the lines go.
    pub output: &'output mut dyn Write,
    /// When the last one went out.
    last: Instant,
}

impl<'output> Reporter<'output> {
    /// A reporter that writes to `output`. Its first line goes out after `PROGRESS_EVERY`.
    pub fn new(output: &'output mut dyn Write) -> Reporter<'output> {
        Reporter {
            output,
            last: Instant::now(),
        }
    }

    /// Whether it is time for a line. An operation that must measure something for its line
    /// asks first, and measures only then.
    pub fn is_due(&self) -> bool {
        self.last.elapsed() >= PROGRESS_EVERY
    }

    /// Writes a line when it is time for one: so many items, and so many bytes. `false`
    /// means that it could not be written: nobody reads the lines any more, and the
    /// operation should stop.
    pub fn report(&mut self, items: u64, bytes: u64) -> bool {
        if !self.is_due() {
            return true;
        }
        self.last = Instant::now();
        write_line(self.output, &Line::Progress { items, bytes }).is_ok()
    }
}
