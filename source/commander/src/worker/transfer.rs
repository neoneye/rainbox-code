//! `Transfer`: items of one directory copied to another directory, or moved there.
//!
//! It looks first, the way `Survey` does, and starts nothing while something stands in the
//! way: what was true when the user looked may not be true any more. Then the items go one
//! after the other, and each goes whole or not at all:
//!
//! - **A copy** is made in the destination under the item's name with `.partial` added, and
//!   gets the name when everything is copied. When something cannot be copied, what was made
//!   of that item is removed again.
//! - **A move on one disk** is a renaming: nothing is copied, and it is done at once.
//! - **A move to another disk** is a copy, after which the original is removed. Before that
//!   the system is asked to write out what it still holds back, and the original is counted
//!   again: when it is no longer what was copied, it stays, and both are there.
//!
//! An item that cannot go stays, and the last line names it with the reason; the others
//! still go. Nothing in the destination is ever replaced. A worker that is killed while it
//! copies leaves the unfinished copy of one item behind, under the name that says so; the
//! items before it are done, the original of that item is whole, and the rest are untouched.

use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Kept, Line};
use crate::worker::copy_tree::{TreeCopy, PARTIAL_ENDING};
use crate::worker::items::{items_of, why_not_looked_at, Item};
use crate::worker::survey::{look, NotSurveyed};
use crate::worker::{failure_from, reason_of};

/// Why an item is not done.
enum NotDone {
    /// It stays where it is, for this reason.
    Stays(String),
    /// A `Progress` line could not be written: nobody reads the lines any more.
    NobodyReads,
}

/// A `NotDone::Stays` with the disk's own words for `error`, for `map_err`.
fn stays(error: std::io::Error) -> NotDone {
    NotDone::Stays(reason_of(&error))
}

/// Copies the items called `names` in `directory` to `destination`, or moves them when
/// `moving`. It writes a `Total` line with what its own look counted, then `Progress` lines,
/// and a `Transferred` line at the end, which names the items that stayed. One `Error` line
/// instead when the survey cannot be made or something stands in the way; then nothing was
/// changed.
///
/// It stops when a line cannot be written, which means that nobody reads them any more.
pub fn transfer(
    directory: &AbsolutePath,
    names: &[String],
    destination: &AbsolutePath,
    moving: bool,
    home: &AbsolutePath,
    output: &mut dyn Write,
) -> ExitCode {
    let found = match look(directory, names, destination, moving, home, None) {
        Ok(found) => found,
        Err(NotSurveyed::Failed(line)) => return end_with_error(output, &line),
        Err(NotSurveyed::NobodyReads) => return ExitCode::FAILURE,
    };
    if let Some(first) = found.refused.first() {
        let others = match found.refused.len() - 1 {
            0 => String::new(),
            1 => ", and 1 thing more stands in the way".to_string(),
            more => format!(", and {more} things more stand in the way"),
        };
        let message = format!(
            "nothing is {}: {}{others}",
            if moving { "moved" } else { "copied" },
            first.what
        );
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }
    let by_renaming = found.by_renaming;
    let total = Line::Total {
        items: found.directories + found.files + found.links,
        bytes: found.bytes,
    };
    if write_line(output, &total).is_err() {
        return ExitCode::FAILURE;
    }
    let items = match items_of(directory, names) {
        Ok(items) => items,
        Err(line) => return end_with_error(output, &line),
    };
    let source_device = match fs::metadata(directory.as_path()) {
        Ok(metadata) => metadata.dev(),
        Err(error) => return end_with_error(output, &failure_from(&error, "read", directory)),
    };
    // A large file can take as long as its bytes take to write, so it is watched while it is
    // copied, and the lines say how far it is.
    let mut copying = TreeCopy::new(output, source_device, true);
    let mut done = 0;
    let mut kept = Vec::new();
    for item in &items {
        let outcome = if by_renaming {
            rename_into(item, destination, &mut copying)
        } else {
            copy_into(item, destination, moving, &mut copying)
        };
        match outcome {
            Ok(()) => done += 1,
            Err(NotDone::Stays(reason)) => kept.push(Kept {
                name: item.name.clone(),
                reason,
            }),
            Err(NotDone::NobodyReads) => return ExitCode::FAILURE,
        }
    }
    match write_line(copying.reporter.output, &Line::Transferred { done, kept }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Writes an `Error` line; the exit code says that the operation failed.
fn end_with_error(output: &mut dyn Write, line: &Line) -> ExitCode {
    let _ = write_line(output, line);
    ExitCode::FAILURE
}

/// Whether there is an item at `path`. A link that leads nowhere is one.
fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Where `item` goes in `destination`, when its name is free there.
fn free_place_for(item: &Item, destination: &AbsolutePath) -> Result<AbsolutePath, NotDone> {
    const NAME_TAKEN: &str = "the destination already has an item of this name";
    match destination.child(&item.name) {
        Some(to) if !is_there(to.as_path()) => Ok(to),
        _ => Err(NotDone::Stays(NAME_TAKEN.to_string())),
    }
}

/// Moves `item` into `destination` on the same disk, which is a renaming.
///
/// Whether the name is free is looked at just before. The standard library has no call that
/// gives a name only when it is free, so an item that appears under the name in the moment
/// after the look would be replaced.
fn rename_into(
    item: &Item,
    destination: &AbsolutePath,
    copying: &mut TreeCopy,
) -> Result<(), NotDone> {
    let to = free_place_for(item, destination)?;
    fs::rename(item.path.as_path(), to.as_path()).map_err(stays)?;
    copying.one_more_item().map_err(|_| NotDone::NobodyReads)
}

/// Copies `item` into `destination`, and removes the original afterwards when `moving`.
fn copy_into(
    item: &Item,
    destination: &AbsolutePath,
    moving: bool,
    copying: &mut TreeCopy,
) -> Result<(), NotDone> {
    let from = item.path.as_path();
    let of_item =
        fs::symlink_metadata(from).map_err(|error| NotDone::Stays(why_not_looked_at(&error)))?;
    let to = free_place_for(item, destination)?;
    let partial_name = format!("{}{PARTIAL_ENDING}", item.name);
    let partial = match destination.child(&partial_name) {
        Some(partial) if !is_there(partial.as_path()) => partial,
        _ => {
            let reason =
                "an unfinished copy of this name is in the destination, to be deleted first";
            return Err(NotDone::Stays(reason.to_string()));
        }
    };
    let (items_before, bytes_before) = (copying.items, copying.bytes);
    let copied = copying
        .copy_item(from, partial.as_path(), &of_item)
        .and_then(|()| copying.finish_directories());
    if let Err(ended) = copied {
        copying.remove_unfinished(partial.as_path());
        return Err(match ended.into_line() {
            Some(Line::Error { error, .. }) => NotDone::Stays(error),
            Some(_) => NotDone::Stays("it could not be copied".to_string()),
            None => NotDone::NobodyReads,
        });
    }
    // The name is looked at again: the copying may have taken a while.
    if is_there(to.as_path()) {
        copying.remove_unfinished(partial.as_path());
        let reason = "an item took its name in the destination while it was copied";
        return Err(NotDone::Stays(reason.to_string()));
    }
    if let Err(error) = fs::rename(partial.as_path(), to.as_path()) {
        copying.remove_unfinished(partial.as_path());
        return Err(stays(error));
    }
    if moving {
        let copied = Counted {
            items: copying.items - items_before,
            bytes: copying.bytes - bytes_before,
        };
        remove_original(from, &of_item, copied).map_err(NotDone::Stays)?;
    }
    Ok(())
}

/// How much there is of an item and everything under it.
#[derive(Debug, PartialEq, Eq)]
struct Counted {
    /// The item, and every item under it.
    items: u64,
    /// The bytes of the files among them.
    bytes: u64,
}

/// Counts the item at `path`, whose own metadata is `of_item`, the way the copying counts.
/// `None` when something under it cannot be looked at.
fn count(path: &Path, of_item: &fs::Metadata) -> Option<Counted> {
    let mut counted = Counted {
        items: 1,
        bytes: if of_item.is_file() { of_item.len() } else { 0 },
    };
    if of_item.is_dir() {
        for entry in fs::read_dir(path).ok()? {
            let entry = entry.ok()?;
            let below = count(&entry.path(), &entry.metadata().ok()?)?;
            counted.items += below.items;
            counted.bytes += below.bytes;
        }
    }
    Some(counted)
}

/// Removes the original at `from` after it was copied, or says why it stays. `copied` is
/// what the copy took in.
///
/// The original is erased, not moved to the Trash, so two things are made sure of first.
/// The system writes out what it still holds back of the copy, so that a disk taken out
/// right afterwards has all of it. And the original is counted again: an item that was added
/// or changed while the copying went on is not in the copy, and must not go with the rest.
fn remove_original(from: &Path, of_item: &fs::Metadata, copied: Counted) -> Result<(), String> {
    const IS_COPIED: &str = "it is copied to the destination, but the original";
    let _ = Command::new("sync")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let as_it_is = fs::symlink_metadata(from)
        .ok()
        .and_then(|metadata| count(from, &metadata));
    if as_it_is != Some(copied) {
        return Err(format!(
            "{IS_COPIED} changed meanwhile and was left where it is"
        ));
    }
    let removed = if of_item.is_dir() {
        fs::remove_dir_all(from)
    } else {
        fs::remove_file(from)
    };
    removed.map_err(|error| format!("{IS_COPIED} could not be removed: {}", reason_of(&error)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// Two fresh directories for a test, `work` and `other`, in one under the system's
    /// temporary directory, which is given first and is the test's to remove.
    fn two_directories(test_name: &str) -> (PathBuf, AbsolutePath, AbsolutePath) {
        let name = format!("commander-transfer-{}-{test_name}", std::process::id());
        let outer = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&outer);
        fs::create_dir_all(outer.join("work")).unwrap();
        fs::create_dir_all(outer.join("other")).unwrap();
        let outer = outer.canonicalize().unwrap();
        let absolute = |name: &str| AbsolutePath::from_resolved(&outer.join(name)).unwrap();
        (outer.clone(), absolute("work"), absolute("other"))
    }

    /// The item called `name` in `directory`.
    fn item(directory: &AbsolutePath, name: &str) -> Item {
        Item {
            name: name.to_string(),
            path: directory.child(name).unwrap(),
        }
    }

    /// The names of what is in `directory`, in order.
    fn names_in(directory: &AbsolutePath) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(directory.as_path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Why `outcome` says the item stays; fails the test when it does not say so.
    fn reason_it_stays(outcome: Result<(), NotDone>) -> String {
        match outcome {
            Err(NotDone::Stays(reason)) => reason,
            Err(NotDone::NobodyReads) => panic!("nobody reads"),
            Ok(()) => panic!("the item went"),
        }
    }

    #[test]
    fn an_item_that_cannot_be_copied_whole_leaves_nothing_in_the_destination() {
        let (outer, work, other) = two_directories("not-whole");
        let folder = work.as_path().join("folder");
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("a.txt"), "x").unwrap();
        fs::write(folder.join("sub/closed.txt"), "x").unwrap();
        fs::set_permissions(
            folder.join("sub/closed.txt"),
            fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        // Whoever may read everything, as root may, cannot be shown this.
        if fs::File::open(folder.join("sub/closed.txt")).is_ok() {
            let _ = fs::remove_dir_all(&outer);
            return;
        }
        let mut output: Vec<u8> = Vec::new();
        let device = fs::metadata(work.as_path()).unwrap().dev();
        for moving in [false, true] {
            let mut copying = TreeCopy::new(&mut output, device, true);
            let outcome = copy_into(&item(&work, "folder"), &other, moving, &mut copying);
            let reason = reason_it_stays(outcome);
            assert!(reason.starts_with("cannot copy "), "{reason}");
            // Nothing of it is left where it was to go, and the original is whole.
            assert_eq!(names_in(&other), Vec::<String>::new());
            assert!(folder.join("a.txt").exists());
            assert!(folder.join("sub/closed.txt").exists());
        }
        let _ = fs::remove_dir_all(&outer);
    }

    #[test]
    fn an_item_stays_when_its_name_or_the_name_of_its_unfinished_copy_is_taken() {
        let (outer, work, other) = two_directories("taken");
        fs::write(work.as_path().join("notes.txt"), "mine").unwrap();
        fs::write(work.as_path().join("half.txt"), "mine").unwrap();
        fs::write(other.as_path().join("notes.txt"), "theirs").unwrap();
        fs::write(other.as_path().join("half.txt.partial"), "half").unwrap();
        let mut output: Vec<u8> = Vec::new();
        let device = fs::metadata(work.as_path()).unwrap().dev();
        let mut copying = TreeCopy::new(&mut output, device, true);

        let copied = copy_into(&item(&work, "notes.txt"), &other, true, &mut copying);
        assert_eq!(
            reason_it_stays(copied),
            "the destination already has an item of this name"
        );
        let renamed = rename_into(&item(&work, "notes.txt"), &other, &mut copying);
        assert_eq!(
            reason_it_stays(renamed),
            "the destination already has an item of this name"
        );
        let copied = copy_into(&item(&work, "half.txt"), &other, true, &mut copying);
        assert_eq!(
            reason_it_stays(copied),
            "an unfinished copy of this name is in the destination, to be deleted first"
        );
        // Nothing was replaced, nothing was added, and nothing was taken away.
        assert_eq!(names_in(&other), ["half.txt.partial", "notes.txt"]);
        assert_eq!(
            fs::read_to_string(other.as_path().join("notes.txt")).unwrap(),
            "theirs"
        );
        assert_eq!(names_in(&work), ["half.txt", "notes.txt"]);
        let _ = fs::remove_dir_all(&outer);
    }

    #[test]
    fn an_original_is_removed_only_when_it_is_still_what_was_copied() {
        let (outer, work, _other) = two_directories("changed");
        let folder = work.as_path().join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("a.txt"), "12345").unwrap();
        let of_folder = fs::symlink_metadata(&folder).unwrap();
        // A file was added to it after the copy was made.
        fs::write(folder.join("added.txt"), "x").unwrap();
        let copied = Counted { items: 2, bytes: 5 };
        assert_eq!(
            remove_original(&folder, &of_folder, copied),
            Err(
                "it is copied to the destination, but the original changed meanwhile and was \
                 left where it is"
                    .to_string()
            )
        );
        assert!(folder.join("added.txt").exists());
        // As it was when it was copied, it goes.
        fs::remove_file(folder.join("added.txt")).unwrap();
        let copied = Counted { items: 2, bytes: 5 };
        assert_eq!(remove_original(&folder, &of_folder, copied), Ok(()));
        assert!(!folder.exists());
        let _ = fs::remove_dir_all(&outer);
    }
}
