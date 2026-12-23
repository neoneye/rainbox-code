//! `Permissions`: who may do what with an item, and who owns it.
//!
//! The permission bits and the numbers of the owner and the group are read from the item.
//! Their names are the system's to tell, and it is asked through `stat`, which knows the
//! accounts wherever they are kept: one run names both. When it cannot be asked, or has no
//! name for a number, the answer has the number alone.
//!
//! The answer also says who the Commander runs as, from `id`: with the permissions of an
//! item that tells which of them count for the Commander, and so why it may not read a file.
//!
//! Beside the bits a system keeps more that decides what may be done with an item: flags
//! (macOS hides an item or locks it with one), an access control list, and extended
//! attributes (macOS marks a downloaded file with one). They are asked of the system's own
//! tools too: `ls` on macOS, which writes the list and the attributes in one run, and
//! `lsattr`, `getfacl` and `getfattr` elsewhere. A tool that is not there, or that fails,
//! leaves its part of the answer out. An attribute can hold data nothing else shows, so each
//! is told with its size and with what `hidden_data` takes it for.

use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::process::{Command, Stdio};

use crate::path::AbsolutePath;
use crate::protocol::{ExtendedAttribute, Holder, ItemPermissions, Line, RunsAs};
use crate::worker::desktop::Desktop;
use crate::worker::failure_from;
use crate::worker::hidden_data::attribute;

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
    let runs_as = runs_as(Desktop::of_this_build());
    // An owner `stat` gave no name for has one all the same when it is the user the worker
    // runs as, whose name `id` gave.
    let with_the_known_name = |mut permissions: ItemPermissions| {
        if let Some(runs_as) = &runs_as {
            if permissions.owner.name.is_none() && permissions.owner.id == runs_as.user.id {
                permissions.owner.name = runs_as.user.name.clone();
            }
        }
        permissions
    };
    let target = if of_item.file_type().is_symlink() {
        fs::metadata(path.as_path())
            .ok()
            .map(|of_target| Box::new(with_the_known_name(described(&of_target, path, true))))
    } else {
        None
    };
    Line::Permissions {
        item: Box::new(with_the_known_name(described(&of_item, path, false))),
        target,
        runs_as: runs_as.map(Box::new),
    }
}

/// The permissions and holders that `metadata` gives, with the names the system has for the
/// holders. `metadata` is that of the item at `path`, or with `of_target` that of what the
/// link at `path` points at.
fn described(metadata: &Metadata, path: &AbsolutePath, of_target: bool) -> ItemPermissions {
    let desktop = Desktop::of_this_build();
    let (owner_name, group_name) = names_command(desktop, path, of_target)
        .and_then(|(program, arguments)| output_of(&program, &arguments))
        .map(|written| names_in(&written, metadata.uid(), metadata.gid()))
        .unwrap_or((None, None));
    let beside = beside_the_bits(desktop, metadata, path, of_target);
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
        flags: beside.flags,
        access_control: beside.access_control,
        extended_attributes: beside.extended_attributes,
    }
}

/// Who this worker runs as, which is who the Commander is to the system: `id` is asked for
/// the number of the user, for the name, and for the numbers of the user's groups. `None`
/// on a desktop without `id`, or when it does not answer with numbers.
fn runs_as(desktop: Desktop) -> Option<RunsAs> {
    let program = match desktop {
        Desktop::MacOs => "/usr/bin/id",
        Desktop::Other => "id",
        Desktop::Windows => return None,
    };
    let ask = |option: &str| output_of(program, &[option.to_string()]);
    let user_id = numbers_in(&ask("-u")?)?.first().copied()?;
    let groups = numbers_in(&ask("-G")?)?;
    let name = ask("-un")
        .map(|written| written.trim().to_string())
        .filter(|name| !name.is_empty() && *name != user_id.to_string());
    Some(RunsAs {
        user: Holder { id: user_id, name },
        groups,
    })
}

/// The numbers in what `id` wrote, which has spaces between them; `None` when a word of it
/// is no number.
pub fn numbers_in(written: &str) -> Option<Vec<u32>> {
    written
        .split_whitespace()
        .map(|word| word.parse::<u32>().ok())
        .collect()
}

/// The entries of the access control list and the extended attributes of the item at
/// `path`, which `metadata` is of; each is `None` when the system could not be asked.
pub fn list_and_attributes(
    metadata: &Metadata,
    path: &AbsolutePath,
) -> (Option<Vec<String>>, Option<Vec<ExtendedAttribute>>) {
    let beside = beside_the_bits(Desktop::of_this_build(), metadata, path, false);
    (beside.access_control, beside.extended_attributes)
}

/// What a system keeps about an item beside its permission bits; each part is `None` when
/// the system has no such thing or could not be asked.
#[derive(Default)]
struct BesideTheBits {
    flags: Option<Vec<String>>,
    access_control: Option<Vec<String>>,
    extended_attributes: Option<Vec<ExtendedAttribute>>,
}

/// The flags, the access control list and the extended attributes of the item `metadata` is
/// of: the item at `path`, or with `of_target` what the link at `path` points at.
///
/// The tools are asked about a link when they are given the path of one, so what a link
/// points at is asked about by its own path, with every link on the way resolved.
fn beside_the_bits(
    desktop: Desktop,
    metadata: &Metadata,
    path: &AbsolutePath,
    of_target: bool,
) -> BesideTheBits {
    let asked_about: Option<String> = if of_target {
        fs::canonicalize(path.as_path())
            .ok()
            .and_then(|resolved| resolved.to_str().map(str::to_string))
    } else {
        Some(path.as_str().to_string())
    };
    let Some(asked_about) = asked_about else {
        return BesideTheBits::default();
    };
    match desktop {
        Desktop::MacOs => {
            let (program, arguments) = macos_list_command(&asked_about);
            let listed = output_of(program, &arguments)
                .and_then(|written| macos_listed_in(&written, metadata.ino()));
            let (access_control, extended_attributes) = match listed {
                Some((entries, attributes)) => (Some(entries), Some(attributes)),
                None => (None, None),
            };
            BesideTheBits {
                flags: macos_flag_bits(metadata).map(macos_flag_names),
                access_control,
                extended_attributes,
            }
        }
        // A link has none of the three of its own there; `lsattr` refuses one.
        Desktop::Other if metadata.file_type().is_symlink() => BesideTheBits::default(),
        Desktop::Other => {
            let ask = |program: &str, options: &[&str]| {
                let mut arguments: Vec<String> = options.iter().map(|o| o.to_string()).collect();
                arguments.push("--".to_string());
                arguments.push(asked_about.clone());
                output_of(program, &arguments)
            };
            BesideTheBits {
                flags: ask("lsattr", &["-d"]).map(|written| lsattr_flags_in(&written)),
                // Without the header, with the path as it is given, and nothing at all for
                // an item whose list says no more than its permission bits do.
                access_control: ask("getfacl", &["-c", "-s", "-p"])
                    .map(|written| lines_that_are_no_comment(&written)),
                // The names in every namespace, with the values, which tell the sizes. It
                // fails when one value may not be read, and is then asked for the names.
                extended_attributes: ask(
                    "getfattr",
                    &["--absolute-names", "-m", "-", "-d", "-e", "hex"],
                )
                .map(|written| getfattr_values_in(&written))
                .or_else(|| {
                    ask("getfattr", &["--absolute-names", "-m", "-"])
                        .map(|written| getfattr_names_in(&written))
                }),
            }
        }
        Desktop::Windows => BesideTheBits::default(),
    }
}

/// The flags of macOS, by the names `ls -lO` writes and `chflags` takes. The ones below
/// `0x10000` are the owner's to set, the others the system's.
const MACOS_FLAGS: [(u32, &str); 15] = [
    (0x0000_0001, "nodump"),
    (0x0000_0002, "uchg"),
    (0x0000_0004, "uappnd"),
    (0x0000_0008, "opaque"),
    (0x0000_0020, "compressed"),
    (0x0000_0040, "tracked"),
    (0x0000_0080, "datavault"),
    (0x0000_8000, "hidden"),
    (0x0001_0000, "arch"),
    (0x0002_0000, "schg"),
    (0x0004_0000, "sappnd"),
    (0x0008_0000, "restricted"),
    (0x0010_0000, "sunlnk"),
    (0x0080_0000, "firmlink"),
    (0x4000_0000, "dataless"),
];

/// The names of the flags set in `bits`, and for bits that have no name here their number
/// in hexadecimal, so that nothing that is set goes untold.
pub fn macos_flag_names(bits: u32) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut unnamed = bits;
    for (bit, name) in MACOS_FLAGS {
        if bits & bit != 0 {
            names.push(name.to_string());
            unnamed &= !bit;
        }
    }
    if unnamed != 0 {
        names.push(format!("{unnamed:#x}"));
    }
    names
}

/// The flags macOS keeps on the item.
#[cfg(target_os = "macos")]
fn macos_flag_bits(metadata: &Metadata) -> Option<u32> {
    use std::os::macos::fs::MetadataExt as _;
    Some(metadata.st_flags())
}

/// Only macOS has those flags.
#[cfg(not(target_os = "macos"))]
fn macos_flag_bits(_metadata: &Metadata) -> Option<u32> {
    None
}

/// `ls` for the one item at `path` itself, in the long form with its access control list
/// (`e`) and its extended attributes (`@`), and with the number of the file first (`i`).
/// `d` keeps it from listing a directory, and `q` has it write `?` for a character of the
/// name that is no letter to print, so that the name stays on the first line whatever it
/// holds.
pub fn macos_list_command(path: &str) -> (&'static str, Vec<String>) {
    ("/bin/ls", vec!["-ldei@q".to_string(), path.to_string()])
}

/// The entries of the access control list and the extended attributes in what that `ls`
/// wrote. Under the line of the item itself, an attribute is a line that begins
/// with a tab, with its size after another tab; an entry is a line with its number and a
/// colon before it, ` 0: group:everyone deny delete`.
///
/// `None` when `ls` wrote about another file than the one the worker read, which has the
/// number `file_number`: a name in `/dev/fd` stands for one file to the worker and for
/// another to `ls`, and what `ls` says about its own is nothing to tell about the item.
pub fn macos_listed_in(
    written: &str,
    file_number: u64,
) -> Option<(Vec<String>, Vec<ExtendedAttribute>)> {
    let of_the_item = written.lines().next()?;
    let number_written = of_the_item.split_whitespace().next()?.parse::<u64>().ok()?;
    if number_written != file_number {
        return None;
    }
    let mut entries: Vec<String> = Vec::new();
    let mut attributes: Vec<ExtendedAttribute> = Vec::new();
    for line in written.lines().skip(1) {
        if let Some(told) = line.strip_prefix('\t') {
            let (name, size) = told.split_once('\t').unwrap_or((told, ""));
            attributes.push(attribute(name, size.trim().parse::<u64>().ok()));
            continue;
        }
        if let Some((number, entry)) = line.trim_start().split_once(": ") {
            let is_a_number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
            if is_a_number {
                entries.push(entry.to_string());
            }
        }
    }
    Some((entries, attributes))
}

/// The letters `lsattr` and `chattr` have for the flags of a file system, with what the
/// letter stands for.
const LSATTR_FLAGS: [(char, &str); 22] = [
    ('a', "append only"),
    ('A', "no access time updates"),
    ('c', "compressed"),
    ('C', "no copy on write"),
    ('d', "no dump"),
    ('D', "synchronous directory updates"),
    ('e', "extent format"),
    ('E', "encrypted"),
    ('F', "case-insensitive lookups"),
    ('i', "immutable"),
    ('I', "indexed directory"),
    ('j', "data journaling"),
    ('m', "not compressed"),
    ('N', "inline data"),
    ('P', "project hierarchy"),
    ('s', "secure deletion"),
    ('S', "synchronous updates"),
    ('t', "no tail merging"),
    ('T', "top of directory hierarchy"),
    ('u', "undeletable"),
    ('V', "verity"),
    ('x', "direct access"),
];

/// The flags in what `lsattr -d` wrote: one line, with a letter for each flag that is set
/// and `-` for one that is not, and then the path. A flag is told as its letter with what
/// it stands for, `i (immutable)`, and a letter that has no words here alone.
pub fn lsattr_flags_in(written: &str) -> Vec<String> {
    let letters = written.split_whitespace().next().unwrap_or("");
    letters
        .chars()
        .filter(|letter| *letter != '-')
        .map(
            |letter| match LSATTR_FLAGS.iter().find(|(known, _)| *known == letter) {
                Some((_, words)) => format!("{letter} ({words})"),
                None => letter.to_string(),
            },
        )
        .collect()
}

/// The attributes in what `getfattr` wrote with their values in hexadecimal: a line with
/// `name=0x68656c6c6f` for each, two digits to a byte, and the name alone for one that
/// holds nothing. A `=` in a name is written `\075`, so the first one ends the name.
pub fn getfattr_values_in(written: &str) -> Vec<ExtendedAttribute> {
    lines_that_are_no_comment(written)
        .iter()
        .map(|line| match line.split_once('=') {
            Some((name, value)) => {
                let digits = value.strip_prefix("0x").map(str::len);
                attribute(name, digits.map(|count| count as u64 / 2))
            }
            None => attribute(line, Some(0)),
        })
        .collect()
}

/// The attributes in what `getfattr` wrote without their values: a name on each line.
fn getfattr_names_in(written: &str) -> Vec<ExtendedAttribute> {
    lines_that_are_no_comment(written)
        .iter()
        .map(|name| attribute(name, None))
        .collect()
}

/// The lines of what `getfacl` or `getfattr` wrote that say something: not the empty ones,
/// and not those that begin with `#`, which name the file.
pub fn lines_that_are_no_comment(written: &str) -> Vec<String> {
    written
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// The program, with its arguments, that writes four lines about the item at `path`: the
/// numbers of its owner and its group, and then their names; with `of_target`, about what
/// the link there points at. `None` on a desktop that has no such program.
///
/// macOS has the `stat` of BSD, where `%n` in a format is a new line; elsewhere `stat` takes
/// the format after `-c`, and the new line is in the format itself.
pub fn names_command(
    desktop: Desktop,
    path: &AbsolutePath,
    of_target: bool,
) -> Option<(String, Vec<String>)> {
    let (program, format) = match desktop {
        Desktop::MacOs => ("/usr/bin/stat", ["-f", "%u%n%g%n%Su%n%Sg"]),
        Desktop::Other => ("stat", ["-c", "%u\n%g\n%U\n%G"]),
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

/// The names of the owner and the group in what `stat` wrote: four lines, the numbers of the
/// owner and the group and then their names. For a number it has no name for, `stat` writes
/// the number itself, or `UNKNOWN`; that is no name, and neither is an empty line.
///
/// A name is taken only when `stat` wrote the number the worker read from the item,
/// `owner_id` or `group_id`. A name in `/dev/fd` stands for one file to the worker and for
/// another to `stat`, and the name of who holds the other file is not the name of who holds
/// this one.
fn names_in(written: &str, owner_id: u32, group_id: u32) -> (Option<String>, Option<String>) {
    let lines: Vec<&str> = written.lines().map(str::trim).collect();
    let name_for = |id: u32, number_line: usize, name_line: usize| {
        let number_written = lines.get(number_line)?.parse::<u32>().ok()?;
        let name = *lines.get(name_line)?;
        let is_a_name = !name.is_empty() && name != "UNKNOWN" && name != id.to_string();
        (number_written == id && is_a_name).then(|| name.to_string())
    };
    (name_for(owner_id, 0, 2), name_for(group_id, 1, 3))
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
                texts(&["-f", "%u%n%g%n%Su%n%Sg", "/Users/you/notes.txt"])
            ))
        );
        assert_eq!(
            names_command(Desktop::MacOs, &item, true),
            Some((
                "/usr/bin/stat".to_string(),
                texts(&["-L", "-f", "%u%n%g%n%Su%n%Sg", "/Users/you/notes.txt"])
            ))
        );
        assert_eq!(
            names_command(Desktop::Other, &item, true),
            Some((
                "stat".to_string(),
                texts(&["-L", "-c", "%u\n%g\n%U\n%G", "/Users/you/notes.txt"])
            ))
        );
        assert_eq!(names_command(Desktop::Windows, &item, false), None);
    }

    #[test]
    fn the_numbers_of_id_are_read_and_anything_else_is_no_answer() {
        assert_eq!(numbers_in("501\n"), Some(vec![501]));
        assert_eq!(numbers_in("20 12 61 80\n"), Some(vec![20, 12, 61, 80]));
        assert_eq!(numbers_in(""), Some(vec![]));
        assert_eq!(numbers_in("20 staff\n"), None);
        assert_eq!(numbers_in("-1\n"), None);
    }

    #[test]
    fn the_flags_of_macos_have_the_names_its_tools_write() {
        assert_eq!(macos_flag_names(0), Vec::<String>::new());
        assert_eq!(macos_flag_names(0x8000), texts(&["hidden"]));
        // In the order of the bits: the owner's flags, then the system's.
        assert_eq!(
            macos_flag_names(0x0008_8002),
            texts(&["uchg", "hidden", "restricted"])
        );
        assert_eq!(macos_flag_names(0x0010_0000), texts(&["sunlnk"]));
        // Bits without a name are told as their number.
        assert_eq!(
            macos_flag_names(0x8000 | 0x10 | 0x200),
            texts(&["hidden", "0x210"])
        );
    }

    #[test]
    fn the_list_and_the_attributes_are_the_lines_under_the_item() {
        assert_eq!(
            macos_list_command("/Users/you/notes.txt"),
            ("/bin/ls", texts(&["-ldei@q", "/Users/you/notes.txt"]))
        );
        let written = "4711 -rw-r--r--@ 1 you  staff  0 Jan  1  1999 /Users/you/notes.txt\n\
                       \tcom.apple.provenance\t11 \n\
                       \tcom.example.note\t5 \n \
                       0: group:everyone deny delete\n \
                       1: user:you inherited allow read,write\n";
        assert_eq!(
            macos_listed_in(written, 4711),
            Some((
                texts(&[
                    "group:everyone deny delete",
                    "user:you inherited allow read,write"
                ]),
                vec![
                    attribute("com.apple.provenance", Some(11)),
                    attribute("com.example.note", Some(5))
                ]
            ))
        );
        // What is written about another file than the worker's is no answer.
        assert_eq!(macos_listed_in(written, 4712), None);
        // An item that has neither, and a name that looks like an entry: it is on the
        // first line, which is the item's.
        let plain =
            "12 -rw-r--r--  1 you  staff  0 Jan  1  1999 /Users/you/odd? 0: user:x allow write\n";
        assert_eq!(macos_listed_in(plain, 12), Some((vec![], vec![])));
        assert_eq!(macos_listed_in("", 12), None);
    }

    #[test]
    fn the_flags_of_lsattr_are_its_letters_with_their_words() {
        assert_eq!(
            lsattr_flags_in("----ia--------e------- /home/you/notes.txt\n"),
            texts(&["i (immutable)", "a (append only)", "e (extent format)"])
        );
        assert_eq!(
            lsattr_flags_in("---------------------- /home/you/notes.txt\n"),
            Vec::<String>::new()
        );
        // A letter that has no words here is told alone.
        assert_eq!(lsattr_flags_in("-Z- /home/you/notes.txt\n"), texts(&["Z"]));
        assert_eq!(lsattr_flags_in(""), Vec::<String>::new());
    }

    #[test]
    fn what_getfacl_and_getfattr_write_is_read_without_the_lines_that_name_the_file() {
        assert_eq!(
            lines_that_are_no_comment(
                "user::rw-\nuser:you:r--\ngroup::r--\nmask::r--\nother::---\n\n"
            ),
            texts(&[
                "user::rw-",
                "user:you:r--",
                "group::r--",
                "mask::r--",
                "other::---"
            ])
        );
        assert_eq!(
            lines_that_are_no_comment(
                "# file: /home/you/notes.txt\nuser.note\nsecurity.selinux\n\n"
            ),
            texts(&["user.note", "security.selinux"])
        );
        assert_eq!(lines_that_are_no_comment(""), Vec::<String>::new());
    }

    #[test]
    fn the_sizes_of_attributes_are_counted_from_the_values_getfattr_writes() {
        assert_eq!(
            getfattr_values_in(
                "# file: /home/you/notes.txt\nuser.note=0x68656c6c6f\nuser.empty\n\
                 user.odd\\075name=0x00\n\n"
            ),
            vec![
                attribute("user.note", Some(5)),
                attribute("user.empty", Some(0)),
                attribute("user.odd\\075name", Some(1))
            ]
        );
        assert_eq!(
            getfattr_names_in("# file: /home/you/notes.txt\nsecurity.selinux\n\n"),
            vec![attribute("security.selinux", None)]
        );
    }

    #[test]
    fn the_names_are_the_two_lines_unless_a_line_is_no_name() {
        let named = |owner: &str, group: &str| {
            (
                (!owner.is_empty()).then(|| owner.to_string()),
                (!group.is_empty()).then(|| group.to_string()),
            )
        };
        assert_eq!(
            names_in("501\n20\nyou\nstaff\n", 501, 20),
            named("you", "staff")
        );
        // A number without a name comes back as the number, or as UNKNOWN.
        assert_eq!(
            names_in("501\n20\n501\nstaff\n", 501, 20),
            named("", "staff")
        );
        assert_eq!(
            names_in("501\n20\nyou\nUNKNOWN\n", 501, 20),
            named("you", "")
        );
        // A name that is another number than the holder's own is a name.
        assert_eq!(names_in("501\n20\n20\n501\n", 501, 20), named("20", "501"));
        assert_eq!(names_in("501\n20\nyou\n", 501, 20), named("you", ""));
        assert_eq!(names_in("", 501, 20), named("", ""));
        // What `stat` wrote about a file of another owner, or of another group, names
        // nobody for this one.
        assert_eq!(names_in("0\n0\nroot\nwheel\n", 501, 20), named("", ""));
        assert_eq!(names_in("501\n0\nyou\nwheel\n", 501, 20), named("you", ""));
        assert_eq!(
            names_in("0\n20\nroot\nstaff\n", 501, 20),
            named("", "staff")
        );
    }
}
