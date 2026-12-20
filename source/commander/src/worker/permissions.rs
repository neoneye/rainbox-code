//! `Permissions`: who may do what with an item, and who owns it.
//!
//! The permission bits and the numbers of the owner and the group are read from the item.
//! Their names are the system's to tell, and it is asked through `stat`, which knows the
//! accounts wherever they are kept: one run names both. When it cannot be asked, or has no
//! name for a number, the answer has the number alone.

use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::process::{Command, Stdio};

use crate::path::AbsolutePath;
use crate::protocol::{Holder, ItemPermissions, Line};
use crate::worker::desktop::Desktop;
use crate::worker::failure_from;

/// The bits of a mode that are permissions: read, write and execute for the owner, the group
/// and everyone else, and above them set-user-id, set-group-id and the sticky bit.
const PERMISSION_BITS: u32 = 0o7777;

/// `Permissions` for the item at `path`: those of the item itself, and for a link that leads
/// somewhere also those of what it points at. An `Error` when the item cannot be read.
pub fn permissions(path: &AbsolutePath) -> Line {
    let of_item = match fs::symlink_metadata(path.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => return failure_from(&error, "read", path),
    };
    let target = if of_item.file_type().is_symlink() {
        fs::metadata(path.as_path())
            .ok()
            .map(|of_target| Box::new(described(&of_target, path, true)))
    } else {
        None
    };
    Line::Permissions {
        item: described(&of_item, path, false),
        target,
    }
}

/// The permissions and holders that `metadata` gives, with the names the system has for the
/// holders. `metadata` is that of the item at `path`, or with `of_target` that of what the
/// link at `path` points at.
fn described(metadata: &Metadata, path: &AbsolutePath, of_target: bool) -> ItemPermissions {
    let (owner_name, group_name) = names_command(Desktop::of_this_build(), path, of_target)
        .and_then(|(program, arguments)| output_of(&program, &arguments))
        .map(|written| names_in(&written, metadata.uid(), metadata.gid()))
        .unwrap_or((None, None));
    ItemPermissions {
        mode: metadata.mode() & PERMISSION_BITS,
        owner: Holder {
            id: metadata.uid(),
            name: owner_name,
        },
        group: Holder {
            id: metadata.gid(),
            name: group_name,
        },
    }
}

/// The program, with its arguments, that writes the name of the owner of the item at `path`
/// and under it the name of its group; with `of_target`, of what the link there points at.
/// `None` on a desktop that has no such program.
///
/// macOS has the `stat` of BSD, where `%n` in a format is a new line; elsewhere `stat` takes
/// the format after `-c`, and the new line is in the format itself.
pub fn names_command(
    desktop: Desktop,
    path: &AbsolutePath,
    of_target: bool,
) -> Option<(String, Vec<String>)> {
    let (program, format) = match desktop {
        Desktop::MacOs => ("/usr/bin/stat", ["-f", "%Su%n%Sg"]),
        Desktop::Other => ("stat", ["-c", "%U\n%G"]),
        Desktop::Windows => return None,
    };
    let mut arguments: Vec<String> = Vec::new();
    if of_target {
        arguments.push("-L".to_string());
    }
    arguments.extend(format.map(str::to_string));
    arguments.push(path.as_str().to_string());
    Some((program.to_string(), arguments))
}

/// What `program` wrote to its standard output when run with `arguments`; `None` when it
/// could not be started or said that it failed.
fn output_of(program: &str, arguments: &[String]) -> Option<String> {
    let output = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The names of the owner and the group in what `stat` wrote: the first line and the second.
/// For a number it has no name for, `stat` writes the number itself, or `UNKNOWN`; that is no
/// name, and neither is an empty line.
fn names_in(written: &str, owner_id: u32, group_id: u32) -> (Option<String>, Option<String>) {
    let mut lines = written.lines();
    let mut name_for = |id: u32| {
        let name = lines.next()?.trim();
        let is_a_name = !name.is_empty() && name != "UNKNOWN" && name != id.to_string();
        is_a_name.then(|| name.to_string())
    };
    let owner = name_for(owner_id);
    let group = name_for(group_id);
    (owner, group)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that must be absolute already.
    fn path(text: &str) -> AbsolutePath {
        AbsolutePath::try_from(text.to_string()).unwrap()
    }

    /// Owned texts.
    fn texts(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn macos_asks_the_stat_of_bsd_and_other_desktops_the_one_with_a_format_after_c() {
        let item = path("/Users/you/notes.txt");
        assert_eq!(
            names_command(Desktop::MacOs, &item, false),
            Some((
                "/usr/bin/stat".to_string(),
                texts(&["-f", "%Su%n%Sg", "/Users/you/notes.txt"])
            ))
        );
        assert_eq!(
            names_command(Desktop::MacOs, &item, true),
            Some((
                "/usr/bin/stat".to_string(),
                texts(&["-L", "-f", "%Su%n%Sg", "/Users/you/notes.txt"])
            ))
        );
        assert_eq!(
            names_command(Desktop::Other, &item, true),
            Some((
                "stat".to_string(),
                texts(&["-L", "-c", "%U\n%G", "/Users/you/notes.txt"])
            ))
        );
        assert_eq!(names_command(Desktop::Windows, &item, false), None);
    }

    #[test]
    fn the_names_are_the_two_lines_unless_a_line_is_no_name() {
        let named = |owner: &str, group: &str| {
            (
                (!owner.is_empty()).then(|| owner.to_string()),
                (!group.is_empty()).then(|| group.to_string()),
            )
        };
        assert_eq!(names_in("you\nstaff\n", 501, 20), named("you", "staff"));
        // A number without a name comes back as the number, or as UNKNOWN.
        assert_eq!(names_in("501\nstaff\n", 501, 20), named("", "staff"));
        assert_eq!(names_in("you\nUNKNOWN\n", 501, 20), named("you", ""));
        // A name that is another number than the holder's own is a name.
        assert_eq!(names_in("20\n501\n", 501, 20), named("20", "501"));
        assert_eq!(names_in("you\n", 501, 20), named("you", ""));
        assert_eq!(names_in("", 501, 20), named("", ""));
    }
}
