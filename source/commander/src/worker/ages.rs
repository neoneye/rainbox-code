//! What a scan of a directory tells about the times of its files: the largest files with the
//! time of each, and how many files were last modified on each day.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::path::Path;

use crate::protocol::{DatedFile, Day, ZoneChange};

/// How many of the largest files are kept, and how many of each day.
const LARGEST_KEPT: usize = 1000;
const KEPT_OF_A_DAY: usize = 8;

const SECONDS_OF_A_DAY: i64 = 24 * 3600;

/// The largest files of those that were taken. The smallest of them is on top, since that is
/// the one a larger file takes the place of.
#[derive(Default)]
struct Largest(BinaryHeap<Reverse<(u64, String, i64)>>);

impl Largest {
    /// Takes a file when it is among the `kept` largest. Its path is put together only then.
    fn take(&mut self, kept: usize, bytes: u64, mtime: i64, path: impl FnOnce() -> String) {
        if self.0.len() == kept {
            if self.0.peek().is_some_and(|least| least.0 .0 >= bytes) {
                return;
            }
            self.0.pop();
        }
        self.0.push(Reverse((bytes, path(), mtime)));
    }

    /// The files, the largest first.
    fn finish(self) -> Vec<DatedFile> {
        self.0
            .into_sorted_vec()
            .into_iter()
            .map(|Reverse((bytes, path, mtime))| DatedFile { path, bytes, mtime })
            .collect()
    }
}

/// What is counted of one day.
#[derive(Default)]
struct DayCount {
    files: u64,
    bytes: u64,
    largest: Largest,
}

/// The files of a scan by their times.
#[derive(Default)]
pub struct Ages {
    /// What the reader's clock is ahead of UTC, and since when; the earliest first.
    zone: Vec<ZoneChange>,
    largest: Largest,
    days: BTreeMap<i64, DayCount>,
}

impl Ages {
    /// Nothing counted yet, for a reader whose clock goes by `zone`.
    pub fn new(mut zone: Vec<ZoneChange>) -> Ages {
        zone.sort_by_key(|change| change.from);
        Ages {
            zone,
            ..Ages::default()
        }
    }

    /// Takes a file called `name` in `directory`, a path from the scanned directory on.
    pub fn take(&mut self, directory: &Path, name: &str, bytes: u64, mtime: i64) {
        let path = || directory.join(name).to_string_lossy().into_owned();
        self.largest.take(LARGEST_KEPT, bytes, mtime, path);
        let day = self.days.entry(day_of(mtime, &self.zone)).or_default();
        day.files += 1;
        day.bytes += bytes;
        day.largest.take(KEPT_OF_A_DAY, bytes, mtime, path);
    }

    /// The largest files, the largest first, and the days that have files, the earliest first.
    pub fn finish(self) -> (Vec<DatedFile>, Vec<Day>) {
        let days = self
            .days
            .into_iter()
            .map(|(day, count)| Day {
                day,
                files: count.files,
                bytes: count.bytes,
                largest: count.largest.finish(),
            })
            .collect();
        (self.largest.finish(), days)
    }
}

/// The day a moment is on where the clock goes by `zone`: how many days after 1970-01-01.
/// Before the first change the clock is taken to go as it does after it.
fn day_of(moment: i64, zone: &[ZoneChange]) -> i64 {
    let changes_before = zone.partition_point(|change| change.from <= moment);
    let ahead = zone
        .get(changes_before.saturating_sub(1))
        .map_or(0, |change| i64::from(change.minutes_ahead) * 60);
    moment.saturating_add(ahead).div_euclid(SECONDS_OF_A_DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_begins_at_midnight_where_the_reader_is() {
        // 1999-01-01 00:00 UTC.
        let new_year = 915_148_800;
        let first_day = 10_592;
        assert_eq!(day_of(new_year, &[]), first_day);
        assert_eq!(day_of(new_year - 1, &[]), first_day - 1);
        assert_eq!(day_of(-1, &[]), -1);
        // An hour ahead until the first of April, two after it.
        let zone = [
            ZoneChange {
                from: 0,
                minutes_ahead: 60,
            },
            ZoneChange {
                from: new_year + 90 * SECONDS_OF_A_DAY,
                minutes_ahead: 120,
            },
        ];
        assert_eq!(day_of(new_year - 3600, &zone), first_day);
        assert_eq!(day_of(new_year - 3601, &zone), first_day - 1);
        let summer = new_year + 180 * SECONDS_OF_A_DAY;
        assert_eq!(day_of(summer - 7200, &zone), first_day + 180);
        assert_eq!(day_of(summer - 7201, &zone), first_day + 179);
    }

    #[test]
    fn the_largest_files_are_kept_and_every_file_is_counted_on_its_day() {
        let mut ages = Ages::new(Vec::new());
        for index in 0..1500u64 {
            let day = (index % 2) as i64;
            ages.take(
                Path::new("a/b"),
                &format!("{index}"),
                index,
                day * SECONDS_OF_A_DAY,
            );
        }
        ages.take(Path::new(""), "top", 5000, 0);
        let (largest, days) = ages.finish();
        assert_eq!(largest.len(), LARGEST_KEPT);
        assert_eq!((largest[0].path.as_str(), largest[0].bytes), ("top", 5000));
        assert_eq!(largest[1].path, "a/b/1499");
        assert_eq!(largest.last().unwrap().bytes, 501);
        let counted: Vec<(i64, u64)> = days.iter().map(|day| (day.day, day.files)).collect();
        assert_eq!(counted, [(0, 751), (1, 750)]);
        assert_eq!(days[1].largest.len(), KEPT_OF_A_DAY);
        assert_eq!(days[1].largest[0].path, "a/b/1499");
    }
}
