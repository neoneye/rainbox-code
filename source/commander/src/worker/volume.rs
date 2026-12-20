//! What can be told about the disk a directory is on before anything is written to it: how
//! much room it has, in what pieces it gives the room out, and what kind of file system it
//! is. A flash drive is usually FAT, which holds no file of 4 GB or more and keeps no
//! permissions.
//!
//! The system is asked through its own programs, `df`, `mount`, and `diskutil` or `stat`,
//! the way the worker asks the shell about access: the standard library has no call for either, and the system's
//! calls take code that the compiler cannot check, which this program forbids itself.

use std::path::Path;
use std::process::{Command, Stdio};

/// The largest file FAT holds: one byte less than 4 GB.
const LARGEST_FILE_ON_FAT: u64 = 4 * 1024 * 1024 * 1024 - 1;
/// The pieces a disk is taken to give its room out in when the system did not tell: what
/// most disks use.
const USUAL_BLOCK: u64 = 4096;
/// The size of the file macOS puts beside an item on a disk of the FAT family.
const COMPANION_FILE: u64 = 4096;

/// What is known about one disk. Each part is `None` when the system did not tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Volume {
    /// How many bytes can still be written to it.
    pub available: Option<u64>,
    /// The kind of file system, as `mount` names it: `apfs`, `msdos`, `exfat`, `ext4`.
    pub kind: Option<String>,
    /// The size of the pieces it gives its room out in, in bytes. A file takes whole pieces,
    /// so on a large flash drive, where a piece can be 128 kB, a small file takes far more
    /// than its bytes.
    pub block: Option<u64>,
}

impl Volume {
    /// The disk that `directory` is on.
    pub fn of(directory: &Path) -> Volume {
        let Some(space) = run("df", &["-P", "-k"], Some(directory))
            .as_deref()
            .and_then(space_from_df)
        else {
            return Volume::default();
        };
        let kind = run("mount", &[], None)
            .as_deref()
            .and_then(|mounts| kind_from_mount(mounts, &space.mounted_on));
        Volume {
            available: Some(space.available),
            kind,
            block: block_of(Path::new(&space.mounted_on)),
        }
    }

    /// `bytes` in whole pieces of the disk.
    fn in_whole_blocks(&self, bytes: u64) -> u64 {
        let block = self.block.unwrap_or(USUAL_BLOCK).max(1);
        bytes.div_ceil(block).saturating_mul(block)
    }

    /// What macOS writes beside each item on a disk of the FAT family, in bytes: a file
    /// called `._NAME`, for the extended attributes, which such a disk has no place for.
    /// Nearly every item has some, so every item is counted as having the file.
    fn beside_each_item(&self) -> u64 {
        if cfg!(target_os = "macos") && self.is_of_the_fat_family() {
            self.in_whole_blocks(COMPANION_FILE)
        } else {
            0
        }
    }

    /// About how much room a file of `size` bytes takes on the disk.
    pub fn room_for_a_file(&self, size: u64) -> u64 {
        self.in_whole_blocks(size)
            .saturating_add(self.beside_each_item())
    }

    /// About how much room a directory or a link takes on the disk, without what is in it.
    pub fn room_for_a_small_item(&self) -> u64 {
        self.in_whole_blocks(1)
            .saturating_add(self.beside_each_item())
    }

    /// Whether the file system is FAT (not exFAT, which has none of FAT's limits on size).
    fn is_fat(&self) -> bool {
        self.kind
            .as_deref()
            .is_some_and(|kind| ["msdos", "vfat", "fat", "fat32"].contains(&kind))
    }

    /// Whether the file system is one of the FAT family, exFAT included.
    fn is_of_the_fat_family(&self) -> bool {
        self.is_fat() || self.kind.as_deref() == Some("exfat")
    }

    /// The size of the largest file the disk holds, when it has such a limit.
    pub fn largest_file(&self) -> Option<u64> {
        self.is_fat().then_some(LARGEST_FILE_ON_FAT)
    }

    /// Whether a link can be made on the disk. The FAT family has no links; macOS makes
    /// them there all the same, as small files of its own kind, and other systems do not.
    pub fn takes_links(&self) -> bool {
        cfg!(target_os = "macos") || !self.is_of_the_fat_family()
    }

    /// Whether the disk keeps who may read and change an item. The FAT family does not.
    pub fn keeps_permissions(&self) -> bool {
        !self.is_of_the_fat_family()
    }
}

/// What `program` writes when it is run with `arguments` and then `path`; `None` when it
/// cannot be run or says that it failed.
fn run(program: &str, arguments: &[&str], path: Option<&Path>) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments);
    if let Some(path) = path {
        command.arg(path);
    }
    let output = command
        // The plain words and numbers of the system, whatever the user's language is.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

/// The size of the pieces the disk mounted on `mounted_on` gives its room out in. macOS
/// says it with `diskutil info`, other systems with `stat -f -c %S`.
fn block_of(mounted_on: &Path) -> Option<u64> {
    if cfg!(target_os = "macos") {
        run("diskutil", &["info"], Some(mounted_on))
            .as_deref()
            .and_then(block_from_diskutil)
    } else {
        run("stat", &["-f", "-c", "%S"], Some(mounted_on))?
            .trim()
            .parse()
            .ok()
            .filter(|block| *block > 0)
    }
}

/// Reads the size of a disk's pieces from what `diskutil info` writes: among its lines,
/// `Allocation Block Size:     4096 Bytes`.
fn block_from_diskutil(text: &str) -> Option<u64> {
    let line = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("Allocation Block Size:"))?;
    let block: u64 = line.split_whitespace().next()?.parse().ok()?;
    (block > 0).then_some(block)
}

/// The room on a disk, and where the disk is mounted.
#[derive(Debug, PartialEq, Eq)]
struct Space {
    /// How many bytes can still be written.
    available: u64,
    /// The directory the disk is mounted on.
    mounted_on: String,
}

/// Reads the answer of `df -P -k PATH`: a heading and one line,
/// `NAME  BLOCKS  USED  AVAILABLE  CAPACITY%  MOUNTED-ON`, counted in blocks of 1024 bytes.
/// The name and the mount point may hold spaces, so the line is read from the one word that
/// cannot: the capacity, which ends in `%`.
fn space_from_df(text: &str) -> Option<Space> {
    let line = text.lines().nth(1)?;
    let words: Vec<&str> = line.split_whitespace().collect();
    let capacity_at = words.iter().position(|word| {
        word.strip_suffix('%')
            .is_some_and(|number| number.parse::<u64>().is_ok())
    })?;
    let available_blocks: u64 = words.get(capacity_at.checked_sub(1)?)?.parse().ok()?;
    // What follows the capacity, with its own spaces.
    let capacity = words[capacity_at];
    let after_capacity = &line[line.find(capacity)? + capacity.len()..];
    let mounted_on = after_capacity.trim();
    if mounted_on.is_empty() {
        return None;
    }
    Some(Space {
        available: available_blocks.saturating_mul(1024),
        mounted_on: mounted_on.to_string(),
    })
}

/// The kind of the file system mounted on `mounted_on`, from what `mount` lists. A line is
/// `DEVICE on DIRECTORY (KIND, option, ...)` on macOS and the BSDs, and
/// `DEVICE on DIRECTORY type KIND (option, ...)` on Linux.
fn kind_from_mount(mounts: &str, mounted_on: &str) -> Option<String> {
    let bsd = format!(" on {mounted_on} (");
    let linux = format!(" on {mounted_on} type ");
    for line in mounts.lines() {
        let kind = if let Some(at) = line.find(&bsd) {
            line[at + bsd.len()..].split([',', ')']).next()
        } else if let Some(at) = line.find(&linux) {
            line[at + linux.len()..].split_whitespace().next()
        } else {
            None
        };
        if let Some(kind) = kind.map(str::trim).filter(|kind| !kind.is_empty()) {
            return Some(kind.to_lowercase());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_and_the_mount_point_are_read_from_df() {
        let text = "Filesystem   1024-blocks       Used Available Capacity  Mounted on\n\
                    /dev/disk3s5  1948455240 1733836716 184612444    91%    /System/Volumes/Data\n";
        assert_eq!(
            space_from_df(text),
            Some(Space {
                available: 184_612_444 * 1024,
                mounted_on: "/System/Volumes/Data".to_string(),
            })
        );
        // Spaces in the name of what is mounted, and in where it is mounted.
        let text = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                    //you@files.example/My Share 65392 2 65390 1% /Volumes/My Flash Drive\n";
        assert_eq!(
            space_from_df(text),
            Some(Space {
                available: 65_390 * 1024,
                mounted_on: "/Volumes/My Flash Drive".to_string(),
            })
        );
        assert_eq!(space_from_df("Filesystem 1024-blocks Used\n"), None);
        assert_eq!(space_from_df("heading\nno numbers here\n"), None);
        assert_eq!(space_from_df(""), None);
    }

    #[test]
    fn the_kind_of_a_file_system_is_read_from_mount() {
        let macos = "/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)\n\
                     /dev/disk3s5 on /System/Volumes/Data (apfs, local, journaled, nobrowse)\n\
                     /dev/disk4s1 on /Volumes/My Flash Drive (msdos, local, nodev, nosuid, noowners)\n";
        assert_eq!(
            kind_from_mount(macos, "/Volumes/My Flash Drive"),
            Some("msdos".to_string())
        );
        assert_eq!(kind_from_mount(macos, "/"), Some("apfs".to_string()));
        assert_eq!(kind_from_mount(macos, "/Volumes/Other"), None);
        let linux = "/dev/sda2 on / type ext4 (rw,relatime)\n\
                     /dev/sdb1 on /media/you/FLASH type vfat (rw,nosuid,nodev,uid=1000)\n";
        assert_eq!(
            kind_from_mount(linux, "/media/you/FLASH"),
            Some("vfat".to_string())
        );
        assert_eq!(kind_from_mount(linux, "/"), Some("ext4".to_string()));
    }

    #[test]
    fn a_fat_disk_has_limits_that_other_disks_do_not() {
        let disk = |kind: &str| Volume {
            available: Some(1),
            kind: Some(kind.to_string()),
            block: None,
        };
        assert_eq!(disk("msdos").largest_file(), Some(4_294_967_295));
        assert_eq!(disk("vfat").largest_file(), Some(4_294_967_295));
        assert_eq!(disk("exfat").largest_file(), None);
        assert_eq!(disk("apfs").largest_file(), None);
        assert!(!disk("msdos").keeps_permissions());
        assert!(!disk("exfat").keeps_permissions());
        assert!(disk("apfs").keeps_permissions());
        assert!(disk("ext4").takes_links());
        // A disk nothing is known about is not held to any limit.
        assert_eq!(Volume::default().largest_file(), None);
        assert!(Volume::default().keeps_permissions());
    }

    #[test]
    fn the_size_of_a_disks_pieces_is_read_from_diskutil() {
        let text = "   Device Identifier:         disk4s1\n\
                    \x20  Device Block Size:         512 Bytes\n\
                    \x20  Allocation Block Size:     2048 Bytes\n\
                    \x20  Media OS Use Only:         No\n";
        assert_eq!(block_from_diskutil(text), Some(2048));
        assert_eq!(
            block_from_diskutil("   Device Block Size:   512 Bytes\n"),
            None
        );
        assert_eq!(
            block_from_diskutil("   Allocation Block Size:     0 Bytes\n"),
            None
        );
        assert_eq!(block_from_diskutil(""), None);
    }

    #[test]
    fn a_file_takes_whole_pieces_of_the_disk() {
        let disk = |kind: &str, block: Option<u64>| Volume {
            available: Some(1),
            kind: Some(kind.to_string()),
            block,
        };
        // A disk nothing is known about is taken to give out pieces of 4096 bytes.
        assert_eq!(Volume::default().room_for_a_file(0), 0);
        assert_eq!(Volume::default().room_for_a_file(1), 4096);
        assert_eq!(Volume::default().room_for_a_file(4097), 8192);
        assert_eq!(Volume::default().room_for_a_small_item(), 4096);
        let large_pieces = disk("ext4", Some(131_072));
        assert_eq!(large_pieces.room_for_a_file(200), 131_072);
        assert_eq!(large_pieces.room_for_a_small_item(), 131_072);
        // On macOS a file of 4096 bytes comes beside each item on a FAT disk.
        let beside = if cfg!(target_os = "macos") { 4096 } else { 0 };
        let flash = disk("msdos", Some(2048));
        assert_eq!(flash.room_for_a_file(200), 2048 + beside);
        assert_eq!(flash.room_for_a_small_item(), 2048 + beside);
        let large_flash = disk("exfat", Some(131_072));
        let beside = if cfg!(target_os = "macos") {
            131_072
        } else {
            0
        };
        assert_eq!(large_flash.room_for_a_file(200), 131_072 + beside);
    }
}
