//! `Compare`: how two directories differ, with everything below them. Both are walked together
//! and their items are matched by name. It only reads.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::path::AbsolutePath;
use crate::protocol::{
    write_line, ComparedBy, Comparison, Difference, EntryKind, GroupCount, Groups, HowDifferent,
    Line, SideOfDifference,
};
use crate::worker::failure_from;
use crate::worker::measure::in_the_cloud;
use crate::worker::progress::Reporter;

/// How many differences are listed. All of them are counted.
const DIFFERENCES_LISTED: usize = 2000;
/// How many seconds two times may be apart and still count as the same: disks formatted as FAT
/// keep a time to two seconds.
const TIMES_APART: f64 = 2.0;
/// How many bytes of each file are read at a time.
const PIECE: usize = 256 * 1024;

/// Compares the directories, writing `Progress` lines and then a `Compared` line, or one
/// `Error` line when one of them cannot be read. The exit code is not zero after an error, and
/// when a line cannot be written, which ends the comparing.
pub fn compare(
    left: &AbsolutePath,
    right: &AbsolutePath,
    by: ComparedBy,
    output: &mut dyn Write,
) -> ExitCode {
    let mut devices = Vec::new();
    for directory in [left, right] {
        let root = directory.as_path();
        match fs::metadata(root).and_then(|metadata| fs::read_dir(root).map(|_| metadata)) {
            Ok(metadata) => devices.push(metadata.dev()),
            Err(error) => {
                let _ = write_line(output, &failure_from(&error, "read", directory));
                return ExitCode::FAILURE;
            }
        }
    }
    let mut walk = Walk {
        by,
        devices: [devices[0], devices[1]],
        reporter: Reporter::new(output),
        looked_at: 0,
        bytes_read: 0,
        found: Comparison::default(),
    };
    let roots = [left.as_path(), right.as_path()];
    if walk.directories(roots, Path::new("")).is_err() {
        return ExitCode::FAILURE;
    }
    let line = Line::Compared {
        left: left.clone(),
        right: right.clone(),
        by,
        comparison: Box::new(walk.found),
    };
    match write_line(walk.reporter.output, &line) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Nobody reads the lines any more, so the comparing ends.
struct NobodyReads;

/// One comparing of two directories.
struct Walk<'output> {
    by: ComparedBy,
    /// The disks the two directories are on; what is on any other is left out.
    devices: [u64; 2],
    reporter: Reporter<'output>,
    /// How many items were looked at, on both sides, and how many bytes were read.
    looked_at: u64,
    bytes_read: u64,
    found: Comparison,
}

/// The items of a directory by name.
type Items = BTreeMap<OsString, Metadata>;

impl Walk<'_> {
    /// Compares two directories, which are at `below` under the ones that were asked for.
    fn directories(&mut self, paths: [&Path; 2], below: &Path) -> Result<(), NobodyReads> {
        // When one of them cannot be read, nothing can be said about what is in either.
        let (Some(left), Some(mut right)) = (self.items(paths[0])?, self.items(paths[1])?) else {
            return Ok(());
        };
        for (name, ours) in left {
            let below = below.join(&name);
            let path = paths[0].join(&name);
            let Some(theirs) = right.remove(&name) else {
                self.one_sided(&path, &below, &ours, 0)?;
                continue;
            };
            let other_path = paths[1].join(&name);
            if ours.is_dir() && theirs.is_dir() {
                let both = [(&ours, 0), (&theirs, 1)];
                if both
                    .iter()
                    .all(|(metadata, side)| self.may_enter(metadata, *side))
                {
                    self.directories([&path, &other_path], &below)?;
                } else {
                    self.found.left_out += 1;
                }
                continue;
            }
            self.pair([&path, &other_path], &below, [&ours, &theirs])?;
        }
        for (name, theirs) in right {
            self.one_sided(&paths[1].join(&name), &below.join(&name), &theirs, 1)?;
        }
        Ok(())
    }

    /// What is in the directory; `None` when it cannot be read, which is counted.
    fn items(&mut self, path: &Path) -> Result<Option<Items>, NobodyReads> {
        let Ok(entries) = fs::read_dir(path) else {
            self.found.unread += 1;
            return Ok(None);
        };
        let mut items = Items::new();
        for entry in entries {
            // Not followed when it is a link.
            match entry.and_then(|entry| Ok((entry.file_name(), entry.metadata()?))) {
                Ok((name, metadata)) => {
                    items.insert(name, metadata);
                }
                Err(_) => self.found.unread += 1,
            }
            self.looked_at += 1;
            self.report()?;
        }
        Ok(Some(items))
    }

    fn report(&mut self) -> Result<(), NobodyReads> {
        if self.reporter.report(self.looked_at, self.bytes_read) {
            Ok(())
        } else {
            Err(NobodyReads)
        }
    }

    /// Whether what is in the directory is looked at: not when it is on another disk, and not
    /// when it is still in the cloud, since reading it would fetch it.
    fn may_enter(&self, directory: &Metadata, side: usize) -> bool {
        directory.dev() == self.devices[side] && !in_the_cloud(directory)
    }

    /// Notes an item that only one side has. A directory is one difference, with the count of
    /// what is in it.
    fn one_sided(
        &mut self,
        path: &Path,
        below: &Path,
        metadata: &Metadata,
        side: usize,
    ) -> Result<(), NobodyReads> {
        let mut count = GroupCount { items: 1, bytes: 0 };
        if metadata.is_dir() {
            count = self.everything_in(path, metadata, side)?;
            // An empty directory is a difference too.
            count.items = count.items.max(1);
        } else if metadata.is_file() {
            count.bytes = metadata.len();
        }
        let told = Some(SideOfDifference {
            bytes: count.bytes,
            mtime: mtime_of(metadata),
        });
        let (how, left, right) = if side == 0 {
            (HowDifferent::OnlyLeft, told, None)
        } else {
            (HowDifferent::OnlyRight, None, told)
        };
        self.note(Difference {
            path: below.to_string_lossy().into_owned(),
            how,
            kind: kind_of(metadata),
            items: count.items,
            left,
            right,
        });
        Ok(())
    }

    /// Counts the items in a directory, on every level, without the directories themselves.
    fn everything_in(
        &mut self,
        path: &Path,
        metadata: &Metadata,
        side: usize,
    ) -> Result<GroupCount, NobodyReads> {
        let mut count = GroupCount::default();
        let mut waiting: Vec<(PathBuf, Metadata)> = vec![(path.to_path_buf(), metadata.clone())];
        while let Some((path, metadata)) = waiting.pop() {
            if !self.may_enter(&metadata, side) {
                self.found.left_out += 1;
                continue;
            }
            for (name, metadata) in self.items(&path)?.unwrap_or_default() {
                if metadata.is_dir() {
                    waiting.push((path.join(name), metadata));
                    continue;
                }
                count.items += 1;
                if metadata.is_file() {
                    count.bytes += metadata.len();
                }
            }
        }
        Ok(count)
    }

    /// Compares two items of the same name that are not both directories.
    fn pair(
        &mut self,
        paths: [&Path; 2],
        below: &Path,
        items: [&Metadata; 2],
    ) -> Result<(), NobodyReads> {
        let [left, right] = items;
        let same = if left.is_file() && right.is_file() {
            self.files_are_the_same(paths, items)?
        } else if left.is_symlink() && right.is_symlink() {
            matches!((fs::read_link(paths[0]), fs::read_link(paths[1])), (Ok(one), Ok(other)) if one == other)
        } else {
            left.file_type() == right.file_type()
        };
        let sides = items.map(|metadata| SideOfDifference {
            bytes: if metadata.is_file() {
                metadata.len()
            } else {
                0
            },
            mtime: mtime_of(metadata),
        });
        if same {
            self.found.groups.same.items += 1;
            self.found.groups.same.bytes += sides[0].bytes;
            return Ok(());
        }
        let later = sides[0].mtime - sides[1].mtime;
        let both_files = left.is_file() && right.is_file();
        let how = if !both_files || later.abs() <= TIMES_APART {
            HowDifferent::Different
        } else if later > 0.0 {
            HowDifferent::NewerLeft
        } else {
            HowDifferent::NewerRight
        };
        let [left_side, right_side] = sides;
        self.note(Difference {
            path: below.to_string_lossy().into_owned(),
            how,
            kind: kind_of(left),
            items: 1,
            left: Some(left_side),
            right: Some(right_side),
        });
        Ok(())
    }

    /// Whether two files are the same, by what was asked for. A file whose content is in the
    /// cloud is not read, since that would fetch it, nor is one that may not be read; such a
    /// pair is judged by size and date, and counted.
    fn files_are_the_same(
        &mut self,
        paths: [&Path; 2],
        items: [&Metadata; 2],
    ) -> Result<bool, NobodyReads> {
        let [left, right] = items;
        if left.len() != right.len() {
            return Ok(false);
        }
        let times_agree = (mtime_of(left) - mtime_of(right)).abs() <= TIMES_APART;
        if self.by == ComparedBy::Date {
            return Ok(times_agree);
        }
        if items.into_iter().any(in_the_cloud) {
            self.found.by_date_only += 1;
            return Ok(times_agree);
        }
        match self.contents_are_the_same(paths)? {
            Some(same) => Ok(same),
            None => {
                self.found.by_date_only += 1;
                Ok(times_agree)
            }
        }
    }

    /// Reads both files side by side until they differ; `None` when one cannot be read.
    fn contents_are_the_same(&mut self, paths: [&Path; 2]) -> Result<Option<bool>, NobodyReads> {
        let (Ok(mut left), Ok(mut right)) = (File::open(paths[0]), File::open(paths[1])) else {
            return Ok(None);
        };
        let mut pieces = [vec![0u8; PIECE], vec![0u8; PIECE]];
        loop {
            let [ours, theirs] = &mut pieces;
            let (Ok(length), Ok(other_length)) = (fill(&mut left, ours), fill(&mut right, theirs))
            else {
                return Ok(None);
            };
            self.bytes_read += (length + other_length) as u64;
            self.report()?;
            if ours[..length] != theirs[..other_length] {
                return Ok(Some(false));
            }
            if length < PIECE {
                return Ok(Some(true));
            }
        }
    }

    /// Counts a difference in its group, and lists it when there is room.
    fn note(&mut self, difference: Difference) {
        let bytes_of = |side: &Option<SideOfDifference>| side.as_ref().map_or(0, |side| side.bytes);
        let groups: &mut Groups = &mut self.found.groups;
        let (group, bytes) = match difference.how {
            HowDifferent::OnlyLeft => (&mut groups.only_left, bytes_of(&difference.left)),
            HowDifferent::OnlyRight => (&mut groups.only_right, bytes_of(&difference.right)),
            HowDifferent::NewerLeft => (&mut groups.newer_left, bytes_of(&difference.left)),
            HowDifferent::NewerRight => (&mut groups.newer_right, bytes_of(&difference.right)),
            HowDifferent::Different => (
                &mut groups.different,
                bytes_of(&difference.left).max(bytes_of(&difference.right)),
            ),
        };
        group.items += difference.items;
        group.bytes += bytes;
        if self.found.differences.len() < DIFFERENCES_LISTED {
            self.found.differences.push(difference);
        } else {
            self.found.not_listed += 1;
        }
    }
}

/// Reads until `piece` is full or the file ends; gives how many bytes came.
fn fill(file: &mut File, piece: &mut [u8]) -> std::io::Result<usize> {
    let mut length = 0;
    while length < piece.len() {
        match file.read(&mut piece[length..]) {
            Ok(0) => break,
            Ok(read) => length += read,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(length)
}

fn mtime_of(metadata: &Metadata) -> f64 {
    metadata.mtime() as f64 + metadata.mtime_nsec() as f64 / 1e9
}

fn kind_of(metadata: &Metadata) -> EntryKind {
    if metadata.is_dir() {
        EntryKind::Dir
    } else if metadata.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    }
}
