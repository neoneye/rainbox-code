//! `Survey`: what copying some items of one directory to another directory would meet, or
//! moving them there. It only reads.
//!
//! It goes through the items and everything under them and sorts what it finds into three
//! heaps: what there is (directories, files, links, bytes), what the user should know before
//! starting, and what stands in the way. A copy or a move that would break off halfway
//! leaves a mess to clean up, so whatever can be known beforehand is looked for here, and
//! `Transfer` starts nothing while something stands in the way.
//!
//! **What is copied without a word:** directories and regular files.
//!
//! **What the user is told about:** links, which are copied as links and may lead somewhere
//! else from the new place, and aliases of the macOS desktop, which keep pointing at the
//! originals. Also locked items, whose copies are locked too, and a destination disk that
//! keeps no permissions.
//!
//! **What stands in the way:** a device, a named pipe, a socket; a file with more than one
//! name (a hard link), which a copy would turn into a file of its own; a directory that is a
//! disk of its own; an item whose content is still in the cloud; a file or a directory that
//! cannot be read; a file too large for the destination's disk; more bytes than the
//! destination's disk has room for; a name that is taken in the destination; a destination
//! that cannot be added to, or that is inside one of the items. For a move also what keeps
//! an original where it is: no leave to change its directory, a lock, or an item that holds
//! the home directory or the Trash.
//!
//! **A move on one disk is a renaming.** Nothing is copied, and what is under the items
//! goes along untouched, so it is not looked at: the survey is done at once, however much
//! there is, and nothing under the items can stand in the way.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Finding, Line};
use crate::worker::access::{access_of, is_locked, user_id, STICKY};
use crate::worker::copy_tree::PARTIAL_ENDING;
use crate::worker::failure_from;
use crate::worker::items::{items_of, Item, NeverTrashed};
use crate::worker::measure::in_the_cloud;
use crate::worker::progress::Reporter;
use crate::worker::volume::Volume;

/// When this variable is set, the destination counts as being on another disk than the
/// items, whatever disk it is on. The tests set it, so that what is done between two disks
/// can be tried on one.
pub const OTHER_DISK_VARIABLE: &str = "COMMANDER_OTHER_DISK";

/// How many items a finding names.
const EXAMPLES_SHOWN: usize = 5;
/// What a file made by "Make Alias" in Finder begins with.
const ALIAS_BEGINS_WITH: &[u8; 16] = b"book\0\0\0\0mark\0\0\0\0";

/// What stands in the way of a copy or a move, by kind. A survey says each kind once, with
/// how many items it is about. The order here is the order they are said in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Trouble {
    /// One of the items is not there.
    Gone,
    /// The destination has an item of that name.
    NameTaken,
    /// The destination has an unfinished copy of that name.
    UnfinishedCopyInTheWay,
    /// The item's own metadata could not be read.
    NotLookedAt,
    CharacterDevice,
    BlockDevice,
    NamedPipe,
    Socket,
    /// Something the system has no name for.
    UnknownKind,
    /// A file with more than one name.
    HardLink,
    /// A directory on another disk than the items: a disk mounted there.
    OtherDisk,
    /// An item whose content is not on the disk yet.
    InTheCloud,
    DirectoryNotRead,
    FileNotRead,
    /// A file larger than the destination's disk holds.
    TooLarge,
    /// A link, for a destination disk that has none.
    LinkNotTaken,
    /// For a move: an item marked as one that must not be changed or removed.
    Locked,
    /// For a move: a directory the user may not change, so it cannot be taken away.
    DirectoryNotChanged,
}

impl Trouble {
    /// The finding in a sentence, for `count` items.
    fn in_a_sentence(self, count: u64) -> String {
        let one = count == 1;
        // "1 file" or "3 files".
        let counted = |one_of_them: &str, several: &str| {
            format!("{count} {}", if one { one_of_them } else { several })
        };
        // "1 file is" or "3 files are".
        let are = |one_of_them: &str, several: &str| {
            format!(
                "{} {}",
                counted(one_of_them, several),
                if one { "is" } else { "are" }
            )
        };
        let it = if one { "it" } else { "them" };
        match self {
            Trouble::Gone => format!("{} not there any more", are("item", "items")),
            Trouble::NameTaken if one => {
                "the destination already has an item of this name".to_string()
            }
            Trouble::NameTaken => {
                format!("the destination already has items of these {count} names")
            }
            Trouble::UnfinishedCopyInTheWay if one => {
                "an unfinished copy of this name is in the destination, to be deleted first"
                    .to_string()
            }
            Trouble::UnfinishedCopyInTheWay => format!(
                "unfinished copies of these {count} names are in the destination, to be \
                 deleted first"
            ),
            Trouble::NotLookedAt => {
                format!("{} could not be looked at", counted("item", "items"))
            }
            Trouble::CharacterDevice | Trouble::BlockDevice => {
                format!("{} cannot be copied", counted("device", "devices"))
            }
            Trouble::NamedPipe => {
                format!("{} cannot be copied", counted("named pipe", "named pipes"))
            }
            Trouble::Socket => format!("{} cannot be copied", counted("socket", "sockets")),
            Trouble::UnknownKind => format!(
                "{} cannot be copied",
                counted("item of an unknown kind", "items of an unknown kind")
            ),
            Trouble::HardLink => format!(
                "{} {} more than one name (hard links); a copy would be a file of its own, no \
                 longer one with the others",
                counted("file", "files"),
                if one { "has" } else { "have" }
            ),
            Trouble::OtherDisk if one => {
                "1 directory is a disk of its own, mounted here".to_string()
            }
            Trouble::OtherDisk => {
                format!("{count} directories are disks of their own, mounted here")
            }
            Trouble::InTheCloud => format!(
                "{} still in the cloud, and copying would download {it}",
                are("item", "items")
            ),
            Trouble::DirectoryNotRead => {
                format!("{} cannot be read", counted("directory", "directories"))
            }
            Trouble::FileNotRead => format!("{} cannot be read", counted("file", "files")),
            Trouble::TooLarge => format!(
                "{} too large for the destination's disk, which holds no file of 4 GB or more",
                are("file", "files")
            ),
            Trouble::LinkNotTaken => format!(
                "{} cannot be made on the destination's disk, which has no links",
                counted("link", "links")
            ),
            Trouble::Locked => format!(
                "{} locked, so the {} cannot be removed",
                are("item", "items"),
                if one { "original" } else { "originals" }
            ),
            Trouble::DirectoryNotChanged => format!(
                "{} cannot be taken away: you have no permission to change {it}",
                counted("directory", "directories")
            ),
        }
    }
}

/// How many items a finding is about, and the first few of them.
#[derive(Default)]
struct Counted {
    /// How many.
    count: u64,
    /// The first `EXAMPLES_SHOWN`, as paths from the directory the items are in.
    examples: Vec<String>,
}

impl Counted {
    /// Counts the item at `path`, which is in or under `directory`.
    fn add(&mut self, path: &Path, directory: &Path) {
        self.count += 1;
        if self.examples.len() < EXAMPLES_SHOWN {
            let from_directory = path.strip_prefix(directory).unwrap_or(path);
            self.examples
                .push(from_directory.to_string_lossy().into_owned());
        }
    }

    /// The finding that says `what` about these items.
    fn into_finding(self, what: String) -> Finding {
        Finding {
            what,
            count: self.count,
            examples: self.examples,
        }
    }
}

/// A finding about the whole of it, not about one item or another.
fn about_all_of_it(what: String) -> Finding {
    Finding {
        what,
        count: 0,
        examples: Vec::new(),
    }
}

/// What a survey found.
pub struct Found {
    /// How many directories.
    pub directories: u64,
    /// How many regular files.
    pub files: u64,
    /// How many links.
    pub links: u64,
    /// How many of the files are aliases of the macOS desktop.
    pub aliases: u64,
    /// The bytes of the files.
    pub bytes: u64,
    /// Whether this is a move on one disk, which is a renaming.
    pub by_renaming: bool,
    /// Whether the destination is on the disk the items are on.
    pub same_disk: bool,
    /// About how many bytes the copy takes on the destination's disk.
    pub needed: u64,
    /// How many bytes can still be written to the destination's disk, when it tells.
    pub available: Option<u64>,
    /// What stands in the way.
    pub refused: Vec<Finding>,
    /// What the user should know.
    pub warned: Vec<Finding>,
}

impl Found {
    /// The `Survey` line that says all of it.
    pub fn into_line(self) -> Line {
        Line::Survey {
            directories: self.directories,
            files: self.files,
            links: self.links,
            aliases: self.aliases,
            bytes: self.bytes,
            by_renaming: self.by_renaming,
            same_disk: self.same_disk,
            needed: self.needed,
            available: self.available,
            refused: self.refused,
            warned: self.warned,
        }
    }
}

/// Why there is no survey.
pub enum NotSurveyed {
    /// The survey cannot be made, and the `Error` line says why.
    Failed(Line),
    /// A `Progress` line could not be written: nobody reads the lines any more.
    NobodyReads,
}

/// Surveys a copy of the items called `names` in `directory` to `destination`, or a move
/// when `moving`, writing `Progress` lines and then one `Survey` line; one `Error` line
/// instead when the names are not names of items, or one of the two directories cannot be
/// looked at. The exit code is not zero after an error, and when a line cannot be written,
/// which ends the survey.
pub fn survey(
    directory: &AbsolutePath,
    names: &[String],
    destination: &AbsolutePath,
    moving: bool,
    home: &AbsolutePath,
    output: &mut dyn Write,
) -> ExitCode {
    let mut reporter = Reporter::new(output);
    let line = match look(
        directory,
        names,
        destination,
        moving,
        home,
        Some(&mut reporter),
    ) {
        Ok(found) => found.into_line(),
        Err(NotSurveyed::Failed(line)) => {
            let _ = write_line(reporter.output, &line);
            return ExitCode::FAILURE;
        }
        Err(NotSurveyed::NobodyReads) => return ExitCode::FAILURE,
    };
    match write_line(reporter.output, &line) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// The survey itself. With a `reporter` it writes `Progress` lines while it goes through
/// what is under the items.
pub fn look(
    directory: &AbsolutePath,
    names: &[String],
    destination: &AbsolutePath,
    moving: bool,
    home: &AbsolutePath,
    reporter: Option<&mut Reporter>,
) -> Result<Found, NotSurveyed> {
    let items = items_of(directory, names).map_err(NotSurveyed::Failed)?;
    let of_directory = fs::metadata(directory.as_path())
        .map_err(|error| NotSurveyed::Failed(failure_from(&error, "read", directory)))?;
    let of_destination = fs::metadata(destination.as_path())
        .map_err(|error| NotSurveyed::Failed(failure_from(&error, "reach", destination)))?;
    if !of_destination.is_dir() {
        let message = format!("{} is not a directory", destination.as_str());
        return Err(NotSurveyed::Failed(Line::error(
            FailureKind::NotADirectory,
            message,
        )));
    }
    let same_disk = of_directory.dev() == of_destination.dev()
        && std::env::var_os(OTHER_DISK_VARIABLE).is_none_or(|value| value.is_empty());
    let by_renaming = moving && same_disk;
    let mut looking = Looking {
        directory,
        source_device: of_directory.dev(),
        moving,
        by_renaming,
        // A renaming writes nothing new, so the disk need not be asked what it holds.
        volume: if by_renaming {
            Volume::default()
        } else {
            Volume::of(destination.as_path())
        },
        reporter,
        found: Found {
            directories: 0,
            files: 0,
            links: 0,
            aliases: 0,
            bytes: 0,
            by_renaming,
            same_disk,
            needed: 0,
            available: None,
            refused: Vec::new(),
            warned: Vec::new(),
        },
        troubles: BTreeMap::new(),
        links: Counted::default(),
        aliases: Counted::default(),
        locked: Counted::default(),
        directories_to_empty: Vec::new(),
    };
    let apart =
        looking.look_at_the_two_directories(directory, destination, &of_directory, &of_destination);
    // In one and the same directory every name is taken by the item itself, and there is
    // nothing to say about one item or another.
    if apart {
        looking.look_at_the_items(&items, destination, &of_directory, home)?;
    }
    Ok(looking.conclude())
}

/// A survey as it goes on.
struct Looking<'reporter, 'output, 'directory> {
    /// The directory the items are in.
    directory: &'directory AbsolutePath,
    /// The disk the items are on.
    source_device: u64,
    /// Whether the items are to be moved, not copied.
    moving: bool,
    /// Whether the move is a renaming, so that nothing under the items is looked at.
    by_renaming: bool,
    /// What is known about the destination's disk.
    volume: Volume,
    /// Writes the `Progress` lines, when there is somebody to read them.
    reporter: Option<&'reporter mut Reporter<'output>>,
    /// What was found so far.
    found: Found,
    /// What stands in the way, by kind.
    troubles: BTreeMap<Trouble, Counted>,
    /// The links, for the warning about them.
    links: Counted,
    /// The aliases, for the warning about them.
    aliases: Counted,
    /// The locked items of a copy, for the warning about them.
    locked: Counted,
    /// For a move to another disk: the directories that are emptied when the originals are
    /// removed, which takes leave to change each of them.
    directories_to_empty: Vec<PathBuf>,
}

impl Looking<'_, '_, '_> {
    /// Notes that the item at `path` is in the way, for the reason `trouble`.
    fn trouble(&mut self, trouble: Trouble, path: &Path) {
        self.troubles
            .entry(trouble)
            .or_default()
            .add(path, self.directory.as_path());
    }

    /// Notes something that is in the way of the whole of it.
    fn refuse(&mut self, what: String) {
        self.found.refused.push(about_all_of_it(what));
    }

    /// What can be said from the two directories alone: that they are one and the same, and
    /// whether the user may add to the one and, for a move, take out of the other. `false`
    /// when they are one and the same.
    fn look_at_the_two_directories(
        &mut self,
        directory: &AbsolutePath,
        destination: &AbsolutePath,
        of_directory: &fs::Metadata,
        of_destination: &fs::Metadata,
    ) -> bool {
        let is_the_same = of_directory.dev() == of_destination.dev()
            && of_directory.ino() == of_destination.ino();
        if is_the_same {
            self.refuse(format!("the items are in {} already", destination.as_str()));
            return false;
        }
        const NO_LEAVE: &str =
            "you have no permission to change it, or it is on a disk that is read-only";
        let mut directories = vec![destination.as_path()];
        if self.moving {
            directories.push(directory.as_path());
        }
        // Without an answer from the shell there is no forecast, and the system has the
        // last word when the items are copied.
        let access = access_of(&directories).unwrap_or_default();
        let why_closed = |metadata: &fs::Metadata, index: usize| {
            if is_locked(metadata) {
                Some("it is locked")
            } else if access.get(index).is_some_and(|access| !access.may_change()) {
                Some(NO_LEAVE)
            } else {
                None
            }
        };
        if let Some(reason) = why_closed(of_destination, 0) {
            self.refuse(format!(
                "nothing can be added to {}: {reason}",
                destination.as_str()
            ));
        }
        if self.moving {
            if let Some(reason) = why_closed(of_directory, 1) {
                self.refuse(format!(
                    "nothing can be taken out of {}: {reason}",
                    directory.as_str()
                ));
            }
        }
        true
    }

    /// Looks at each of the items, and at what is under it unless the move is a renaming.
    fn look_at_the_items(
        &mut self,
        items: &[Item],
        destination: &AbsolutePath,
        of_directory: &fs::Metadata,
        home: &AbsolutePath,
    ) -> Result<(), NotSurveyed> {
        let real_destination = fs::canonicalize(destination.as_path()).ok();
        let never = NeverTrashed::in_directory(self.directory, home);
        // In a directory with the sticky bit, only an item's owner takes it out.
        let owner_only = self.moving && of_directory.mode() & STICKY != 0;
        let user = if owner_only { user_id() } else { None };
        for item in items {
            let path = item.path.as_path();
            let Ok(metadata) = fs::symlink_metadata(path) else {
                self.trouble(Trouble::Gone, path);
                continue;
            };
            self.look_at_the_name(item, destination);
            if metadata.is_dir() {
                let holds_destination = fs::canonicalize(path).ok().is_some_and(|real_item| {
                    real_destination
                        .as_ref()
                        .is_some_and(|destination| destination.starts_with(&real_item))
                });
                if holds_destination {
                    self.refuse(format!(
                        "{} is inside {}, which would go into itself",
                        destination.as_str(),
                        item.name
                    ));
                    continue;
                }
            }
            if self.moving {
                let is_someone_elses = user.is_some_and(|user| {
                    user != 0 && user != metadata.uid() && user != of_directory.uid()
                });
                if let Some(reason) = never.holds_what_must_stay(&item.path, &metadata) {
                    self.refuse(format!("{} stays where it is: {reason}", item.name));
                    continue;
                }
                if is_someone_elses {
                    self.refuse(format!(
                        "{} stays where it is: it is someone else's, and only its owner may \
                         move it",
                        item.name
                    ));
                    continue;
                }
            }
            if self.by_renaming {
                self.look_at_what_is_renamed(path, &metadata);
            } else if self.look_at(path, &metadata) && !self.look_below(path) {
                return Err(NotSurveyed::NobodyReads);
            }
        }
        Ok(())
    }

    /// Whether the item's name, or the name its unfinished copy would have, is taken in the
    /// destination. A link that leads nowhere takes a name too.
    fn look_at_the_name(&mut self, item: &Item, destination: &AbsolutePath) {
        let is_there = |name: &str| {
            destination
                .child(name)
                .is_some_and(|path| fs::symlink_metadata(path.as_path()).is_ok())
        };
        if is_there(&item.name) {
            self.trouble(Trouble::NameTaken, item.path.as_path());
        } else if !self.by_renaming && is_there(&format!("{}{PARTIAL_ENDING}", item.name)) {
            self.trouble(Trouble::UnfinishedCopyInTheWay, item.path.as_path());
        }
    }

    /// One item of a move that is a renaming: it is counted, and what would keep it from
    /// leaving its directory is noted. What is under it goes along as it is.
    fn look_at_what_is_renamed(&mut self, path: &Path, metadata: &fs::Metadata) {
        let kind = metadata.file_type();
        if kind.is_symlink() {
            self.found.links += 1;
            self.links.add(path, self.directory.as_path());
        } else if kind.is_dir() {
            self.found.directories += 1;
            // Moving a directory changes the directory itself, so the user must be let to.
            self.directories_to_empty.push(path.to_path_buf());
        } else {
            self.found.files += 1;
        }
        if is_locked(metadata) {
            self.trouble(Trouble::Locked, path);
        }
    }

    /// Counts the item at `path`, whose own metadata is `metadata`, and notes what about it
    /// is in the way or worth knowing. `true` for a directory whose content is to be looked
    /// at next.
    fn look_at(&mut self, path: &Path, metadata: &fs::Metadata) -> bool {
        let kind = metadata.file_type();
        if is_locked(metadata) {
            // A locked original cannot be removed. Its copy can be made, and is locked too.
            if self.moving {
                self.trouble(Trouble::Locked, path);
            } else {
                self.locked.add(path, self.directory.as_path());
            }
        }
        if kind.is_symlink() {
            self.found.links += 1;
            self.found.needed += self.volume.room_for_a_small_item();
            self.links.add(path, self.directory.as_path());
            if !self.volume.takes_links() {
                self.trouble(Trouble::LinkNotTaken, path);
            }
            return false;
        }
        if kind.is_dir() {
            self.found.directories += 1;
            self.found.needed += self.volume.room_for_a_small_item();
            if metadata.dev() != self.source_device {
                self.trouble(Trouble::OtherDisk, path);
                return false;
            }
            if in_the_cloud(metadata) {
                self.trouble(Trouble::InTheCloud, path);
                return false;
            }
            if self.moving {
                self.directories_to_empty.push(path.to_path_buf());
            }
            return true;
        }
        if kind.is_file() {
            self.look_at_a_file(path, metadata);
            return false;
        }
        let trouble = if kind.is_char_device() {
            Trouble::CharacterDevice
        } else if kind.is_block_device() {
            Trouble::BlockDevice
        } else if kind.is_fifo() {
            Trouble::NamedPipe
        } else if kind.is_socket() {
            Trouble::Socket
        } else {
            Trouble::UnknownKind
        };
        self.trouble(trouble, path);
        false
    }

    /// Counts a regular file, and notes what about it is in the way or worth knowing.
    fn look_at_a_file(&mut self, path: &Path, metadata: &fs::Metadata) {
        let size = metadata.len();
        self.found.files += 1;
        self.found.bytes += size;
        self.found.needed += self.volume.room_for_a_file(size);
        if metadata.nlink() > 1 {
            self.trouble(Trouble::HardLink, path);
        }
        if self
            .volume
            .largest_file()
            .is_some_and(|largest| size > largest)
        {
            self.trouble(Trouble::TooLarge, path);
        }
        if in_the_cloud(metadata) {
            // Reading it would download it.
            self.trouble(Trouble::InTheCloud, path);
            return;
        }
        // Opening the file is the one sure way to know that it can be read, and its first
        // bytes say whether it is an alias.
        match begins_like_an_alias(path) {
            Err(_) => self.trouble(Trouble::FileNotRead, path),
            Ok(true) => {
                self.found.aliases += 1;
                self.aliases.add(path, self.directory.as_path());
            }
            Ok(false) => {}
        }
    }

    /// Looks at everything under the directory `top`. `false` means that a `Progress` line
    /// could not be written, and the survey stopped.
    fn look_below(&mut self, top: &Path) -> bool {
        let mut to_read: Vec<PathBuf> = vec![top.to_path_buf()];
        while let Some(directory) = to_read.pop() {
            let Ok(entries) = fs::read_dir(&directory) else {
                self.trouble(Trouble::DirectoryNotRead, &directory);
                continue;
            };
            for entry in entries {
                let Ok(entry) = entry else {
                    self.trouble(Trouble::DirectoryNotRead, &directory);
                    break;
                };
                let path = entry.path();
                // An entry's metadata is its own: a link is not followed.
                match entry.metadata() {
                    Err(_) => self.trouble(Trouble::NotLookedAt, &path),
                    Ok(metadata) => {
                        if self.look_at(&path, &metadata) {
                            to_read.push(path);
                        }
                    }
                }
            }
            let items = self.found.directories + self.found.files + self.found.links;
            let bytes = self.found.bytes;
            if let Some(reporter) = self.reporter.as_mut() {
                if !reporter.report(items, bytes) {
                    return false;
                }
            }
        }
        true
    }

    /// Puts together what was found: asks about the directories a move has to change, sets
    /// the room that is needed against the room there is, and says each kind of trouble and
    /// each thing worth knowing once.
    fn conclude(mut self) -> Found {
        if self.moving {
            let directories = std::mem::take(&mut self.directories_to_empty);
            let access = access_of(&directories).unwrap_or_default();
            for (directory, access) in directories.iter().zip(access) {
                if !access.may_change() {
                    self.trouble(Trouble::DirectoryNotChanged, directory);
                }
            }
        }
        for (trouble, counted) in std::mem::take(&mut self.troubles) {
            let what = trouble.in_a_sentence(counted.count);
            self.found.refused.push(counted.into_finding(what));
        }
        if !self.by_renaming {
            self.set_room_against_need();
            if !self.volume.keeps_permissions() {
                self.found.warned.push(about_all_of_it(
                    "the destination's disk does not keep who may read and change an item, so \
                     the copies are open to everyone who uses the disk"
                        .to_string(),
                ));
            }
        }
        let locked = std::mem::take(&mut self.locked);
        if locked.count > 0 {
            let what = if locked.count == 1 {
                "1 item is locked, and so is its copy: it cannot be changed or deleted until \
                 it is unlocked"
                    .to_string()
            } else {
                format!(
                    "{} items are locked, and so are their copies: they cannot be changed or \
                     deleted until they are unlocked",
                    locked.count
                )
            };
            self.found.warned.push(locked.into_finding(what));
        }
        let links = std::mem::take(&mut self.links);
        if links.count > 0 {
            let what = if links.count == 1 {
                "1 link goes as a link: it leads where it led before, which from the new \
                 place may be somewhere else, or nowhere"
                    .to_string()
            } else {
                format!(
                    "{} links go as links: each leads where it led before, which from the \
                     new place may be somewhere else, or nowhere",
                    links.count
                )
            };
            self.found.warned.push(links.into_finding(what));
        }
        let aliases = std::mem::take(&mut self.aliases);
        if aliases.count > 0 {
            let what = if aliases.count == 1 {
                "1 file is an alias of the macOS desktop; it is copied as it is, and keeps \
                 pointing at the original"
                    .to_string()
            } else {
                format!(
                    "{} files are aliases of the macOS desktop; they are copied as they are, \
                     and keep pointing at the originals",
                    aliases.count
                )
            };
            self.found.warned.push(aliases.into_finding(what));
        }
        self.found
    }

    /// Sets the room the copy needs against the room the destination's disk has.
    fn set_room_against_need(&mut self) {
        self.found.available = self.volume.available;
        let Some(available) = self.volume.available else {
            return;
        };
        if self.found.needed <= available {
            return;
        }
        if !self.found.same_disk {
            self.refuse("the destination's disk has less room than the items take".to_string());
        } else if self.volume.kind.as_deref() != Some("apfs") {
            // On APFS a copy on the same disk shares its bytes with the original and takes
            // no room. Whether another disk does the same cannot be told beforehand.
            self.found.warned.push(about_all_of_it(
                "the disk has less room than the items take, so the copy fits only if the \
                 disk can share the bytes of a copy with its original"
                    .to_string(),
            ));
        }
    }
}

/// Whether the file at `path` begins with what a file made by "Make Alias" begins with. An
/// error when the file cannot be opened or read.
fn begins_like_an_alias(path: &Path) -> std::io::Result<bool> {
    let mut beginning = [0u8; 16];
    let mut file = fs::File::open(path)?;
    let mut read = 0;
    while read < beginning.len() {
        match file.read(&mut beginning[read..])? {
            0 => return Ok(false),
            more => read += more,
        }
    }
    Ok(&beginning == ALIAS_BEGINS_WITH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_trouble_is_said_for_one_item_and_for_several() {
        assert_eq!(
            Trouble::HardLink.in_a_sentence(1),
            "1 file has more than one name (hard links); a copy would be a file of its own, \
             no longer one with the others"
        );
        assert_eq!(
            Trouble::NamedPipe.in_a_sentence(3),
            "3 named pipes cannot be copied"
        );
        assert_eq!(
            Trouble::NameTaken.in_a_sentence(1),
            "the destination already has an item of this name"
        );
        assert_eq!(
            Trouble::NameTaken.in_a_sentence(2),
            "the destination already has items of these 2 names"
        );
        assert_eq!(
            Trouble::OtherDisk.in_a_sentence(1),
            "1 directory is a disk of its own, mounted here"
        );
        assert_eq!(
            Trouble::InTheCloud.in_a_sentence(4),
            "4 items are still in the cloud, and copying would download them"
        );
        assert_eq!(
            Trouble::DirectoryNotChanged.in_a_sentence(1),
            "1 directory cannot be taken away: you have no permission to change it"
        );
    }

    #[test]
    fn a_finding_names_the_first_few_items_from_the_directory_they_are_in() {
        let mut counted = Counted::default();
        for number in 0..8 {
            counted.add(
                Path::new(&format!("/a/b/sub/file{number}.txt")),
                Path::new("/a/b"),
            );
        }
        let finding = counted.into_finding("8 files cannot be read".to_string());
        assert_eq!(finding.count, 8);
        assert_eq!(
            finding.examples,
            [
                "sub/file0.txt",
                "sub/file1.txt",
                "sub/file2.txt",
                "sub/file3.txt",
                "sub/file4.txt"
            ]
        );
    }
}
