//! The worker process, run for real: list, read, send, decide whether a page runs, reveal,
//! assess what a delete would take, and move to the Trash.

mod common;

use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use commander::path::AbsolutePath;
use commander::protocol::{
    AttributeKind, ByteRange, BytesAt, ComparedBy, Comparison, Day, Entry, EntryKind,
    ExtendedAttribute, FailureKind, FileVersion, Finding, FollowChange, HowDifferent, Kept, Line,
    Operation, PartKind, RequestedRange, SearchAs, SearchIn, TreeNode, Written, ZoneChange,
    MAX_EDITED,
};
use common::{
    fresh_directory, run_worker, run_worker_for_bytes, run_worker_with_environment,
    run_worker_with_input, TestDirectory,
};

/// A path that must be absolute already.
fn absolute(path: &Path) -> AbsolutePath {
    AbsolutePath::try_from(path.to_str().expect("a UTF-8 path").to_string()).expect("absolute")
}

/// Lists `directory` and gives the entries; fails the test on anything else.
fn entries_of(directory: &Path) -> Vec<Entry> {
    let lines = run_worker(&Operation::List {
        directory: absolute(directory),
    });
    assert_eq!(lines.len(), 1);
    match lines.into_iter().next().unwrap() {
        Line::Listing { entries, .. } => entries,
        other => panic!("expected a listing, got {other:?}"),
    }
}

/// The one line the worker answers with, which must be an error.
fn failure_of(operation: &Operation) -> (FailureKind, String) {
    let lines = run_worker(operation);
    assert_eq!(lines.len(), 1);
    match lines.into_iter().next().unwrap() {
        Line::Error { kind, error } => (kind, error),
        other => panic!("expected an error, got {other:?}"),
    }
}

/// Decodes padded standard base64.
fn decode(text: &str) -> Vec<u8> {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::new();
    for chunk in text.as_bytes().chunks(4) {
        let mut group = 0u32;
        let mut sextets = 0;
        for &character in chunk {
            if character == b'=' {
                group <<= 6;
            } else {
                let value = alphabet.iter().position(|&entry| entry == character);
                group = (group << 6) | value.expect("a base64 character") as u32;
                sextets += 1;
            }
        }
        for index in 0..sextets - 1 {
            bytes.push((group >> (16 - 8 * index)) as u8);
        }
    }
    bytes
}

#[test]
fn list_has_directories_first_then_files_in_name_order() {
    let directory = fresh_directory("list-order");
    fs::create_dir(directory.join("b")).unwrap();
    fs::create_dir(directory.join("A")).unwrap();
    fs::write(directory.join("c.txt"), b"hello").unwrap();
    fs::write(directory.join("B.txt"), b"").unwrap();
    fs::write(directory.join(".hidden"), b"").unwrap();
    let entries = entries_of(&directory);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["A", "b", ".hidden", "B.txt", "c.txt"]);
    let kinds: Vec<EntryKind> = entries.iter().map(|entry| entry.kind).collect();
    assert_eq!(
        kinds,
        [
            EntryKind::Dir,
            EntryKind::Dir,
            EntryKind::File,
            EntryKind::File,
            EntryKind::File
        ]
    );
    assert_eq!(entries[4].size, Some(5));
    assert_eq!(entries[0].size, None);
    assert!(entries.iter().all(|entry| entry.mtime.is_some()));
}

#[test]
fn root_has_no_parent() {
    let lines = run_worker(&Operation::List {
        directory: absolute(Path::new("/")),
    });
    match &lines[0] {
        Line::Listing { path, parent, .. } => {
            assert_eq!(path.as_str(), "/");
            assert!(parent.is_none());
        }
        other => panic!("expected a listing, got {other:?}"),
    }
}

#[test]
fn links_report_their_target() {
    let directory = fresh_directory("list-links");
    fs::create_dir(directory.join("real")).unwrap();
    symlink("real", directory.join("to_dir")).unwrap();
    symlink("missing", directory.join("to_nothing")).unwrap();
    let entries = entries_of(&directory);
    let find = |name: &str| entries.iter().find(|entry| entry.name == name).unwrap();
    let to_dir = find("to_dir");
    assert_eq!(to_dir.kind, EntryKind::Dir);
    assert_eq!(to_dir.link.as_deref(), Some("real"));
    assert!(!to_dir.broken);
    let to_nothing = find("to_nothing");
    assert_eq!(to_nothing.kind, EntryKind::Other);
    assert_eq!(to_nothing.link.as_deref(), Some("missing"));
    assert!(to_nothing.broken);
    // Only a link has times of a link.
    assert!(find("real").link_times.is_none());
    assert!(to_dir.link_times.is_some());
    assert!(to_nothing.link_times.is_some());
}

#[test]
fn a_link_reports_the_absolute_path_of_what_it_points_at() {
    let directory = fresh_directory("list-link-paths");
    fs::create_dir(directory.join("real")).unwrap();
    fs::create_dir_all(directory.join("deep/down")).unwrap();
    // A path that goes up from the directory the link is in.
    symlink("../../real", directory.join("deep/down/up")).unwrap();
    // A link to a link, and a link that leads nowhere.
    symlink("real", directory.join("to_dir")).unwrap();
    symlink("to_dir", directory.join("again")).unwrap();
    symlink("missing/below", directory.join("to_nothing")).unwrap();
    // A way through another link: `..` goes up from where that link leads, which is not
    // where the path as it is written would go up from.
    symlink("deep/down", directory.join("alias")).unwrap();
    symlink("alias/../../real", directory.join("through")).unwrap();
    symlink("alias/../nothing", directory.join("through_to_nothing")).unwrap();
    // The directory of the test may itself be reached through a link.
    let real_directory = fs::canonicalize(&directory).unwrap();
    let path_of = |listed: &Path, name: &str| {
        let entries = entries_of(listed);
        let entry = entries.iter().find(|entry| entry.name == name).unwrap();
        entry.link_path.clone().map(PathBuf::from)
    };
    let real = Some(real_directory.join("real"));
    assert_eq!(path_of(&directory.join("deep/down"), "up"), real);
    assert_eq!(path_of(&directory, "to_dir"), real);
    assert_eq!(path_of(&directory, "again"), real);
    assert_eq!(path_of(&directory, "through"), real);
    assert_eq!(
        path_of(&directory, "to_nothing"),
        Some(real_directory.join("missing/below"))
    );
    assert_eq!(
        path_of(&directory, "through_to_nothing"),
        Some(real_directory.join("deep/nothing"))
    );
    // What is no link has no such path.
    assert_eq!(path_of(&directory, "real"), None);
}

/// What `Permissions` answers for the item at `path`: those of the item, and of its target.
fn permissions_of(
    path: &Path,
) -> (
    commander::protocol::ItemPermissions,
    Option<commander::protocol::ItemPermissions>,
) {
    let lines = run_worker(&Operation::Permissions {
        path: absolute(path),
    });
    assert_eq!(lines.len(), 1);
    match lines.into_iter().next().unwrap() {
        Line::Permissions { item, target, .. } => (*item, target.map(|target| *target)),
        other => panic!("not permissions: {other:?}"),
    }
}

#[test]
fn the_permissions_of_an_item_are_its_bits_and_who_holds_it() {
    use std::os::unix::fs::MetadataExt;
    let directory = fresh_directory("permissions").real();
    let file = directory.join("notes.txt");
    fs::write(&file, "x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let folder = directory.join("shared");
    fs::create_dir(&folder).unwrap();
    // The sticky bit is among the bits that are told.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o1775)).unwrap();

    let (of_file, target) = permissions_of(&file);
    assert_eq!(of_file.mode, 0o640);
    assert!(target.is_none());
    // The file is this user's, and the system has a name for the user and for the group.
    let metadata = fs::metadata(&file).unwrap();
    assert_eq!(of_file.owner.id, metadata.uid());
    assert_eq!(of_file.group.id, metadata.gid());
    let named = |holder: &commander::protocol::Holder| {
        holder.name.as_deref().is_some_and(|name| !name.is_empty())
    };
    assert!(named(&of_file.owner), "{:?}", of_file.owner);
    assert!(named(&of_file.group), "{:?}", of_file.group);

    let (of_folder, _) = permissions_of(&folder);
    assert_eq!(of_folder.mode, 0o1775);
    assert_eq!(of_folder.owner, of_file.owner);

    // The answer says who the worker runs as: the user this test runs as, who made the
    // file and so owns it, and who is in a group at least.
    let lines = run_worker(&Operation::Permissions {
        path: absolute(&file),
    });
    match &lines[0] {
        Line::Permissions { runs_as, .. } => {
            let runs_as = runs_as.as_ref().expect("who the worker runs as");
            assert_eq!(runs_as.user, of_file.owner);
            assert!(!runs_as.groups.is_empty());
        }
        other => panic!("not permissions: {other:?}"),
    }
}

/// Whether `program` ran with `arguments` and said that it succeeded.
#[cfg(target_os = "macos")]
fn ran(program: &str, arguments: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(arguments)
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(target_os = "macos")]
#[test]
fn macos_tells_the_flags_the_access_control_list_and_the_extended_attributes() {
    let directory = fresh_directory("permissions-beside").real();
    let plain = directory.join("plain.txt");
    let marked = directory.join("marked.txt");
    fs::write(&plain, "x").unwrap();
    fs::write(&marked, "x").unwrap();
    let marked_text = marked.to_str().unwrap();
    assert!(ran("/usr/bin/chflags", &["hidden", marked_text]));
    assert!(ran(
        "/bin/chmod",
        &["+a", "everyone deny delete", marked_text]
    ));
    assert!(ran(
        "/usr/bin/xattr",
        &["-w", "com.example.note", "hello", marked_text]
    ));
    symlink("marked.txt", directory.join("to_marked")).unwrap();

    // A file nothing was done to: no flag and no list. The system may put an attribute of
    // its own on a new file, so only the one of this test is looked for.
    let (of_plain, _) = permissions_of(&plain);
    assert_eq!(of_plain.flags, Some(vec![]));
    assert_eq!(of_plain.access_control, Some(vec![]));
    let attributes = of_plain.extended_attributes.expect("the attributes");
    assert!(!attributes.iter().any(|a| a.name == "com.example.note"));

    let (of_marked, _) = permissions_of(&marked);
    assert_eq!(of_marked.flags, Some(vec!["hidden".to_string()]));
    assert_eq!(
        of_marked.access_control,
        Some(vec!["group:everyone deny delete".to_string()])
    );
    let attributes = of_marked
        .extended_attributes
        .clone()
        .expect("the attributes");
    assert!(
        attributes.contains(&ExtendedAttribute {
            name: "com.example.note".to_string(),
            size: Some(5),
            kind: AttributeKind::Unexpected,
        }),
        "{attributes:?}"
    );

    // The link has none of it; what it points at has all of it.
    let (of_link, target) = permissions_of(&directory.join("to_marked"));
    assert_eq!(of_link.flags, Some(vec![]));
    assert_eq!(of_link.access_control, Some(vec![]));
    let attributes = of_link.extended_attributes.expect("the attributes");
    assert!(!attributes.iter().any(|a| a.name == "com.example.note"));
    assert_eq!(target, Some(of_marked));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_tells_a_resource_fork_with_its_size_and_ordinary_notes_apart() {
    let directory = fresh_directory("permissions-hidden-data").real();
    let file = directory.join("notes.txt");
    fs::write(&file, "x").unwrap();
    fs::write(file.join("..namedfork/rsrc"), [7u8; 20_000]).unwrap();
    assert!(ran(
        "/usr/bin/xattr",
        &[
            "-w",
            "com.apple.TextEncoding",
            "utf-8;134217984",
            file.to_str().unwrap()
        ]
    ));
    let (of_file, _) = permissions_of(&file);
    let attributes = of_file.extended_attributes.expect("the attributes");
    let kind_and_size = |name: &str| {
        let found = attributes.iter().find(|a| a.name == name);
        found.map(|a| (a.kind, a.size))
    };
    assert_eq!(
        kind_and_size("com.apple.ResourceFork"),
        Some((AttributeKind::ResourceFork, Some(20_000)))
    );
    assert_eq!(
        kind_and_size("com.apple.TextEncoding"),
        Some((AttributeKind::Ordinary, Some(15)))
    );
    // A directory has no resource fork, and other data can be put on it all the same.
    let folder = directory.join("shared");
    fs::create_dir(&folder).unwrap();
    assert!(ran(
        "/usr/bin/xattr",
        &["-w", "payload", "hello", folder.to_str().unwrap()]
    ));
    let (of_folder, _) = permissions_of(&folder);
    let attributes = of_folder.extended_attributes.expect("the attributes");
    assert!(attributes
        .iter()
        .any(|a| a.name == "payload" && a.kind == AttributeKind::Unexpected));
}

#[test]
fn a_link_has_its_own_permissions_and_those_of_what_it_points_at() {
    let directory = fresh_directory("permissions-link").real();
    let file = directory.join("notes.txt");
    fs::write(&file, "x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    symlink("notes.txt", directory.join("to_notes")).unwrap();
    symlink("missing", directory.join("to_nothing")).unwrap();

    let (of_link, target) = permissions_of(&directory.join("to_notes"));
    let target = target.expect("those of the file");
    assert_eq!(target.mode, 0o600);
    assert_eq!(target, permissions_of(&file).0);
    assert_eq!(of_link.owner, target.owner);
    // The link's own bits are not the file's: a link is not kept from anyone.
    assert_ne!(of_link.mode, 0o600);

    // A link that points at nothing has only its own.
    let (of_broken, target) = permissions_of(&directory.join("to_nothing"));
    assert!(target.is_none());
    assert_eq!(of_broken.owner, of_link.owner);

    // An item that is not there has none.
    let lines = run_worker(&Operation::Permissions {
        path: absolute(&directory.join("missing")),
    });
    match &lines[0] {
        Line::Error { kind, error } => {
            assert_eq!(*kind, FailureKind::NotFound);
            assert!(error.starts_with("cannot read "), "{error}");
        }
        other => panic!("expected an error, got {other:?}"),
    }
}

#[cfg(target_os = "macos")]
#[test]
fn the_files_a_worker_has_open_are_listed_without_the_listing_itself() {
    use std::os::unix::fs::MetadataExt;

    // `/dev/fd` shows the files the program that looks has open. The worker has its three
    // channels open, and, while it reads the directory, the directory.
    let open_files = Path::new("/dev/fd");
    let entries = entries_of(open_files);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    for channel in ["0", "1", "2"] {
        assert!(names.contains(&channel), "{names:?}");
    }
    // The system keeps no time of making for a channel, and says the start of 1970; the
    // listing has no such time to show.
    for entry in &entries {
        assert_eq!(entry.created, None, "{entry:?}");
    }
    // The directory that is being read is not among them: it would be a directory with
    // the times of `/dev/fd` itself, and the next worker could not be asked about it.
    let of_directory = fs::metadata(open_files).unwrap();
    let modified = of_directory
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    for entry in &entries {
        let is_the_directory = entry.kind == EntryKind::Dir
            && entry
                .mtime
                .is_some_and(|mtime| (mtime - modified).abs() < 0.001);
        assert!(!is_the_directory, "{entry:?}");
    }

    // What is told about a channel is what the worker read from it: it belongs to the
    // user the worker runs as, and nothing a program said about a channel of its own is
    // taken for the access control list or the extended attributes.
    let (of_input, _) = permissions_of(Path::new("/dev/fd/0"));
    let me = fs::metadata(fresh_directory("whose-channel"))
        .unwrap()
        .uid();
    assert_eq!(of_input.owner.id, me);
    assert!(of_input.owner.name.is_some(), "{:?}", of_input.owner);
    assert_eq!(of_input.access_control, None);
    assert_eq!(of_input.extended_attributes, None);

    // A name there that no file is open under says more than the system's two words.
    let lines = run_worker(&Operation::Permissions {
        path: absolute(Path::new("/dev/fd/250")),
    });
    match &lines[0] {
        Line::Error { error, .. } => {
            assert!(
                error.starts_with("cannot read /dev/fd/250: Bad file descriptor: the name stands for a file that a program has open"),
                "{error}"
            );
        }
        other => panic!("expected an error, got {other:?}"),
    }
}

/// Whether the listing of `directory` says that it may be changed.
fn listed_as_writable(directory: &Path) -> Option<bool> {
    let lines = run_worker(&Operation::List {
        directory: absolute(directory),
    });
    match &lines[0] {
        Line::Listing { writable, .. } => *writable,
        other => panic!("expected a listing, got {other:?}"),
    }
}

#[test]
fn a_listing_says_whether_its_directory_may_be_changed() {
    let directory = fresh_directory("list-writable");
    let open = directory.join("open");
    let closed = directory.join("closed");
    fs::create_dir(&open).unwrap();
    fs::create_dir(&closed).unwrap();
    // Listing needs r and x; changing what is in the directory needs w.
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o555)).unwrap();
    assert_eq!(listed_as_writable(&open), Some(true));
    assert_eq!(listed_as_writable(&closed), Some(false));
    // The root of the disk is not for a user to change.
    assert_eq!(listed_as_writable(Path::new("/")), Some(false));
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn an_access_control_list_that_denies_adding_makes_a_directory_unchangeable() {
    let directory = fresh_directory("list-writable-acl");
    let denied = directory.join("denied");
    fs::create_dir(&denied).unwrap();
    assert_eq!(listed_as_writable(&denied), Some(true));
    // The permission letters still say rwx for the owner.
    let changed = Command::new("/bin/chmod")
        .args(["+a", "everyone deny add_file,add_subdirectory,delete_child"])
        .arg(&denied)
        .status()
        .unwrap();
    assert!(changed.success());
    assert_eq!(listed_as_writable(&denied), Some(false));
}

#[test]
fn a_listing_says_which_special_kind_an_item_is() {
    use commander::protocol::SpecialKind;

    let directory = fresh_directory("list-special-kinds");
    fs::write(directory.join("plain.txt"), "x").unwrap();
    fs::create_dir(directory.join("folder")).unwrap();
    let made = Command::new("mkfifo")
        .arg(directory.join("pipe"))
        .status()
        .unwrap();
    assert!(made.success());
    // A socket's path must be short, so it is made in /tmp and moved to its place.
    let short_path = format!("/tmp/commander-test-kinds-{}.socket", std::process::id());
    let _ = fs::remove_file(&short_path);
    let _socket = std::os::unix::net::UnixListener::bind(&short_path).unwrap();
    fs::rename(&short_path, directory.join("socket")).unwrap();
    symlink("pipe", directory.join("to-pipe")).unwrap();
    symlink("/dev/null", directory.join("to-null")).unwrap();
    symlink("missing", directory.join("to-nothing")).unwrap();

    let entries = entries_of(&directory);
    let special_of = |name: &str| {
        let entry = entries.iter().find(|entry| entry.name == name).unwrap();
        (entry.kind, entry.special)
    };
    assert_eq!(
        special_of("pipe"),
        (EntryKind::Other, Some(SpecialKind::Pipe))
    );
    assert_eq!(
        special_of("socket"),
        (EntryKind::Other, Some(SpecialKind::Socket))
    );
    // A link has the kind of what it points at.
    assert_eq!(
        special_of("to-pipe"),
        (EntryKind::Other, Some(SpecialKind::Pipe))
    );
    assert_eq!(
        special_of("to-null"),
        (EntryKind::Other, Some(SpecialKind::CharacterDevice))
    );
    // A link that points at nothing, a file and a directory have none.
    assert_eq!(special_of("to-nothing"), (EntryKind::Other, None));
    assert_eq!(special_of("plain.txt"), (EntryKind::File, None));
    assert_eq!(special_of("folder"), (EntryKind::Dir, None));
}

#[test]
fn a_directory_that_links_to_itself_is_listed_with_the_link() {
    // Only the reading itself is left out of a listing: a link that leads back to the
    // directory it is in is an item of the disk, and stays.
    let directory = fresh_directory("list-link-to-itself");
    fs::create_dir(directory.join("inner")).unwrap();
    symlink(".", directory.join("here")).unwrap();
    let entries = entries_of(&directory);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, vec!["here", "inner"]);
}

#[test]
fn a_link_has_its_own_times_beside_those_of_what_it_points_at() {
    let directory = fresh_directory("list-link-times");
    let file = directory.join("old.txt");
    fs::write(&file, "x").unwrap();
    // The file was last changed long ago, on the first day of 1999; the link is made today.
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(915_148_800);
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    symlink("old.txt", directory.join("to_old")).unwrap();
    symlink("missing", directory.join("to_nothing")).unwrap();

    let entries = entries_of(&directory);
    let find = |name: &str| entries.iter().find(|entry| entry.name == name).unwrap();
    let old = find("old.txt");
    assert_eq!(old.mtime, Some(915_148_800.0));

    // The row of the link says what the file says, and the link's own times are apart.
    let to_old = find("to_old");
    assert_eq!(to_old.mtime, old.mtime);
    assert_eq!(to_old.created, old.created);
    let of_link = to_old.link_times.as_ref().expect("the link's times");
    assert!(
        of_link.mtime > 915_148_800.0 + 86_400.0,
        "{}",
        of_link.mtime
    );

    // A link that points at nothing has only its own times, and its row carries them.
    let to_nothing = find("to_nothing");
    let of_link = to_nothing.link_times.as_ref().expect("the link's times");
    assert_eq!(to_nothing.mtime, Some(of_link.mtime));

    // This system keeps when an item was made: not before it was last changed, for a file
    // made a moment ago, and for the links.
    if let Some(created) = find("to_nothing").created {
        assert!(created > 915_148_800.0 + 86_400.0, "{created}");
        assert_eq!(of_link.created, Some(created));
    }
}

#[test]
fn a_directory_reached_through_a_link_keeps_its_own_path() {
    let directory = fresh_directory("list-through-link");
    fs::create_dir(directory.join("real")).unwrap();
    fs::write(directory.join("real").join("inside.txt"), b"x").unwrap();
    symlink("real", directory.join("link")).unwrap();
    let link = directory.join("link");
    let lines = run_worker(&Operation::List {
        directory: absolute(&link),
    });
    match &lines[0] {
        Line::Listing {
            path,
            parent,
            entries,
            ..
        } => {
            assert_eq!(path.as_str(), link.to_str().unwrap());
            assert_eq!(
                parent.as_ref().map(|parent| parent.as_str()),
                directory.to_str()
            );
            let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
            assert_eq!(names, vec!["inside.txt"]);
        }
        other => panic!("expected a listing, got {other:?}"),
    }
}

#[test]
fn a_path_that_cannot_be_listed_is_an_error() {
    let directory = fresh_directory("list-errors");
    let file = directory.join("plain.txt");
    fs::write(&file, b"x").unwrap();
    let (kind, error) = failure_of(&Operation::List {
        directory: absolute(&file),
    });
    assert_eq!(kind, FailureKind::NotADirectory);
    assert!(error.starts_with("cannot open "), "{error}");
    assert!(error.contains(file.to_str().unwrap()), "{error}");
    let missing = directory.join("missing");
    let (kind, error) = failure_of(&Operation::List {
        directory: absolute(&missing),
    });
    assert_eq!(kind, FailureKind::NotFound);
    assert!(error.starts_with("cannot open "), "{error}");
    assert!(error.contains(missing.to_str().unwrap()), "{error}");
}

#[test]
fn a_directory_without_permission_is_permission_denied() {
    let output = Command::new("id").arg("-u").output().unwrap();
    if String::from_utf8_lossy(&output.stdout).trim() == "0" {
        println!("skipped: running as root, permissions do not apply");
        return;
    }
    let directory = fresh_directory("list-permission");
    let locked = directory.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let (kind, error) = failure_of(&Operation::List {
        directory: absolute(&locked),
    });
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(kind, FailureKind::PermissionDenied);
    assert!(error.starts_with("cannot open "), "{error}");
}

#[test]
fn twenty_thousand_entries_are_listed() {
    let directory = fresh_directory("list-many");
    for number in 0..20_000 {
        fs::write(directory.join(format!("file-{number:05}")), b"").unwrap();
    }
    let started = Instant::now();
    let entries = entries_of(&directory);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(entries.len(), 20_000);
}

#[test]
fn file_is_read_in_parts() {
    let directory = fresh_directory("read-parts");
    let bytes: Vec<u8> = (0..300_000u32).map(|index| (index % 251) as u8).collect();
    let file = directory.join("big.bin");
    fs::write(&file, &bytes).unwrap();
    let part_at = |offset: u64| {
        let lines = run_worker(&Operation::ReadPart {
            file: absolute(&file),
            offset,
        });
        assert_eq!(lines.len(), 1);
        match lines.into_iter().next().unwrap() {
            Line::FilePart {
                size,
                offset,
                length,
                data,
                ..
            } => (size, offset, length, decode(data.as_str())),
            other => panic!("expected a file part, got {other:?}"),
        }
    };
    let (size, _, length, data) = part_at(0);
    assert_eq!((size, length), (300_000, 262_144));
    assert_eq!(data, bytes[..262_144]);
    let (size, offset, length, data) = part_at(262_144);
    assert_eq!((size, offset, length), (300_000, 262_144, 37_856));
    assert_eq!(data, bytes[262_144..]);
    let (_, _, length, data) = part_at(300_000);
    assert_eq!(length, 0);
    assert!(data.is_empty());
}

/// The checksum a program of the system gives for `file`: the first word it writes.
fn checksum_by(program: &str, arguments: &[&str], file: &Path) -> Option<String> {
    let output = Command::new(program)
        .args(arguments)
        .arg(file)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.split_whitespace().next().map(str::to_string)
}

#[test]
fn a_file_is_read_through_for_its_insight() {
    let directory = fresh_directory("insight");
    // Larger than the worker reads at a time, so it comes in pieces, with a text line cut
    // by the end of a piece.
    let line = "søde ord, and plain ones\r\n";
    let text = line.repeat(60_000);
    let file = directory.join("words.txt");
    fs::write(&file, &text).unwrap();
    let lines = run_worker(&Operation::Insight {
        file: absolute(&file),
    });
    // Nothing but lines that say how far the reading is comes before the answer.
    let (answer, before) = lines.split_last().unwrap();
    for line in before {
        match line {
            Line::Progress { items: 0, bytes } => assert!(*bytes <= text.len() as u64),
            other => panic!("not a progress line: {other:?}"),
        }
    }
    let Line::Insight { size, insight, .. } = answer else {
        panic!("not an insight: {answer:?}");
    };
    assert_eq!(*size, text.len() as u64);
    assert_eq!(insight.kind, None);
    assert_eq!(insight.strings, None);
    let facts = insight.text.as_ref().expect("it is text");
    assert_eq!(facts.lines, 60_000);
    assert_eq!(facts.words, 5 * 60_000);
    assert_eq!(facts.characters, line.chars().count() as u64 * 60_000);
    assert_eq!(facts.beyond_ascii, 60_000);
    assert_eq!(facts.longest_line, 24);
    assert_eq!(
        (facts.line_endings.lf, facts.line_endings.crlf),
        (0, 60_000)
    );
    assert!(facts.ends_with_line_break);
    assert_eq!(insight.bytes.zeros, 0);
    assert_eq!(
        insight.bytes.histogram.iter().sum::<u64>(),
        text.len() as u64
    );
    // The checksums are those the system's own programs give, where it has them.
    let by_the_system = [
        ("shasum", vec!["-a", "1"], &insight.checksums.sha1),
        ("shasum", vec!["-a", "256"], &insight.checksums.sha256),
        ("shasum", vec!["-a", "512"], &insight.checksums.sha512),
        ("md5sum", vec![], &insight.checksums.md5),
    ];
    for (program, arguments, ours) in by_the_system {
        if let Some(theirs) = checksum_by(program, &arguments, &file) {
            assert_eq!(&theirs, ours, "{program} {arguments:?}");
        }
    }
}

#[test]
fn only_a_regular_file_is_read_through() {
    let directory = fresh_directory("insight-irregular");
    let pipe = directory.join("pipe");
    let status = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(status.success());
    for target in [directory.to_path_buf(), pipe] {
        let started = Instant::now();
        let (kind, _) = failure_of(&Operation::Insight {
            file: absolute(&target),
        });
        assert_eq!(kind, FailureKind::NotARegularFile);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
    // An empty file has checksums, and nothing else to say.
    let empty = directory.join("empty");
    fs::write(&empty, "").unwrap();
    let lines = run_worker(&Operation::Insight {
        file: absolute(&empty),
    });
    match lines.last() {
        Some(Line::Insight { size, insight, .. }) => {
            assert_eq!(*size, 0);
            assert_eq!(insight.checksums.md5, "d41d8cd98f00b204e9800998ecf8427e");
            assert_eq!(insight.checksums.crc32, "00000000");
        }
        other => panic!("not an insight: {other:?}"),
    }
}

#[test]
fn only_regular_files_are_read() {
    let directory = fresh_directory("read-irregular");
    let pipe = directory.join("pipe");
    let status = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(status.success());
    for target in [directory.to_path_buf(), pipe] {
        let started = Instant::now();
        let (kind, _) = failure_of(&Operation::ReadPart {
            file: absolute(&target),
            offset: 0,
        });
        assert_eq!(kind, FailureKind::NotARegularFile);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
    let missing = directory.join("missing");
    let (kind, error) = failure_of(&Operation::ReadPart {
        file: absolute(&missing),
        offset: 0,
    });
    assert_eq!(kind, FailureKind::NotFound);
    assert!(error.starts_with("cannot read "), "{error}");
}

#[test]
fn a_bad_operation_is_an_error_line() {
    let (lines, code) = run_worker_with_input(b"not json\n");
    assert_eq!(lines.len(), 1);
    assert!(matches!(
        &lines[0],
        Line::Error {
            kind: FailureKind::Other,
            ..
        }
    ));
    assert_eq!(code, Some(1));
}

/// The first line and the bytes of sending `file` with `range`.
fn sent(file: &Path, range: Option<RequestedRange>) -> (Line, Vec<u8>) {
    run_worker_for_bytes(&Operation::SendFile {
        file: absolute(file),
        range,
    })
}

/// The first line and the bytes of a running page asking `url_path` of `folder`.
fn sent_to_page(folder: &Path, url_path: &str) -> (Line, Vec<u8>) {
    run_worker_for_bytes(&Operation::SendRunFile {
        folder: absolute(folder),
        url_path: url_path.to_string(),
        range: None,
    })
}

/// A header line, to compare with.
fn header(size: u64, range: Option<(u64, u64)>, file_name: &str) -> Line {
    Line::FileHeader {
        size,
        range: range.map(|(first, last)| ByteRange { first, last }),
        file_name: file_name.to_string(),
    }
}

#[test]
fn a_file_is_sent_whole_or_in_a_range() {
    let directory = fresh_directory("send-ranges");
    let file = directory.join("digits.txt");
    fs::write(&file, b"0123456789").unwrap();
    assert_eq!(
        sent(&file, None),
        (header(10, None, "digits.txt"), b"0123456789".to_vec())
    );
    let part = Some(RequestedRange::FromTo { first: 4, last: 6 });
    assert_eq!(
        sent(&file, part),
        (header(10, Some((4, 6)), "digits.txt"), b"456".to_vec())
    );
    let (line, bytes) = sent(&file, Some(RequestedRange::From { first: 10 }));
    assert!(matches!(
        line,
        Line::Error {
            kind: FailureKind::RangeNotSatisfiable,
            ..
        }
    ));
    assert!(bytes.is_empty());
    let empty = directory.join("empty.txt");
    fs::write(&empty, b"").unwrap();
    assert_eq!(sent(&empty, None), (header(0, None, "empty.txt"), vec![]));
    let big: Vec<u8> = (0..200_000u32).map(|index| (index % 251) as u8).collect();
    let big_file = directory.join("big.bin");
    fs::write(&big_file, &big).unwrap();
    assert_eq!(sent(&big_file, None).1, big);
}

#[test]
fn only_a_regular_file_is_sent() {
    let directory = fresh_directory("send-regular");
    let (line, bytes) = sent(&directory, None);
    assert!(matches!(
        line,
        Line::Error {
            kind: FailureKind::NotARegularFile,
            ..
        }
    ));
    assert!(bytes.is_empty());
    let (line, _) = sent(&directory.join("missing"), None);
    assert!(matches!(
        line,
        Line::Error {
            kind: FailureKind::NotFound,
            ..
        }
    ));
}

/// The folder of a running page: a page, a script, an index in a subfolder, and things that
/// must stay out of reach. Gives the outer directory, which removes everything when it is
/// dropped, and the (real) folder.
fn running_site(test_name: &str) -> (TestDirectory, std::path::PathBuf) {
    let outer = fresh_directory(test_name).real();
    let folder = outer.join("site");
    fs::create_dir_all(folder.join("sub")).unwrap();
    fs::write(folder.join("my page.html"), "<script>1</script>").unwrap();
    fs::write(folder.join("app.mjs"), "export {}").unwrap();
    fs::write(folder.join("sub").join("index.html"), "sub").unwrap();
    fs::write(folder.join(".env"), "secret").unwrap();
    fs::create_dir(folder.join(".git")).unwrap();
    fs::write(folder.join(".git").join("config"), "secret").unwrap();
    fs::write(outer.join("outside.txt"), "secret").unwrap();
    symlink(outer.join("outside.txt"), folder.join("leak.txt")).unwrap();
    symlink(&outer, folder.join("leakdir")).unwrap();
    (outer, folder)
}

#[test]
fn a_running_page_gets_the_files_of_its_folder() {
    let (_site, folder) = running_site("run-files");
    assert_eq!(
        sent_to_page(&folder, "my page.html"),
        (
            header(18, None, "my page.html"),
            b"<script>1</script>".to_vec()
        )
    );
    assert_eq!(
        sent_to_page(&folder, "/app.mjs"),
        (header(9, None, "app.mjs"), b"export {}".to_vec())
    );
    assert_eq!(
        sent_to_page(&folder, "sub/"),
        (header(3, None, "index.html"), b"sub".to_vec())
    );
}

#[test]
fn a_running_page_gets_nothing_else() {
    let (_site, folder) = running_site("run-nothing-else");
    for url_path in [
        ".env",
        ".git/config",
        "leak.txt",
        "leakdir/outside.txt",
        "../outside.txt",
        "missing",
        "",
        "a\0b",
    ] {
        let (line, bytes) = sent_to_page(&folder, url_path);
        assert!(
            matches!(
                line,
                Line::Error {
                    kind: FailureKind::NotFound,
                    ..
                }
            ),
            "{url_path:?}: {line:?}"
        );
        assert!(bytes.is_empty());
    }
}

/// What `ResolvePage` answers for `file` with `home` as the home directory.
fn resolved(file: &Path, home: &Path) -> Line {
    let lines = run_worker(&Operation::ResolvePage {
        file: absolute(file),
        home: absolute(home),
    });
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

/// Whether `line` is an error of kind `NotRunnable`.
fn is_not_runnable(line: &Line) -> bool {
    matches!(
        line,
        Line::Error {
            kind: FailureKind::NotRunnable,
            ..
        }
    )
}

#[test]
fn a_page_may_run_from_a_folder_of_its_own() {
    let (_site, folder) = running_site("page-runs");
    let home = folder.parent().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    assert_eq!(
        resolved(&folder.join("my page.html"), &home),
        Line::Page {
            folder: absolute(&folder),
            name: "my page.html".to_string()
        }
    );
}

#[test]
fn a_page_in_the_home_directory_does_not_run() {
    let outer = fresh_directory("page-home").real();
    let home = outer.join("home");
    fs::create_dir(&home).unwrap();
    for folder in [outer.to_path_buf(), home.clone()] {
        fs::write(folder.join("p.html"), "x").unwrap();
        match resolved(&folder.join("p.html"), &home) {
            Line::Error { kind, error } => {
                assert_eq!(kind, FailureKind::NotRunnable);
                assert!(error.contains("every file under it"), "{error}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
}

#[test]
fn only_an_html_page_runs() {
    let outer = fresh_directory("page-html").real();
    let home = outer.join("home");
    let folder = outer.join("site");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(folder.join("dir.html")).unwrap();
    fs::write(folder.join("a.txt"), "x").unwrap();
    fs::write(folder.join("P.HTM"), "x").unwrap();
    for name in ["a.txt", "missing.html", "dir.html"] {
        assert!(
            is_not_runnable(&resolved(&folder.join(name), &home)),
            "{name}"
        );
    }
    assert!(matches!(
        resolved(&folder.join("P.HTM"), &home),
        Line::Page { .. }
    ));
}

#[test]
fn a_link_inside_the_folder_to_a_hidden_file_is_not_served() {
    let (_site, folder) = running_site("run-hidden-link");
    symlink(folder.join(".env"), folder.join("visible.txt")).unwrap();
    symlink(folder.join(".git"), folder.join("gitdir")).unwrap();
    for url_path in ["visible.txt", "gitdir/config"] {
        let (line, bytes) = sent_to_page(&folder, url_path);
        assert!(
            matches!(
                line,
                Line::Error {
                    kind: FailureKind::NotFound,
                    ..
                }
            ),
            "{url_path:?}: {line:?}"
        );
        assert!(bytes.is_empty());
    }
}

#[test]
fn a_page_in_a_folder_below_home_runs() {
    let outer = fresh_directory("page-below-home").real();
    let home = outer.join("home");
    let folder = home.join("site");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("p.html"), "x").unwrap();
    assert_eq!(
        resolved(&folder.join("p.html"), &home),
        Line::Page {
            folder: absolute(&folder),
            name: "p.html".to_string()
        }
    );
}

#[test]
fn a_home_that_cannot_be_resolved_runs_no_page() {
    let (_site, folder) = running_site("page-home-missing");
    let home = folder.parent().unwrap().join("no such home");
    assert!(is_not_runnable(&resolved(
        &folder.join("my page.html"),
        &home
    )));
}

/// Measures `directory` and gives the `Tree` line; fails the test on anything else.
fn tree_of(directory: &Path) -> Line {
    let lines = run_worker(&Operation::Measure {
        directory: absolute(directory),
        zone: Vec::new(),
    });
    let (last, before) = lines.split_last().expect("at least one line");
    assert!(
        before
            .iter()
            .all(|line| matches!(line, Line::Progress { .. })),
        "{before:?}"
    );
    assert!(matches!(last, Line::Tree { .. }), "{last:?}");
    last.clone()
}

/// The size in bytes of a node of the tree.
fn bytes_of(node: &TreeNode) -> u64 {
    match node {
        TreeNode::Directory { bytes, .. }
        | TreeNode::File { bytes, .. }
        | TreeNode::Rest { bytes, .. } => *bytes,
    }
}

/// Adds the names of `node` and of everything below it to `names`, checking on the way that
/// each directory's children add up to the directory.
fn walk(node: &TreeNode, names: &mut Vec<String>) {
    match node {
        TreeNode::Directory {
            name,
            bytes,
            children,
            ..
        } => {
            names.push(name.clone());
            for child in children {
                walk(child, names);
            }
            assert_eq!(children.iter().map(bytes_of).sum::<u64>(), *bytes, "{name}");
        }
        TreeNode::File { name, .. } => names.push(name.clone()),
        TreeNode::Rest { .. } => {}
    }
}

#[test]
fn measure_counts_like_du() {
    let directory = fresh_directory("measure-du");
    fs::create_dir_all(directory.join("a").join("b")).unwrap();
    let odd = "odd \"name\"\n\\.bin";
    fs::write(directory.join("a").join("b").join(odd), vec![b'x'; 300_000]).unwrap();
    fs::write(directory.join("top.txt"), vec![b'x'; 100_000]).unwrap();
    fs::hard_link(
        directory.join("top.txt"),
        directory.join("a").join("same file.txt"),
    )
    .unwrap();
    symlink(&directory, directory.join("loop")).unwrap();
    let Line::Tree {
        items,
        bytes,
        cloud_bytes,
        cloud_files,
        cloud_directories,
        unreadable,
        root,
        ..
    } = tree_of(&directory)
    else {
        unreachable!()
    };
    let output = Command::new("du")
        .arg("-sk")
        .arg(directory.as_os_str())
        .output()
        .unwrap();
    let du: u64 = String::from_utf8(output.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(bytes, du * 1024);
    assert_eq!(bytes_of(&root), du * 1024);
    assert_eq!((items, unreadable), (6, 0));
    // Nothing here is in the cloud.
    assert_eq!((cloud_bytes, cloud_files, cloud_directories), (0, 0, 0));
    let mut names = Vec::new();
    walk(&root, &mut names);
    assert!(names.iter().any(|name| name == odd), "{names:?}");
}

#[test]
fn measure_gathers_small_items() {
    let directory = fresh_directory("measure-small");
    fs::write(directory.join("big"), vec![b'x'; 40_000_000]).unwrap();
    for index in 0..300 {
        fs::write(directory.join(format!("s{index}")), b"x").unwrap();
    }
    let Line::Tree { root, .. } = tree_of(&directory) else {
        unreachable!()
    };
    let TreeNode::Directory { children, .. } = *root else {
        panic!("the root is not a directory: {root:?}")
    };
    assert_eq!(children.len(), 2, "{children:?}");
    assert!(
        matches!(&children[0], TreeNode::File { name, .. } if name == "big"),
        "{children:?}"
    );
    assert!(
        matches!(&children[1], TreeNode::Rest { count: 300, .. }),
        "{children:?}"
    );
}

/// Gives `file` the time `seconds` after 1970 as the one it was last modified at.
fn set_modified(file: &Path, seconds: u64) {
    fs::File::options()
        .write(true)
        .open(file)
        .and_then(|file| file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(seconds)))
        .expect("set the time");
}

#[test]
fn measure_tells_the_largest_files_and_the_days_they_were_modified_on() {
    let directory = fresh_directory("measure-ages");
    fs::create_dir(directory.join("below")).unwrap();
    // The last second of 1998 in UTC, and noon of the day after.
    for (name, bytes, seconds) in [
        ("old.bin", 100_000, 915_148_799),
        ("below/new.bin", 50_000, 915_192_000),
    ] {
        fs::write(directory.join(name), vec![b'x'; bytes]).unwrap();
        set_modified(&directory.join(name), seconds);
    }
    symlink("old.bin", directory.join("link")).unwrap();
    let Line::Tree { largest, days, .. } = tree_of(&directory) else {
        unreachable!()
    };
    let files: Vec<(&str, i64)> = largest
        .iter()
        .map(|file| (file.path.as_str(), file.mtime))
        .collect();
    assert_eq!(
        files,
        [("old.bin", 915_148_799), ("below/new.bin", 915_192_000)]
    );
    let by_day =
        |days: &[Day]| -> Vec<(i64, u64)> { days.iter().map(|day| (day.day, day.files)).collect() };
    assert_eq!(by_day(&days), [(10_591, 1), (10_592, 1)]);
    // Where the clock is an hour ahead, both are of the same day.
    let lines = run_worker(&Operation::Measure {
        directory: absolute(&directory),
        zone: vec![ZoneChange {
            from: 0,
            minutes_ahead: 60,
        }],
    });
    match lines.last() {
        Some(Line::Tree { days, .. }) => assert_eq!(by_day(days), [(10_592, 2)]),
        other => panic!("not a tree: {other:?}"),
    }
}

#[test]
fn sizes_tell_what_each_item_takes_with_everything_below_it() {
    let directory = fresh_directory("sizes");
    fs::create_dir_all(directory.join("a").join("b")).unwrap();
    fs::create_dir(directory.join("empty")).unwrap();
    fs::write(
        directory.join("a").join("b").join("deep"),
        vec![b'x'; 300_000],
    )
    .unwrap();
    fs::write(directory.join("top.txt"), vec![b'x'; 100_000]).unwrap();
    let lines = run_worker(&Operation::Sizes {
        directory: absolute(&directory),
    });
    let Some(Line::Sizes { bytes, items, .. }) = lines.last() else {
        panic!("no sizes: {lines:?}");
    };
    let of = |name: &str| items.iter().find(|item| item.name == name).unwrap().bytes;
    assert!(of("a") >= 300_000);
    assert!((100_000..300_000).contains(&of("top.txt")));
    assert_eq!(of("empty"), 0);
    assert_eq!(items.len(), 3);
    assert_eq!(items.iter().map(|item| item.bytes).sum::<u64>(), *bytes);
}

/// What `Compare` finds between two directories.
fn comparison_of(left: &Path, right: &Path, by: ComparedBy) -> Comparison {
    let mut lines = run_worker(&Operation::Compare {
        left: absolute(left),
        right: absolute(right),
        by,
    });
    match lines.pop() {
        Some(Line::Compared { comparison, .. }) => *comparison,
        other => panic!("not a comparison: {other:?}"),
    }
}

#[test]
fn compare_tells_how_two_directories_differ() {
    let directory = fresh_directory("compare");
    let (left, right) = (directory.join("left"), directory.join("right"));
    for side in [&left, &right] {
        fs::create_dir_all(side.join("both")).unwrap();
    }
    fs::create_dir_all(left.join("mine").join("deep")).unwrap();
    fs::create_dir(right.join("empty")).unwrap();
    let write = |file: &Path, content: &str, seconds: u64| {
        fs::write(file, content).unwrap();
        set_modified(file, seconds);
    };
    write(&left.join("mine/deep/one.txt"), "12345", 1000);
    write(&left.join("mine/two.txt"), "123", 1000);
    // Two seconds apart is the same time; the size settles the rest.
    write(&left.join("both/same.txt"), "same", 1000);
    write(&right.join("both/same.txt"), "same", 1002);
    write(&left.join("both/later.txt"), "longer now", 5000);
    write(&right.join("both/later.txt"), "short", 1000);
    write(&left.join("both/earlier.txt"), "short", 1000);
    write(&right.join("both/earlier.txt"), "longer now", 5000);
    // The same text with another date, and another text of the same length and date.
    write(&left.join("copied.txt"), "text", 1000);
    write(&right.join("copied.txt"), "text", 9000);
    write(&left.join("sneaky.txt"), "aaaa", 1000);
    write(&right.join("sneaky.txt"), "bbbb", 1000);
    // A file on one side and a directory on the other.
    write(&left.join("kind"), "", 1000);
    fs::create_dir(right.join("kind")).unwrap();
    for side in [&left, &right] {
        symlink("both", side.join("same-link")).unwrap();
    }
    symlink("both", left.join("other-link")).unwrap();
    symlink("empty", right.join("other-link")).unwrap();

    let hows = |found: &Comparison| -> Vec<(String, HowDifferent)> {
        found
            .differences
            .iter()
            .map(|difference| (difference.path.clone(), difference.how))
            .collect()
    };
    let expected = |pairs: &[(&str, HowDifferent)]| -> Vec<(String, HowDifferent)> {
        pairs
            .iter()
            .map(|(path, how)| (path.to_string(), *how))
            .collect()
    };
    use HowDifferent::*;
    let by_date = comparison_of(&left, &right, ComparedBy::Date);
    assert_eq!(
        hows(&by_date),
        expected(&[
            ("both/earlier.txt", NewerRight),
            ("both/later.txt", NewerLeft),
            ("copied.txt", NewerRight),
            ("kind", Different),
            ("mine", OnlyLeft),
            ("other-link", Different),
            ("empty", OnlyRight),
        ])
    );
    // A directory on one side stands for the files in it, and an empty one for itself.
    let groups = &by_date.groups;
    assert_eq!((groups.only_left.items, groups.only_left.bytes), (2, 8));
    assert_eq!((groups.only_right.items, groups.only_right.bytes), (1, 0));
    assert_eq!(groups.same.items, 3);
    assert_eq!((by_date.unread, by_date.not_listed), (0, 0));

    let by_contents = comparison_of(&left, &right, ComparedBy::Contents);
    assert_eq!(
        hows(&by_contents),
        expected(&[
            ("both/earlier.txt", NewerRight),
            ("both/later.txt", NewerLeft),
            ("kind", Different),
            ("mine", OnlyLeft),
            ("other-link", Different),
            ("sneaky.txt", Different),
            ("empty", OnlyRight),
        ])
    );
}

#[test]
fn a_directory_that_cannot_be_compared_is_an_error() {
    let directory = fresh_directory("compare-nowhere");
    let (_, error) = failure_of(&Operation::Compare {
        left: absolute(&directory),
        right: AbsolutePath::try_from("/nowhere".to_string()).unwrap(),
        by: ComparedBy::Date,
    });
    assert!(error.contains("/nowhere"), "{error}");
}

#[test]
fn a_log_has_a_timeline_and_the_parts_of_a_file_are_told() {
    let directory = fresh_directory("insight-log");
    let file = directory.join("app.log");
    let mut text = String::new();
    for minute in 0..50 {
        let level = if minute == 30 { "ERROR" } else { "INFO" };
        text.push_str(&format!("1999-05-06 07:{minute:02}:00 {level} a line\n"));
    }
    fs::write(&file, &text).unwrap();
    let lines = run_worker(&Operation::Insight {
        file: absolute(&file),
    });
    let Some(Line::Insight { insight, .. }) = lines.last() else {
        panic!("not an insight: {lines:?}");
    };
    let timeline = insight.timeline.as_ref().expect("a timeline");
    assert_eq!((timeline.step, timeline.dated), (60, 50));
    assert_eq!(timeline.errors.iter().sum::<u64>(), 1);
    assert_eq!(timeline.errors[30], 1);
    assert!(insight
        .strip
        .parts
        .iter()
        .all(|part| *part == PartKind::Text));
}

#[test]
fn measure_ends_when_nobody_reads() {
    use std::io::{BufRead, BufReader, Write};
    let mut child = Command::new(env!("CARGO_BIN_EXE_commander"))
        .arg("worker")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = serde_json::to_vec(&Operation::Measure {
        directory: AbsolutePath::try_from("/".to_string()).unwrap(),
        zone: Vec::new(),
    })
    .unwrap();
    input.push(b'\n');
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(
        matches!(serde_json::from_str(&line), Ok(Line::Progress { .. })),
        "{line}"
    );
    drop(reader);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(5) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("the worker went on measuring with nobody reading");
    };
    assert!(!status.success());
}

#[test]
fn a_directory_that_cannot_be_measured_is_an_error() {
    let lines = run_worker(&Operation::Measure {
        directory: AbsolutePath::try_from("/nowhere".to_string()).unwrap(),
        zone: Vec::new(),
    });
    match lines.last() {
        Some(Line::Error { error, .. }) => assert!(error.contains("/nowhere"), "{error}"),
        other => panic!("expected an error, got {other:?}"),
    }
}

/// A program for the worker to reveal with, in place of the desktop's file manager: a shell
/// script with `body`, made in `directory`.
fn reveal_program(directory: &Path, body: &str) -> std::path::PathBuf {
    let program = directory.join("reveal-program.sh");
    fs::write(&program, format!("#!/bin/sh\n{body}\n")).expect("write the program");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("make it runnable");
    program
}

/// What `Reveal` answers for `item` when `program` stands in for the file manager.
fn revealed_with(program: &Path, item: &Path) -> Line {
    let operation = Operation::Reveal {
        path: absolute(item),
    };
    let environment = [("COMMANDER_REVEAL_PROGRAM", program.to_str().unwrap())];
    let lines = run_worker_with_environment(&operation, &environment);
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

/// A shell script with `body`, made runnable as `name` in `directory`.
fn script(directory: &Path, name: &str, body: &str) -> std::path::PathBuf {
    let program = directory.join(name);
    fs::write(&program, format!("#!/bin/sh\n{body}\n")).expect("write the program");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("make it runnable");
    program
}

/// A program for the worker to ask in place of the desktop which applications open an item.
/// It names the Editor as the usual one, and the Viewer beside it.
fn openers_program(directory: &Path) -> std::path::PathBuf {
    script(
        directory,
        "openers-program.sh",
        r#"echo '{"default":{"id":"/Applications/Editor.app","name":"Editor.app"},"others":[{"id":"/Applications/Editor.app","name":"Editor.app"},{"id":"/Applications/Viewer.app","name":"Viewer.app"}]}'"#,
    )
}

/// A program for the worker to open with, in place of the desktop's: it writes everything it
/// was given, one argument to a line, to the file that is returned with it.
fn open_program(directory: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let asked_for = directory.join("asked-for.txt");
    let body = format!("printf '%s\\n' \"$@\" > '{}'", asked_for.display());
    (script(directory, "open-program.sh", &body), asked_for)
}

/// What the worker answers to `operation` with `openers` asked for the applications and
/// `opener` run to open.
fn answer_with_stand_ins(operation: &Operation, openers: &Path, opener: &Path) -> Line {
    let environment = [
        ("COMMANDER_OPENERS_PROGRAM", openers.to_str().unwrap()),
        ("COMMANDER_OPEN_PROGRAM", opener.to_str().unwrap()),
    ];
    let lines = run_worker_with_environment(operation, &environment);
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

#[test]
fn the_applications_that_open_an_item_are_those_the_desktop_names() {
    let directory = fresh_directory("openers").real();
    let (opener, asked_for) = open_program(&directory);
    let item = directory.join("my notes.txt");
    fs::write(&item, "x").expect("write the item");
    let editor = commander::protocol::Opener {
        id: "/Applications/Editor.app".into(),
        name: "Editor".into(),
    };
    let viewer = commander::protocol::Opener {
        id: "/Applications/Viewer.app".into(),
        name: "Viewer".into(),
    };
    let operation = Operation::Openers {
        path: absolute(&item),
    };
    assert_eq!(
        answer_with_stand_ins(&operation, &openers_program(&directory), &opener),
        Line::Openers {
            default_app: Some(editor.clone()),
            apps: vec![editor, viewer],
            system_chooser: false,
        }
    );
    assert!(!asked_for.exists(), "asking which applications opened one");

    // An item that is not there has no applications.
    let missing = Operation::Openers {
        path: absolute(&directory.join("missing.txt")),
    };
    match answer_with_stand_ins(&missing, &openers_program(&directory), &opener) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::NotFound);
            assert!(error.starts_with("cannot open "), "{error}");
        }
        other => panic!("expected an error, got {other:?}"),
    }

    // A desktop that cannot be asked says so in its own words.
    let fails = script(
        &directory,
        "fails.sh",
        "echo 'there is no desktop' >&2\nexit 3",
    );
    match answer_with_stand_ins(&operation, &fails, &opener) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::Other);
            assert_eq!(
                error,
                format!(
                    "cannot ask which applications open {}: there is no desktop",
                    item.display()
                )
            );
        }
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn an_item_is_opened_with_the_usual_application_or_with_one_the_desktop_names() {
    use commander::protocol::OpenWith;
    let directory = fresh_directory("open").real();
    let openers = openers_program(&directory);
    let (opener, asked_for) = open_program(&directory);
    let item = directory.join("my notes.txt");
    fs::write(&item, "x").expect("write the item");
    let opened = Line::Opened {
        path: absolute(&item),
    };
    let open_with = |with: OpenWith| Operation::Open {
        path: absolute(&item),
        with,
    };

    // With the usual application: the program gets the item alone.
    assert_eq!(
        answer_with_stand_ins(&open_with(OpenWith::Default), &openers, &opener),
        opened
    );
    assert_eq!(
        fs::read_to_string(&asked_for).expect("the program ran"),
        format!("{}\n", item.display())
    );

    // With a chosen application: the program gets the item and the application's id.
    let viewer = OpenWith::Application {
        id: "/Applications/Viewer.app".into(),
    };
    assert_eq!(
        answer_with_stand_ins(&open_with(viewer), &openers, &opener),
        opened
    );
    assert_eq!(
        fs::read_to_string(&asked_for).expect("the program ran"),
        format!("{}\n/Applications/Viewer.app\n", item.display())
    );

    // With the desktop's own window to choose in: the program is told so.
    assert_eq!(
        answer_with_stand_ins(&open_with(OpenWith::Chooser), &openers, &opener),
        opened
    );
    assert_eq!(
        fs::read_to_string(&asked_for).expect("the program ran"),
        format!("{}\nchooser\n", item.display())
    );
}

#[test]
fn an_item_is_not_opened_with_a_program_the_desktop_does_not_name_for_it() {
    use commander::protocol::OpenWith;
    let directory = fresh_directory("open-refused").real();
    let openers = openers_program(&directory);
    let (opener, asked_for) = open_program(&directory);
    let item = directory.join("notes.txt");
    fs::write(&item, "x").expect("write the item");
    let operation = Operation::Open {
        path: absolute(&item),
        with: OpenWith::Application {
            id: "/bin/sh".into(),
        },
    };
    match answer_with_stand_ins(&operation, &openers, &opener) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::Other);
            assert_eq!(
                error,
                format!(
                    "/bin/sh is not an application the desktop offers for {}",
                    item.display()
                )
            );
        }
        other => panic!("expected an error, got {other:?}"),
    }
    assert!(!asked_for.exists(), "a program that was not offered ran");

    // An item that is not there is not opened either.
    let missing = Operation::Open {
        path: absolute(&directory.join("missing.txt")),
        with: OpenWith::Default,
    };
    match answer_with_stand_ins(&missing, &openers, &opener) {
        Line::Error { kind, .. } => assert_eq!(kind, FailureKind::NotFound),
        other => panic!("expected an error, got {other:?}"),
    }
    assert!(!asked_for.exists(), "the program ran for a missing item");
}

#[test]
fn a_program_that_fails_to_open_says_why() {
    use commander::protocol::OpenWith;
    let directory = fresh_directory("open-fails").real();
    let openers = openers_program(&directory);
    let item = directory.join("notes.txt");
    fs::write(&item, "x").expect("write the item");
    let operation = Operation::Open {
        path: absolute(&item),
        with: OpenWith::Default,
    };
    let fails = script(
        &directory,
        "fails.sh",
        "echo 'no application knows it' >&2\nexit 1",
    );
    assert_eq!(
        answer_with_stand_ins(&operation, &openers, &fails),
        Line::error(
            FailureKind::Other,
            format!("cannot open {}: no application knows it", item.display())
        )
    );
    match answer_with_stand_ins(&operation, &openers, &directory.join("no-such-program")) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::Other);
            assert!(error.contains("no-such-program"), "{error}");
        }
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn an_item_is_revealed_by_the_program_that_shows_it() {
    let directory = fresh_directory("reveal").real();
    let asked_for = directory.join("asked-for.txt");
    let program = reveal_program(
        &directory,
        &format!("printf '%s' \"$1\" > '{}'", asked_for.display()),
    );
    let item = directory.join("my notes.txt");
    fs::write(&item, "x").expect("write the item");
    assert_eq!(
        revealed_with(&program, &item),
        Line::Revealed {
            path: absolute(&item)
        }
    );
    assert_eq!(
        fs::read_to_string(&asked_for).expect("the program ran"),
        item.to_str().unwrap()
    );
    // A directory is revealed like a file.
    let folder = directory.join("folder");
    fs::create_dir(&folder).expect("make a directory");
    assert_eq!(
        revealed_with(&program, &folder),
        Line::Revealed {
            path: absolute(&folder)
        }
    );
}

#[test]
fn a_link_is_revealed_itself_also_when_it_leads_nowhere() {
    let directory = fresh_directory("reveal-link").real();
    let program = reveal_program(&directory, "exit 0");
    let link = directory.join("link");
    symlink(directory.join("gone"), &link).expect("make a link");
    assert_eq!(
        revealed_with(&program, &link),
        Line::Revealed {
            path: absolute(&link)
        }
    );
}

#[test]
fn an_item_that_is_not_there_is_not_revealed() {
    let directory = fresh_directory("reveal-missing").real();
    let ran = directory.join("ran.txt");
    let program = reveal_program(&directory, &format!("touch '{}'", ran.display()));
    let missing = directory.join("missing.txt");
    match revealed_with(&program, &missing) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::NotFound);
            assert!(error.starts_with("cannot reveal "), "{error}");
        }
        other => panic!("not an error: {other:?}"),
    }
    assert!(
        !ran.exists(),
        "the program ran for an item that is not there"
    );
}

#[test]
fn a_program_that_fails_is_an_error_with_what_it_said() {
    let directory = fresh_directory("reveal-fails").real();
    let item = directory.join("notes.txt");
    fs::write(&item, "x").expect("write the item");
    let says_why = reveal_program(&directory, "echo 'there is no desktop' >&2\nexit 3");
    assert_eq!(
        revealed_with(&says_why, &item),
        Line::error(
            FailureKind::Other,
            format!("cannot reveal {}: there is no desktop", item.display())
        )
    );
    // What the program writes to its output never reaches the worker's lines.
    let says_nothing = reveal_program(&directory, "echo '{\"type\":\"revealed\"}'\nexit 3");
    match revealed_with(&says_nothing, &item) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::Other);
            assert!(error.contains("ended with"), "{error}");
        }
        other => panic!("not an error: {other:?}"),
    }
}

#[test]
fn a_program_that_cannot_be_started_is_an_error() {
    let directory = fresh_directory("reveal-no-program").real();
    let item = directory.join("notes.txt");
    fs::write(&item, "x").expect("write the item");
    match revealed_with(&directory.join("no-such-program"), &item) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::Other);
            assert!(error.starts_with("cannot start "), "{error}");
        }
        other => panic!("not an error: {other:?}"),
    }
}

/// Whether the tests run as root, for whom permissions do not apply.
fn runs_as_root() -> bool {
    let output = Command::new("id").arg("-u").output().unwrap();
    String::from_utf8_lossy(&output.stdout).trim() == "0"
}

/// The names as the operations carry them.
fn names_of(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// What `Assess` answers last for the items called `names` in `directory`, for a user whose
/// home directory is `home`.
fn assessed_with_home(directory: &Path, names: &[&str], home: &Path) -> Line {
    let lines = run_worker(&Operation::Assess {
        directory: absolute(directory),
        names: names_of(names),
        home: absolute(home),
    });
    lines.into_iter().last().expect("a last line")
}

/// The same, for a user whose home directory is elsewhere.
fn assessed(directory: &Path, names: &[&str]) -> Line {
    assessed_with_home(directory, names, &directory.join("no-home"))
}

/// The counts of an `Assessment`: directories, files, others, unread.
fn counts_of(line: &Line) -> (u64, u64, u64, u64) {
    match line {
        Line::Assessment {
            directories,
            files,
            others,
            unread,
            ..
        } => (*directories, *files, *others, *unread),
        other => panic!("not an assessment: {other:?}"),
    }
}

/// What an `Assessment` says would stay, as `(name, reason)` pairs, and why the directory is
/// closed.
fn in_the_way_of(line: &Line) -> (Vec<(String, String)>, Option<String>) {
    match line {
        Line::Assessment { kept, closed, .. } => (
            kept.iter()
                .map(|kept| (kept.name.clone(), kept.reason.clone()))
                .collect(),
            closed.clone(),
        ),
        other => panic!("not an assessment: {other:?}"),
    }
}

#[test]
fn an_assessment_counts_the_items_and_everything_under_them() {
    let directory = fresh_directory("assess-counts").real();
    fs::create_dir_all(directory.join("tree/deeper")).unwrap();
    fs::write(directory.join("tree/a.txt"), vec![b'x'; 5000]).unwrap();
    fs::write(directory.join("tree/deeper/b.txt"), "x").unwrap();
    symlink("a.txt", directory.join("tree/link")).unwrap();
    fs::write(directory.join("alone.txt"), "x").unwrap();
    fs::write(directory.join("not-asked-about.txt"), "x").unwrap();
    let line = assessed(&directory, &["tree", "alone.txt"]);
    // tree and deeper; a.txt, b.txt and alone.txt; the link.
    assert_eq!(counts_of(&line), (2, 3, 1, 0));
    assert_eq!(in_the_way_of(&line), (Vec::new(), None));
    match line {
        Line::Assessment {
            bytes,
            on_disk,
            in_cloud,
            ..
        } => {
            // The bytes of the three files, as a listing shows them.
            assert_eq!(bytes, 5002);
            // On the disk they take whole blocks, and the directories take some too.
            assert!(on_disk >= 5000, "{on_disk}");
            assert_eq!(in_cloud, 0);
        }
        other => panic!("not an assessment: {other:?}"),
    }
}

#[test]
fn an_assessment_counts_a_file_with_two_names_once_and_follows_no_link() {
    let directory = fresh_directory("assess-links").real();
    let outside = directory.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("big.txt"), vec![b'x'; 100_000]).unwrap();
    let tree = directory.join("tree");
    fs::create_dir(&tree).unwrap();
    fs::write(tree.join("one.txt"), vec![b'x'; 50_000]).unwrap();
    fs::hard_link(tree.join("one.txt"), tree.join("two.txt")).unwrap();
    symlink(&outside, tree.join("link-to-outside")).unwrap();
    let line = assessed(&directory, &["tree"]);
    assert_eq!(counts_of(&line), (1, 2, 1, 0));
    match line {
        Line::Assessment { bytes, on_disk, .. } => {
            assert_eq!(bytes, 50_000, "the two names or the link were counted");
            assert!(on_disk >= 50_000, "{on_disk}");
            assert!(
                on_disk < 100_000,
                "the two names or the link were counted: {on_disk}"
            );
        }
        other => panic!("not an assessment: {other:?}"),
    }
    // A link that is asked about itself is one item, and what it leads to is not counted.
    let link_alone = assessed(&tree, &["link-to-outside"]);
    assert_eq!(counts_of(&link_alone), (0, 0, 1, 0));
}

#[test]
fn an_assessment_says_which_items_would_stay() {
    if runs_as_root() {
        println!("skipped: running as root, permissions do not apply");
        return;
    }
    let directory = fresh_directory("assess-kept").real();
    fs::write(directory.join("free.txt"), "x").unwrap();
    let read_only = directory.join("read-only");
    fs::create_dir(&read_only).unwrap();
    fs::write(read_only.join("inside.txt"), "x").unwrap();
    fs::set_permissions(&read_only, fs::Permissions::from_mode(0o555)).unwrap();
    let no_entry = directory.join("no-entry");
    fs::create_dir(&no_entry).unwrap();
    fs::write(no_entry.join("inside.txt"), "x").unwrap();
    fs::set_permissions(&no_entry, fs::Permissions::from_mode(0o000)).unwrap();
    let line = assessed(
        &directory,
        &["free.txt", "read-only", "no-entry", "gone.txt"],
    );
    for closed in [&read_only, &no_entry] {
        fs::set_permissions(closed, fs::Permissions::from_mode(0o755)).unwrap();
    }
    // The directory that lets nobody in is counted, and what is in it is not.
    assert_eq!(counts_of(&line), (2, 2, 0, 1));
    let (kept, closed) = in_the_way_of(&line);
    assert_eq!(closed, None);
    let no_permission = "you have no permission to change it".to_string();
    assert_eq!(
        kept,
        [
            ("read-only".to_string(), no_permission.clone()),
            ("no-entry".to_string(), no_permission),
            (
                "gone.txt".to_string(),
                "it is not there any more".to_string()
            ),
        ]
    );
}

#[test]
fn an_assessment_says_when_nothing_leaves_the_directory() {
    if runs_as_root() {
        println!("skipped: running as root, permissions do not apply");
        return;
    }
    let directory = fresh_directory("assess-closed").real();
    let closed_directory = directory.join("closed");
    fs::create_dir(&closed_directory).unwrap();
    fs::write(closed_directory.join("a.txt"), "x").unwrap();
    fs::write(closed_directory.join("b.txt"), "x").unwrap();
    fs::set_permissions(&closed_directory, fs::Permissions::from_mode(0o555)).unwrap();
    let line = assessed(&closed_directory, &["a.txt", "b.txt"]);
    fs::set_permissions(&closed_directory, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(counts_of(&line), (0, 2, 0, 0));
    let (kept, closed) = in_the_way_of(&line);
    assert!(kept.is_empty(), "{kept:?}");
    let closed = closed.expect("a reason");
    assert!(
        closed.starts_with("you have no permission to change it"),
        "{closed}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn an_assessment_says_that_a_locked_item_would_stay() {
    let directory = fresh_directory("assess-locked").real();
    let locked = directory.join("locked.txt");
    fs::write(&locked, "x").unwrap();
    let lock = |flag: &str| {
        let status = Command::new("chflags")
            .arg(flag)
            .arg(&locked)
            .status()
            .unwrap();
        assert!(status.success());
    };
    lock("uchg");
    let line = assessed(&directory, &["locked.txt"]);
    lock("nouchg");
    assert_eq!(
        in_the_way_of(&line).0,
        [("locked.txt".to_string(), "it is locked".to_string())]
    );
}

#[test]
fn what_holds_the_home_directory_is_never_moved_to_the_trash() {
    let directory = fresh_directory("never-trashed").real();
    let home = directory.join("people/you");
    fs::create_dir_all(home.join(".Trash/old")).unwrap();
    fs::create_dir_all(home.join("documents")).unwrap();
    let ran = directory.join("ran.txt");
    let program = reveal_program(&directory, &format!("echo \"$1\" >> '{}'", ran.display()));
    let environment = [("COMMANDER_TRASH_PROGRAM", program.to_str().unwrap())];
    let cases: [(&Path, &str, &str); 4] = [
        (&directory, "people", "it holds your home directory"),
        (
            &directory.join("people"),
            "you",
            "it holds your home directory",
        ),
        (&home, ".Trash", "it holds the Trash"),
        (&home.join(".Trash"), "old", "it is in the Trash already"),
    ];
    for (parent, name, reason) in cases {
        let (kept, closed) = in_the_way_of(&assessed_with_home(parent, &[name], &home));
        if reason == "it is in the Trash already" {
            assert_eq!(closed.as_deref(), Some(reason), "{name}");
        } else {
            assert_eq!(kept, [(name.to_string(), reason.to_string())], "{name}");
        }
        // And the move itself refuses, without starting the program that moves.
        let lines = run_worker_with_environment(
            &Operation::Trash {
                directory: absolute(parent),
                names: names_of(&[name]),
                home: absolute(&home),
            },
            &environment,
        );
        match lines.last().expect("a last line") {
            Line::Trashed { moved, kept } => {
                assert_eq!(*moved, 0, "{name}");
                assert_eq!(kept[0].reason, reason, "{name}");
            }
            Line::Error { error, .. } => assert!(error.ends_with(reason), "{error}"),
            other => panic!("neither kept nor refused: {other:?}"),
        }
        assert!(parent.join(name).exists(), "{name} was moved");
    }
    assert!(
        !ran.exists(),
        "the program ran for an item that is never moved"
    );
    // An item of the home directory that holds neither is moved like any other.
    let (kept, closed) = in_the_way_of(&assessed_with_home(&home, &["documents"], &home));
    assert_eq!((kept, closed), (Vec::new(), None));
}

/// A program for the worker to move items to the Trash with, in place of the desktop's: it
/// moves what it is given into `trash`, and fails for an item called `stays.txt`.
fn trash_program(directory: &Path, trash: &Path) -> std::path::PathBuf {
    fs::create_dir_all(trash).expect("make the stand-in Trash");
    let body = format!(
        "case \"$1\" in */stays.txt) echo 'the Trash does not take it' >&2; exit 1;; esac\n\
         mv \"$1\" '{}/'",
        trash.display()
    );
    reveal_program(directory, &body)
}

/// The lines `Trash` writes for the items called `names` in `directory`, with `program`
/// standing in for the desktop's Trash.
fn trashed_with(program: &Path, directory: &Path, names: &[&str]) -> Vec<Line> {
    let operation = Operation::Trash {
        directory: absolute(directory),
        names: names_of(names),
        home: absolute(&directory.join("no-home")),
    };
    let environment = [("COMMANDER_TRASH_PROGRAM", program.to_str().unwrap())];
    run_worker_with_environment(&operation, &environment)
}

#[test]
fn items_are_moved_to_the_trash_one_after_the_other() {
    let outer = fresh_directory("trash-moves").real();
    let trash = outer.join("stand-in-trash");
    let program = trash_program(&outer, &trash);
    let directory = outer.join("work");
    fs::create_dir_all(directory.join("folder/deeper")).unwrap();
    fs::write(directory.join("folder/deeper/a.txt"), "x").unwrap();
    fs::write(directory.join("my notes.txt"), "x").unwrap();
    fs::write(directory.join("untouched.txt"), "x").unwrap();
    fs::write(directory.join("target.txt"), "x").unwrap();
    symlink("target.txt", directory.join("link")).unwrap();
    let lines = trashed_with(&program, &directory, &["folder", "my notes.txt", "link"]);
    // One progress line after each item, then the answer.
    let progress: Vec<u64> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Progress { items, .. } => Some(*items),
            _ => None,
        })
        .collect();
    assert_eq!(progress, [1, 2, 3]);
    assert_eq!(
        lines.last(),
        Some(&Line::Trashed {
            moved: 3,
            kept: Vec::new()
        })
    );
    assert!(trash.join("folder/deeper/a.txt").exists());
    assert!(trash.join("my notes.txt").exists());
    // The link went, and what it leads to stayed.
    assert!(trash.join("link").is_symlink());
    assert!(directory.join("target.txt").exists());
    let left: Vec<String> = entries_of(&directory)
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(left, ["target.txt", "untouched.txt"]);
}

#[test]
fn an_item_that_cannot_be_moved_stays_and_the_others_still_go() {
    let outer = fresh_directory("trash-kept").real();
    let trash = outer.join("stand-in-trash");
    let program = trash_program(&outer, &trash);
    let directory = outer.join("work");
    fs::create_dir(&directory).unwrap();
    for name in ["first.txt", "stays.txt", "last.txt"] {
        fs::write(directory.join(name), "x").unwrap();
    }
    let lines = trashed_with(
        &program,
        &directory,
        &["first.txt", "stays.txt", "gone.txt", "last.txt"],
    );
    assert_eq!(
        lines.last(),
        Some(&Line::Trashed {
            moved: 2,
            kept: vec![
                Kept {
                    name: "stays.txt".into(),
                    reason: "the Trash does not take it".into()
                },
                Kept {
                    name: "gone.txt".into(),
                    reason: "it is not there any more".into()
                },
            ],
        })
    );
    assert!(directory.join("stays.txt").exists());
    assert!(trash.join("first.txt").exists() && trash.join("last.txt").exists());
}

#[test]
fn a_name_that_reaches_outside_the_directory_is_refused_before_anything_moves() {
    let outer = fresh_directory("trash-names").real();
    let trash = outer.join("stand-in-trash");
    let program = trash_program(&outer, &trash);
    let directory = outer.join("work");
    fs::create_dir_all(directory.join("sub")).unwrap();
    fs::write(directory.join("good.txt"), "x").unwrap();
    fs::write(directory.join("sub/inner.txt"), "x").unwrap();
    fs::write(outer.join("outside.txt"), "x").unwrap();
    for bad in ["../outside.txt", "sub/inner.txt", "..", ".", ""] {
        let lines = trashed_with(&program, &directory, &["good.txt", bad]);
        assert_eq!(lines.len(), 1, "{bad:?}");
        match &lines[0] {
            Line::Error { kind, error } => {
                assert_eq!(*kind, FailureKind::Other, "{bad:?}");
                assert!(error.starts_with("not the name of an item in "), "{error}");
            }
            other => panic!("not an error: {other:?}"),
        }
        let assessment = run_worker(&Operation::Assess {
            directory: absolute(&directory),
            names: names_of(&["good.txt", bad]),
            home: absolute(&outer.join("no-home")),
        });
        assert!(
            matches!(assessment.last(), Some(Line::Error { .. })),
            "{bad:?}"
        );
    }
    assert!(directory.join("good.txt").exists());
    assert!(outer.join("outside.txt").exists());
    assert!(fs::read_dir(&trash).unwrap().next().is_none());
}

/// What `Rename` answers for the item called `name` in `directory`, for a user whose home
/// directory is `home`.
fn renamed_with_home(directory: &Path, name: &str, new_name: &str, home: &Path) -> Line {
    let lines = run_worker(&Operation::Rename {
        directory: absolute(directory),
        name: name.to_string(),
        new_name: new_name.to_string(),
        home: absolute(home),
    });
    assert_eq!(lines.len(), 1, "a rename answers in one line: {lines:?}");
    lines.into_iter().next().expect("a line")
}

/// The same, for a user whose home directory is elsewhere.
fn renamed(directory: &Path, name: &str, new_name: &str) -> Line {
    renamed_with_home(directory, name, new_name, &directory.join("no-home"))
}

/// The names of the items in `directory`, in order.
fn listed_names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn an_item_is_renamed_in_its_directory() {
    let directory = fresh_directory("rename").real();
    fs::write(directory.join("notes.txt"), "the notes").unwrap();
    fs::create_dir_all(directory.join("folder/sub")).unwrap();
    fs::write(directory.join("folder/sub/inside.txt"), "inside").unwrap();
    fs::write(directory.join("target.txt"), "the target").unwrap();
    symlink(directory.join("target.txt"), directory.join("link")).unwrap();

    for (name, new_name) in [
        ("notes.txt", "my notes.md"),
        ("folder", "archive"),
        ("link", "shortcut"),
    ] {
        match renamed(&directory, name, new_name) {
            Line::Renamed { path } => {
                assert_eq!(path.as_path(), directory.join(new_name), "{name}")
            }
            other => panic!("{name} was not renamed: {other:?}"),
        }
    }
    assert_eq!(
        listed_names(&directory),
        ["archive", "my notes.md", "shortcut", "target.txt"]
    );
    assert_eq!(
        fs::read_to_string(directory.join("my notes.md")).unwrap(),
        "the notes"
    );
    assert_eq!(
        fs::read_to_string(directory.join("archive/sub/inside.txt")).unwrap(),
        "inside"
    );
    // The link was renamed itself: it is a link still, and what it leads to kept its name.
    assert!(fs::symlink_metadata(directory.join("shortcut"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(directory.join("target.txt")).unwrap(),
        "the target"
    );
}

#[test]
fn a_rename_never_takes_the_place_of_another_item() {
    let directory = fresh_directory("rename-taken").real();
    fs::write(directory.join("mine.txt"), "mine").unwrap();
    fs::write(directory.join("other.txt"), "the other").unwrap();
    fs::create_dir(directory.join("folder")).unwrap();
    // A link that leads nowhere has the name all the same.
    symlink(directory.join("nowhere"), directory.join("dangling")).unwrap();

    for taken in ["other.txt", "folder", "dangling"] {
        match renamed(&directory, "mine.txt", taken) {
            Line::Error { kind, error } => {
                assert_eq!(kind, FailureKind::Other, "{taken}");
                assert_eq!(
                    error,
                    format!(
                        "there is already an item called {taken} in {}",
                        directory.display()
                    )
                );
            }
            other => panic!("{taken} was replaced: {other:?}"),
        }
    }
    assert_eq!(
        listed_names(&directory),
        ["dangling", "folder", "mine.txt", "other.txt"]
    );
    assert_eq!(
        fs::read_to_string(directory.join("mine.txt")).unwrap(),
        "mine"
    );
    assert_eq!(
        fs::read_to_string(directory.join("other.txt")).unwrap(),
        "the other"
    );
}

#[test]
fn only_the_capitals_of_a_name_can_change() {
    // Where capitals do not tell names apart, the new name finds the item itself.
    let directory = fresh_directory("rename-capitals").real();
    fs::write(directory.join("notes.txt"), "x").unwrap();
    assert!(matches!(
        renamed(&directory, "notes.txt", "Notes.TXT"),
        Line::Renamed { .. }
    ));
    assert_eq!(listed_names(&directory), ["Notes.TXT"]);
}

#[test]
fn a_rename_is_refused_for_what_is_not_a_name_and_for_what_is_not_there() {
    let outer = fresh_directory("rename-names").real();
    let directory = outer.join("work");
    fs::create_dir_all(directory.join("sub")).unwrap();
    fs::write(directory.join("good.txt"), "x").unwrap();
    fs::write(outer.join("outside.txt"), "x").unwrap();

    for bad in ["../moved.txt", "sub/moved.txt", "/moved.txt", "..", ".", ""] {
        for (name, new_name) in [("good.txt", bad), (bad, "moved.txt")] {
            match renamed(&directory, name, new_name) {
                Line::Error { kind, error } => {
                    assert_eq!(kind, FailureKind::Other, "{name:?} to {new_name:?}");
                    assert!(
                        error.starts_with("not a name an item can have: "),
                        "{error}"
                    );
                }
                other => panic!("{name:?} to {new_name:?}: {other:?}"),
            }
        }
    }
    match renamed(&directory, "good.txt", "good.txt") {
        Line::Error { error, .. } => assert_eq!(error, "good.txt is its name already"),
        other => panic!("renamed to its own name: {other:?}"),
    }
    match renamed(&directory, "gone.txt", "here.txt") {
        Line::Error { kind, .. } => assert_eq!(kind, FailureKind::NotFound),
        other => panic!("renamed what is not there: {other:?}"),
    }
    assert_eq!(listed_names(&directory), ["good.txt", "sub"]);
    assert_eq!(listed_names(&outer), ["outside.txt", "work"]);
}

#[test]
fn what_holds_the_home_directory_or_the_trash_keeps_its_name() {
    let directory = fresh_directory("rename-never").real();
    let home = directory.join("people/you");
    fs::create_dir_all(home.join(".Trash")).unwrap();
    fs::create_dir_all(home.join("documents")).unwrap();
    let cases: [(&Path, &str, &str); 3] = [
        (&directory, "people", "it holds your home directory"),
        (
            &directory.join("people"),
            "you",
            "it holds your home directory",
        ),
        (&home, ".Trash", "it holds the Trash"),
    ];
    for (parent, name, reason) in cases {
        match renamed_with_home(parent, name, "other", &home) {
            Line::Error { error, .. } => assert!(error.ends_with(reason), "{error}"),
            other => panic!("{name} was renamed: {other:?}"),
        }
        assert!(parent.join(name).exists(), "{name} was renamed");
    }
    // What is in the home directory is renamed like anything else.
    assert!(matches!(
        renamed_with_home(&home, "documents", "papers", &home),
        Line::Renamed { .. }
    ));
    assert!(home.join("papers").is_dir());
}

#[test]
fn a_rename_in_a_directory_that_may_not_be_changed_says_so() {
    if runs_as_root() {
        return;
    }
    let directory = fresh_directory("rename-closed").real();
    let closed = directory.join("closed");
    fs::create_dir(&closed).unwrap();
    fs::write(closed.join("notes.txt"), "x").unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o555)).unwrap();
    let answer = renamed(&closed, "notes.txt", "other.txt");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    match answer {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::PermissionDenied);
            assert!(error.starts_with("cannot rename "), "{error}");
        }
        other => panic!("renamed in a closed directory: {other:?}"),
    }
    assert_eq!(listed_names(&closed), ["notes.txt"]);
}

/// What `Duplicate` answers last for the item called `name` in `directory`.
fn duplicated(directory: &Path, name: &str, new_name: &str) -> Line {
    let lines = run_worker(&Operation::Duplicate {
        directory: absolute(directory),
        name: name.to_string(),
        new_name: new_name.to_string(),
    });
    lines.into_iter().last().expect("a last line")
}

/// What `Create` answers for a new `kind` called `name` in `directory`.
fn created(directory: &Path, name: &str, kind: commander::protocol::NewItem) -> Line {
    let lines = run_worker(&Operation::Create {
        directory: absolute(directory),
        name: name.to_string(),
        kind,
    });
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

#[test]
fn a_new_directory_and_a_new_file_are_made_empty() {
    use commander::protocol::NewItem;
    let directory = fresh_directory("create").real();

    match created(&directory, "drafts", NewItem::Directory) {
        Line::Created { path } => assert_eq!(path.as_path(), directory.join("drafts")),
        other => panic!("not created: {other:?}"),
    }
    assert!(fs::symlink_metadata(directory.join("drafts"))
        .unwrap()
        .is_dir());
    assert_eq!(
        listed_names(&directory.join("drafts")),
        Vec::<String>::new()
    );

    match created(&directory, "my notes.txt", NewItem::File) {
        Line::Created { path } => assert_eq!(path.as_path(), directory.join("my notes.txt")),
        other => panic!("not created: {other:?}"),
    }
    let of_file = fs::symlink_metadata(directory.join("my notes.txt")).unwrap();
    assert!(of_file.is_file());
    assert_eq!(of_file.len(), 0);
    assert_eq!(listed_names(&directory), ["drafts", "my notes.txt"]);
}

/// What `Symlink` answers for a link called `new_name` in `destination` to the item called
/// `name` in `directory`.
fn symlinked(
    directory: &Path,
    name: &str,
    destination: &Path,
    new_name: &str,
    target: commander::protocol::SymlinkTarget,
) -> Line {
    let lines = run_worker(&Operation::Symlink {
        directory: absolute(directory),
        name: name.to_string(),
        destination: absolute(destination),
        new_name: new_name.to_string(),
        target,
    });
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

#[test]
fn a_symlink_leads_to_its_item_by_the_full_path_or_from_where_it_is() {
    use commander::protocol::SymlinkTarget::{Full, Relative};
    let outer = fresh_directory("symlink").real();
    let (from, to) = (outer.join("from"), outer.join("deep/to"));
    fs::create_dir_all(from.join("folder")).unwrap();
    fs::create_dir_all(&to).unwrap();
    fs::write(from.join("notes.txt"), "the notes").unwrap();
    std::os::unix::fs::symlink("missing", from.join("broken")).unwrap();
    // The directory of the links, under another path: `..` from there would go elsewhere.
    std::os::unix::fs::symlink(&to, outer.join("shortcut")).unwrap();

    let full = from.join("notes.txt");
    for (name, destination, new_name, target, leads_to) in [
        ("notes.txt", &to, "full.txt", Full, full.as_path()),
        (
            "notes.txt",
            &to,
            "way.txt",
            Relative,
            Path::new("../../from/notes.txt"),
        ),
        (
            "folder",
            &to,
            "folder",
            Relative,
            Path::new("../../from/folder"),
        ),
        // Beside the item, its name is the whole way.
        (
            "notes.txt",
            &from,
            "notes link.txt",
            Relative,
            Path::new("notes.txt"),
        ),
        // A link that leads nowhere is an item as well, and is what the new one leads to.
        (
            "broken",
            &from,
            "broken link",
            Relative,
            Path::new("broken"),
        ),
        (
            "notes.txt",
            &outer.join("shortcut"),
            "real.txt",
            Relative,
            Path::new("../../from/notes.txt"),
        ),
    ] {
        match symlinked(&from, name, destination, new_name, target) {
            Line::Created { path } => assert_eq!(path.as_path(), destination.join(new_name)),
            other => panic!("not made: {other:?}"),
        }
        assert_eq!(fs::read_link(destination.join(new_name)).unwrap(), leads_to);
    }
    for name in ["full.txt", "way.txt", "real.txt"] {
        assert_eq!(fs::read_to_string(to.join(name)).unwrap(), "the notes");
    }
    assert!(to.join("folder").is_dir());
}

#[test]
fn a_symlink_never_takes_the_place_of_an_item_and_needs_one_to_lead_to() {
    use commander::protocol::SymlinkTarget::Full;
    let directory = fresh_directory("symlink-refused").real();
    fs::write(directory.join("notes.txt"), "the notes").unwrap();
    fs::write(directory.join("taken.txt"), "taken").unwrap();
    for name in ["taken.txt", "notes.txt"] {
        match symlinked(&directory, "notes.txt", &directory, name, Full) {
            Line::Error { error, .. } => {
                assert!(
                    error.starts_with("there is already an item called "),
                    "{error}"
                )
            }
            other => panic!("expected an error, got {other:?}"),
        }
    }
    assert_eq!(
        fs::read_to_string(directory.join("taken.txt")).unwrap(),
        "taken"
    );
    assert_eq!(
        fs::read_to_string(directory.join("notes.txt")).unwrap(),
        "the notes"
    );
    match symlinked(&directory, "missing", &directory, "link", Full) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::NotFound);
            assert!(error.starts_with("cannot link to "), "{error}");
        }
        other => panic!("expected an error, got {other:?}"),
    }
    for (name, new_name) in [("notes.txt", "a/b"), ("..", "link"), ("notes.txt", "")] {
        match symlinked(&directory, name, &directory, new_name, Full) {
            Line::Error { error, .. } => {
                assert!(
                    error.starts_with("not a name an item can have: "),
                    "{error}"
                )
            }
            other => panic!("expected an error, got {other:?}"),
        }
    }
    assert_eq!(listed_names(&directory), ["notes.txt", "taken.txt"]);
}

#[test]
fn a_new_item_never_takes_the_place_of_another() {
    use commander::protocol::NewItem;
    let directory = fresh_directory("create-taken").real();
    fs::write(directory.join("notes.txt"), "the notes").unwrap();
    fs::create_dir(directory.join("folder")).unwrap();
    fs::write(directory.join("folder/inside.txt"), "inside").unwrap();
    std::os::unix::fs::symlink(directory.join("nowhere"), directory.join("link")).unwrap();

    // A file, a directory and a link that leads nowhere all hold their names, against both
    // kinds of new item.
    for name in ["notes.txt", "folder", "link"] {
        for kind in [NewItem::Directory, NewItem::File] {
            match created(&directory, name, kind) {
                Line::Error {
                    kind: failure,
                    error,
                } => {
                    assert_eq!(failure, FailureKind::Other, "{name}");
                    assert_eq!(
                        error,
                        format!(
                            "there is already an item called {name} in {}",
                            directory.display()
                        )
                    );
                }
                other => panic!("expected an error for {name}, got {other:?}"),
            }
        }
    }
    assert_eq!(
        fs::read_to_string(directory.join("notes.txt")).unwrap(),
        "the notes"
    );
    assert_eq!(
        fs::read_to_string(directory.join("folder/inside.txt")).unwrap(),
        "inside"
    );
    assert!(fs::symlink_metadata(directory.join("link"))
        .unwrap()
        .is_symlink());
    assert!(!directory.join("nowhere").exists());
}

#[test]
fn a_new_item_is_refused_for_what_is_not_a_name_and_where_it_cannot_be_made() {
    use commander::protocol::NewItem;
    let directory = fresh_directory("create-refused").real();

    for name in ["", ".", "..", "a/b"] {
        match created(&directory, name, NewItem::File) {
            Line::Error { kind, error } => {
                assert_eq!(kind, FailureKind::Other, "{name:?}");
                assert!(
                    error.starts_with("not a name an item can have: "),
                    "{error}"
                );
            }
            other => panic!("expected an error for {name:?}, got {other:?}"),
        }
    }
    assert_eq!(listed_names(&directory), Vec::<String>::new());

    // A directory that is not there.
    match created(&directory.join("missing"), "x", NewItem::Directory) {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::NotFound);
            assert!(error.starts_with("cannot create "), "{error}");
        }
        other => panic!("expected an error, got {other:?}"),
    }

    // A directory that may not be written to.
    let closed = directory.join("closed");
    fs::create_dir(&closed).unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o555)).unwrap();
    let answer = created(&closed, "x", NewItem::File);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    match answer {
        Line::Error { kind, .. } => assert_eq!(kind, FailureKind::PermissionDenied),
        other => panic!("expected an error, got {other:?}"),
    }
}

/// The permission bits of the item at `path` itself.
fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn a_file_is_duplicated_beside_it() {
    let directory = fresh_directory("duplicate-file").real();
    fs::write(directory.join("notes.txt"), "the notes").unwrap();
    fs::set_permissions(
        directory.join("notes.txt"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();

    match duplicated(&directory, "notes.txt", "notes copy.txt") {
        Line::Duplicated { path } => assert_eq!(path.as_path(), directory.join("notes copy.txt")),
        other => panic!("not duplicated: {other:?}"),
    }
    assert_eq!(listed_names(&directory), ["notes copy.txt", "notes.txt"]);
    for name in ["notes.txt", "notes copy.txt"] {
        assert_eq!(
            fs::read_to_string(directory.join(name)).unwrap(),
            "the notes"
        );
        assert_eq!(mode_of(&directory.join(name)), 0o640, "{name}");
    }
    // The copy is a file of its own: changing it leaves the original as it was.
    fs::write(directory.join("notes copy.txt"), "changed").unwrap();
    assert_eq!(
        fs::read_to_string(directory.join("notes.txt")).unwrap(),
        "the notes"
    );
}

#[test]
fn a_directory_is_duplicated_with_everything_under_it() {
    let directory = fresh_directory("duplicate-tree").real();
    let original = directory.join("project");
    fs::create_dir_all(original.join("src/deep")).unwrap();
    fs::create_dir(original.join("empty")).unwrap();
    fs::write(original.join("readme.txt"), "read me").unwrap();
    fs::write(original.join("src/deep/code.txt"), "the code").unwrap();
    // A link is copied as a link to wherever it led, whether that is there or not.
    symlink("src/deep/code.txt", original.join("shortcut")).unwrap();
    symlink("nowhere", original.join("dangling")).unwrap();
    // A directory that may not be changed is copied with what is in it, and its mode.
    fs::set_permissions(original.join("src/deep"), fs::Permissions::from_mode(0o555)).unwrap();
    fs::set_permissions(original.join("empty"), fs::Permissions::from_mode(0o700)).unwrap();

    let answer = duplicated(&directory, "project", "project copy");
    let copy = directory.join("project copy");
    let modes = (
        mode_of(&copy.join("src/deep")),
        mode_of(&copy.join("empty")),
        mode_of(&copy),
    );
    for tree in [&original, &copy] {
        let _ = fs::set_permissions(tree.join("src/deep"), fs::Permissions::from_mode(0o755));
    }
    match answer {
        Line::Duplicated { path } => assert_eq!(path.as_path(), copy),
        other => panic!("not duplicated: {other:?}"),
    }
    assert_eq!(listed_names(&directory), ["project", "project copy"]);
    assert_eq!(
        listed_names(&copy),
        ["dangling", "empty", "readme.txt", "shortcut", "src"]
    );
    assert_eq!(
        fs::read_to_string(copy.join("src/deep/code.txt")).unwrap(),
        "the code"
    );
    assert_eq!(
        fs::read_link(copy.join("shortcut")).unwrap(),
        Path::new("src/deep/code.txt")
    );
    assert_eq!(
        fs::read_link(copy.join("dangling")).unwrap(),
        Path::new("nowhere")
    );
    assert_eq!(modes, (0o555, 0o700, mode_of(&original)));
}

#[test]
fn a_link_is_duplicated_as_a_link() {
    let directory = fresh_directory("duplicate-link").real();
    fs::write(directory.join("target.txt"), "the target").unwrap();
    symlink("target.txt", directory.join("link")).unwrap();
    assert!(matches!(
        duplicated(&directory, "link", "link copy"),
        Line::Duplicated { .. }
    ));
    assert_eq!(
        listed_names(&directory),
        ["link", "link copy", "target.txt"]
    );
    assert_eq!(
        fs::read_link(directory.join("link copy")).unwrap(),
        Path::new("target.txt")
    );
}

#[test]
fn a_duplicate_never_takes_the_place_of_another_item() {
    let directory = fresh_directory("duplicate-taken").real();
    fs::write(directory.join("mine.txt"), "mine").unwrap();
    fs::write(directory.join("other.txt"), "the other").unwrap();
    fs::create_dir(directory.join("folder")).unwrap();
    symlink(directory.join("nowhere"), directory.join("dangling")).unwrap();
    for taken in ["other.txt", "folder", "dangling"] {
        match duplicated(&directory, "mine.txt", taken) {
            Line::Error { kind, error } => {
                assert_eq!(kind, FailureKind::Other, "{taken}");
                assert_eq!(
                    error,
                    format!(
                        "there is already an item called {taken} in {}",
                        directory.display()
                    )
                );
            }
            other => panic!("{taken} was replaced: {other:?}"),
        }
    }
    // An unfinished copy of that name is in the way too, and is left as it is.
    fs::write(directory.join("free.txt.partial"), "half").unwrap();
    match duplicated(&directory, "mine.txt", "free.txt") {
        Line::Error { error, .. } => {
            assert!(
                error.starts_with("an unfinished copy is in the way"),
                "{error}"
            )
        }
        other => panic!("copied over an unfinished copy: {other:?}"),
    }
    assert_eq!(
        listed_names(&directory),
        [
            "dangling",
            "folder",
            "free.txt.partial",
            "mine.txt",
            "other.txt"
        ]
    );
    assert_eq!(
        fs::read_to_string(directory.join("other.txt")).unwrap(),
        "the other"
    );
    assert_eq!(
        fs::read_to_string(directory.join("free.txt.partial")).unwrap(),
        "half"
    );
}

#[test]
fn a_duplicate_is_whole_or_it_is_not_there() {
    let directory = fresh_directory("duplicate-whole").real();
    let original = directory.join("project");
    fs::create_dir_all(original.join("a/b")).unwrap();
    fs::write(original.join("a/first.txt"), "x").unwrap();
    fs::write(original.join("a/b/second.txt"), "x").unwrap();
    // A pipe is neither a file, a directory nor a link.
    let made = Command::new("mkfifo")
        .arg(original.join("a/b/pipe"))
        .status()
        .unwrap();
    assert!(made.success());
    match duplicated(&directory, "project", "project copy") {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::Other);
            assert_eq!(
                error,
                format!(
                    "cannot copy {}: it is neither a file, a directory nor a link",
                    original.join("a/b/pipe").display()
                )
            );
        }
        other => panic!("a pipe was copied: {other:?}"),
    }
    assert_eq!(listed_names(&directory), ["project"]);

    // A file that may not be read: what was copied before it is removed again.
    fs::remove_file(original.join("a/b/pipe")).unwrap();
    if runs_as_root() {
        return;
    }
    fs::set_permissions(
        original.join("a/b/second.txt"),
        fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    match duplicated(&directory, "project", "project copy") {
        Line::Error { kind, error } => {
            assert_eq!(kind, FailureKind::PermissionDenied);
            assert!(error.starts_with("cannot copy "), "{error}");
            assert!(error.contains("second.txt"), "{error}");
        }
        other => panic!("a file that may not be read was copied: {other:?}"),
    }
    assert_eq!(listed_names(&directory), ["project"]);
}

#[test]
fn a_duplicate_is_refused_for_what_is_not_a_name_and_for_what_is_not_there() {
    let outer = fresh_directory("duplicate-names").real();
    let directory = outer.join("work");
    fs::create_dir_all(directory.join("sub")).unwrap();
    fs::write(directory.join("good.txt"), "x").unwrap();
    for bad in ["../copy.txt", "sub/copy.txt", "/copy.txt", "..", ".", ""] {
        for (name, new_name) in [("good.txt", bad), (bad, "copy.txt")] {
            match duplicated(&directory, name, new_name) {
                Line::Error { kind, error } => {
                    assert_eq!(kind, FailureKind::Other, "{name:?} to {new_name:?}");
                    assert!(
                        error.starts_with("not a name an item can have: "),
                        "{error}"
                    );
                }
                other => panic!("{name:?} to {new_name:?}: {other:?}"),
            }
        }
    }
    match duplicated(&directory, "good.txt", "good.txt") {
        Line::Error { error, .. } => assert_eq!(error, "good.txt is the name of the item itself"),
        other => panic!("copied onto itself: {other:?}"),
    }
    match duplicated(&directory, "gone.txt", "here.txt") {
        Line::Error { kind, .. } => assert_eq!(kind, FailureKind::NotFound),
        other => panic!("copied what is not there: {other:?}"),
    }
    assert_eq!(listed_names(&directory), ["good.txt", "sub"]);
    assert_eq!(listed_names(&outer), ["work"]);
}

/// Makes the worker count the destination as being on another disk than the items.
const ON_ANOTHER_DISK: [(&str, &str); 1] = [("COMMANDER_OTHER_DISK", "1")];

/// What a `Survey` line says.
#[derive(Debug)]
struct Surveyed {
    directories: u64,
    files: u64,
    links: u64,
    aliases: u64,
    bytes: u64,
    by_renaming: bool,
    same_disk: bool,
    needed: u64,
    available: Option<u64>,
    refused: Vec<Finding>,
    warned: Vec<Finding>,
}

impl Surveyed {
    /// The line's content; fails the test for any other line.
    fn from_line(line: &Line) -> Surveyed {
        match line.clone() {
            Line::Survey {
                directories,
                files,
                links,
                aliases,
                bytes,
                by_renaming,
                same_disk,
                needed,
                available,
                refused,
                warned,
            } => Surveyed {
                directories,
                files,
                links,
                aliases,
                bytes,
                by_renaming,
                same_disk,
                needed,
                available,
                refused,
                warned,
            },
            other => panic!("expected a survey, got {other:?}"),
        }
    }

    /// What stands in the way, each as its sentence and the items it names.
    fn in_the_way(&self) -> Vec<(&str, Vec<&str>)> {
        said_by(&self.refused)
    }

    /// What the user is told, each as its sentence and the items it names.
    fn told(&self) -> Vec<(&str, Vec<&str>)> {
        said_by(&self.warned)
    }
}

/// Findings as their sentences and the items they name.
fn said_by(findings: &[Finding]) -> Vec<(&str, Vec<&str>)> {
    findings
        .iter()
        .map(|finding| {
            let examples = finding.examples.iter().map(String::as_str).collect();
            (finding.what.as_str(), examples)
        })
        .collect()
}

/// The survey of copying the items called `names` in `directory` to `destination`, or of
/// moving them when `moving`, with `environment` added to the worker's own.
fn surveyed_with(
    directory: &Path,
    names: &[&str],
    destination: &Path,
    moving: bool,
    environment: &[(&str, &str)],
) -> Surveyed {
    let operation = Operation::Survey {
        directory: absolute(directory),
        names: names_of(names),
        destination: absolute(destination),
        moving,
        home: absolute(&directory.join("no-home")),
    };
    let lines = run_worker_with_environment(&operation, environment);
    Surveyed::from_line(lines.last().expect("a last line"))
}

/// The survey of a copy, on the disk the test runs on.
fn surveyed_copy(directory: &Path, names: &[&str], destination: &Path) -> Surveyed {
    surveyed_with(directory, names, destination, false, &[])
}

/// The lines `Transfer` writes for the items called `names` in `directory`.
fn transferred_with(
    directory: &Path,
    names: &[&str],
    destination: &Path,
    moving: bool,
    environment: &[(&str, &str)],
) -> Vec<Line> {
    let operation = Operation::Transfer {
        directory: absolute(directory),
        names: names_of(names),
        destination: absolute(destination),
        moving,
        home: absolute(&directory.join("no-home")),
    };
    run_worker_with_environment(&operation, environment)
}

/// Two directories side by side for a copy or a move: `work`, where the items are, and
/// `other`, where they go. What is given keeps them until it is dropped.
fn two_directories(test_name: &str) -> (TestDirectory, std::path::PathBuf, std::path::PathBuf) {
    let outer = fresh_directory(test_name).real();
    let work = outer.join("work");
    let other = outer.join("other");
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&other).unwrap();
    (outer, work, other)
}

/// Sets when the item at `path` was last changed to a day in 1999.
fn date_in_1999(path: &Path) -> std::time::SystemTime {
    let day = std::time::UNIX_EPOCH + Duration::from_secs(925_000_000);
    fs::File::open(path).unwrap().set_modified(day).unwrap();
    day
}

#[test]
fn a_survey_counts_what_a_copy_would_write() {
    let (_outer, work, other) = two_directories("survey-counts");
    fs::create_dir_all(work.join("project/src/deep")).unwrap();
    fs::create_dir(work.join("project/empty")).unwrap();
    fs::write(work.join("project/readme.txt"), "x".repeat(10)).unwrap();
    fs::write(work.join("project/src/deep/code.txt"), "x".repeat(5000)).unwrap();
    fs::write(work.join("notes.txt"), "x".repeat(300)).unwrap();
    fs::write(work.join("not asked for.txt"), "x".repeat(999)).unwrap();

    let survey = surveyed_copy(&work, &["project", "notes.txt"], &other);
    assert_eq!((survey.directories, survey.files, survey.links), (4, 3, 0));
    assert_eq!(survey.bytes, 5310);
    // Four directories and three files, each in whole pieces of the disk: how large a piece
    // is depends on the disk the test runs on, so the room is only held to its least.
    assert!(survey.needed >= survey.bytes, "{}", survey.needed);
    assert!(survey.needed >= 7 * 512, "{}", survey.needed);
    assert!(survey.same_disk);
    assert!(!survey.by_renaming);
    assert!(survey.available.is_some_and(|available| available > 0));
    assert_eq!(survey.aliases, 0);
    assert!(survey.in_the_way().is_empty(), "{:?}", survey.refused);
    assert!(survey.told().is_empty(), "{:?}", survey.warned);
}

#[test]
fn a_survey_tells_about_links_and_aliases() {
    let (_outer, work, other) = two_directories("survey-tells");
    fs::create_dir(work.join("folder")).unwrap();
    fs::write(work.join("folder/target.txt"), "x").unwrap();
    symlink("target.txt", work.join("folder/link")).unwrap();
    symlink("/nowhere", work.join("dangling")).unwrap();
    // What "Make Alias" writes begins like this.
    let mut alias = b"book\0\0\0\0mark\0\0\0\0".to_vec();
    alias.extend_from_slice(&[7; 400]);
    fs::write(work.join("folder/target alias"), alias).unwrap();
    // A file that only begins a little like one is no alias.
    fs::write(work.join("folder/book.txt"), "book").unwrap();

    let survey = surveyed_copy(&work, &["folder", "dangling"], &other);
    assert_eq!((survey.directories, survey.files, survey.links), (1, 3, 2));
    assert_eq!(survey.aliases, 1);
    assert!(survey.in_the_way().is_empty(), "{:?}", survey.refused);
    let told = survey.told();
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        told[0].0,
        "2 links go as links: each leads where it led before, which from the new place may \
         be somewhere else, or nowhere"
    );
    let mut links = told[0].1.clone();
    links.sort();
    assert_eq!(links, ["dangling", "folder/link"]);
    assert_eq!(
        told[1],
        (
            "1 file is an alias of the macOS desktop; it is copied as it is, and keeps \
             pointing at the original",
            vec!["folder/target alias"]
        )
    );
}

#[test]
fn a_survey_says_what_cannot_be_copied() {
    let (_outer, work, other) = two_directories("survey-refuses");
    fs::create_dir_all(work.join("folder/sub")).unwrap();
    fs::write(work.join("folder/plain.txt"), "x").unwrap();
    // A pipe, a socket, and a file with two names.
    let made = Command::new("mkfifo")
        .arg(work.join("folder/pipe"))
        .status()
        .unwrap();
    assert!(made.success());
    // A socket's path must be short, so it is made in /tmp and moved to its place.
    let short_path = format!("/tmp/commander-test-{}.socket", std::process::id());
    let _ = fs::remove_file(&short_path);
    let _socket = std::os::unix::net::UnixListener::bind(&short_path).unwrap();
    fs::rename(&short_path, work.join("folder/sub/socket")).unwrap();
    fs::write(work.join("folder/one name.txt"), "x").unwrap();
    fs::hard_link(
        work.join("folder/one name.txt"),
        work.join("folder/sub/other name.txt"),
    )
    .unwrap();

    let survey = surveyed_copy(&work, &["folder"], &other);
    let in_the_way = survey.in_the_way();
    assert_eq!(in_the_way.len(), 3, "{in_the_way:?}");
    assert_eq!(
        in_the_way[0],
        ("1 named pipe cannot be copied", vec!["folder/pipe"])
    );
    assert_eq!(
        in_the_way[1],
        ("1 socket cannot be copied", vec!["folder/sub/socket"])
    );
    assert_eq!(
        in_the_way[2].0,
        "2 files have more than one name (hard links); a copy would be a file of its own, no \
         longer one with the others"
    );
    let mut linked = in_the_way[2].1.clone();
    linked.sort();
    assert_eq!(linked, ["folder/one name.txt", "folder/sub/other name.txt"]);
    // What stands in the way is still counted: the survey says how much there is.
    assert_eq!((survey.directories, survey.files), (2, 3));
}

#[test]
fn a_survey_says_what_cannot_be_read() {
    if runs_as_root() {
        return;
    }
    let (_outer, work, other) = two_directories("survey-unreadable");
    fs::create_dir_all(work.join("folder/closed")).unwrap();
    fs::write(work.join("folder/closed/inside.txt"), "x").unwrap();
    fs::write(work.join("folder/secret.txt"), "x").unwrap();
    fs::write(work.join("secret too.txt"), "x").unwrap();
    let closed = |path: &Path, mode: u32| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    closed(&work.join("folder/secret.txt"), 0o000);
    closed(&work.join("secret too.txt"), 0o200);
    closed(&work.join("folder/closed"), 0o000);
    let survey = surveyed_copy(&work, &["folder", "secret too.txt"], &other);
    closed(&work.join("folder/closed"), 0o755);

    let in_the_way = survey.in_the_way();
    assert_eq!(in_the_way.len(), 2, "{in_the_way:?}");
    assert_eq!(
        in_the_way[0],
        ("1 directory cannot be read", vec!["folder/closed"])
    );
    assert_eq!(in_the_way[1].0, "2 files cannot be read");
    let mut files = in_the_way[1].1.clone();
    files.sort();
    assert_eq!(files, ["folder/secret.txt", "secret too.txt"]);
}

#[test]
fn a_survey_says_when_the_destination_cannot_take_the_items() {
    let (_outer, work, other) = two_directories("survey-destination");
    fs::create_dir_all(work.join("folder/inner")).unwrap();
    fs::write(work.join("taken.txt"), "mine").unwrap();
    fs::write(work.join("half.txt"), "mine").unwrap();
    fs::write(work.join("free.txt"), "mine").unwrap();
    fs::write(other.join("taken.txt"), "theirs").unwrap();
    fs::write(other.join("half.txt.partial"), "half").unwrap();
    // A link that leads nowhere takes a name too.
    fs::create_dir(work.join("dangling")).unwrap();
    symlink("/nowhere", other.join("dangling")).unwrap();

    let names = ["taken.txt", "half.txt", "free.txt", "dangling", "gone.txt"];
    let survey = surveyed_copy(&work, &names, &other);
    let in_the_way = survey.in_the_way();
    assert_eq!(
        in_the_way,
        [
            ("1 item is not there any more", vec!["gone.txt"]),
            (
                "the destination already has items of these 2 names",
                vec!["taken.txt", "dangling"]
            ),
            (
                "an unfinished copy of this name is in the destination, to be deleted first",
                vec!["half.txt"]
            ),
        ]
    );

    // Into itself, and into the directory the items are in already.
    let survey = surveyed_copy(&work, &["folder"], &work.join("folder/inner"));
    assert_eq!(
        survey.in_the_way(),
        [(
            format!(
                "{} is inside folder, which would go into itself",
                work.join("folder/inner").display()
            )
            .as_str(),
            vec![]
        )]
    );
    let survey = surveyed_copy(&work, &["free.txt"], &work);
    assert_eq!(
        survey.in_the_way(),
        [(
            format!("the items are in {} already", work.display()).as_str(),
            vec![]
        )]
    );

    // A destination that is not there, or is a file, is an error and no survey.
    for (destination, kind) in [
        (work.join("nowhere"), FailureKind::NotFound),
        (work.join("free.txt"), FailureKind::NotADirectory),
    ] {
        let (found, _) = failure_of(&Operation::Survey {
            directory: absolute(&work),
            names: names_of(&["folder"]),
            destination: absolute(&destination),
            moving: false,
            home: absolute(&work.join("no-home")),
        });
        assert_eq!(found, kind, "{}", destination.display());
    }
}

#[test]
fn a_survey_says_when_the_destination_may_not_be_added_to() {
    if runs_as_root() {
        return;
    }
    let (_outer, work, other) = two_directories("survey-read-only");
    fs::write(work.join("notes.txt"), "x").unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o555)).unwrap();
    let survey = surveyed_copy(&work, &["notes.txt"], &other);
    fs::set_permissions(&other, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        survey.in_the_way(),
        [(
            format!(
                "nothing can be added to {}: you have no permission to change it, or it is \
                 on a disk that is read-only",
                other.display()
            )
            .as_str(),
            vec![]
        )]
    );
}

#[test]
fn a_move_on_one_disk_is_a_renaming_and_looks_at_nothing_under_the_items() {
    let (_outer, work, other) = two_directories("survey-renaming");
    fs::create_dir_all(work.join("folder/sub")).unwrap();
    fs::write(work.join("folder/sub/a.txt"), "x".repeat(100)).unwrap();
    fs::write(work.join("notes.txt"), "x").unwrap();
    symlink("notes.txt", work.join("link")).unwrap();
    // What would stand in the way of a copy goes along with a renaming.
    let made = Command::new("mkfifo")
        .arg(work.join("folder/pipe"))
        .status()
        .unwrap();
    assert!(made.success());
    fs::hard_link(work.join("notes.txt"), work.join("folder/second name.txt")).unwrap();

    let names = ["folder", "notes.txt", "link"];
    let survey = surveyed_with(&work, &names, &other, true, &[]);
    assert!(survey.by_renaming && survey.same_disk);
    // The items alone are counted.
    assert_eq!((survey.directories, survey.files, survey.links), (1, 1, 1));
    assert_eq!(
        (survey.bytes, survey.needed, survey.available),
        (0, 0, None)
    );
    assert!(survey.in_the_way().is_empty(), "{:?}", survey.refused);
    assert_eq!(
        survey.told(),
        [(
            "1 link goes as a link: it leads where it led before, which from the new place \
             may be somewhere else, or nowhere",
            vec!["link"]
        )]
    );

    // A name that is taken stands in the way of a renaming as of a copy.
    fs::write(other.join("notes.txt"), "theirs").unwrap();
    let survey = surveyed_with(&work, &names, &other, true, &[]);
    assert_eq!(
        survey.in_the_way(),
        [(
            "the destination already has an item of this name",
            vec!["notes.txt"]
        )]
    );
}

#[test]
fn a_move_to_another_disk_is_surveyed_like_a_copy_and_must_be_let_to_remove() {
    if runs_as_root() {
        return;
    }
    let (_outer, work, other) = two_directories("survey-move-away");
    fs::create_dir_all(work.join("folder/kept shut")).unwrap();
    fs::write(work.join("folder/kept shut/a.txt"), "x").unwrap();
    fs::write(work.join("folder/b.txt"), "x").unwrap();
    // It can be read, so it can be copied; but nothing can be taken out of it.
    fs::set_permissions(
        work.join("folder/kept shut"),
        fs::Permissions::from_mode(0o555),
    )
    .unwrap();
    let survey = surveyed_with(&work, &["folder"], &other, true, &ON_ANOTHER_DISK);
    let as_a_copy = surveyed_with(&work, &["folder"], &other, false, &ON_ANOTHER_DISK);
    fs::set_permissions(
        work.join("folder/kept shut"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();

    assert!(!survey.by_renaming && !survey.same_disk);
    assert_eq!((survey.directories, survey.files), (2, 2));
    assert_eq!(
        survey.in_the_way(),
        [(
            "1 directory cannot be taken away: you have no permission to change it",
            vec!["folder/kept shut"]
        )]
    );
    assert!(as_a_copy.in_the_way().is_empty(), "{:?}", as_a_copy.refused);

    // What holds the home directory stays where it is.
    let operation = Operation::Survey {
        directory: absolute(&work),
        names: names_of(&["folder"]),
        destination: absolute(&other),
        moving: true,
        home: absolute(&work.join("folder/kept shut")),
    };
    let lines = run_worker_with_environment(&operation, &ON_ANOTHER_DISK);
    let survey = Surveyed::from_line(lines.last().unwrap());
    assert_eq!(
        survey.in_the_way(),
        [(
            "folder stays where it is: it holds your home directory",
            vec![]
        )]
    );
}

#[test]
fn a_locked_item_is_told_about_for_a_copy_and_stands_in_the_way_of_a_move() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let (_outer, work, other) = two_directories("survey-locked");
    fs::create_dir(work.join("folder")).unwrap();
    let locked = work.join("folder/locked.txt");
    fs::write(&locked, "x").unwrap();
    let lock = |flag: &str| {
        let status = Command::new("chflags")
            .arg(flag)
            .arg(&locked)
            .status()
            .unwrap();
        assert!(status.success());
    };
    lock("uchg");
    let copy = surveyed_copy(&work, &["folder"], &other);
    let moved = surveyed_with(&work, &["folder"], &other, true, &ON_ANOTHER_DISK);
    lock("nouchg");
    assert!(copy.in_the_way().is_empty(), "{:?}", copy.refused);
    assert_eq!(
        copy.told(),
        [(
            "1 item is locked, and so is its copy: it cannot be changed or deleted until it \
             is unlocked",
            vec!["folder/locked.txt"]
        )]
    );
    assert_eq!(
        moved.in_the_way(),
        [(
            "1 item is locked, so the original cannot be removed",
            vec!["folder/locked.txt"]
        )]
    );
}

/// What the `Progress` lines among `lines` counted last, as items and bytes.
fn last_progress(lines: &[Line]) -> Option<(u64, u64)> {
    lines.iter().rev().find_map(|line| match line {
        Line::Progress { items, bytes } => Some((*items, *bytes)),
        _ => None,
    })
}

#[test]
fn items_are_copied_to_another_directory_and_the_originals_stay() {
    let (_outer, work, other) = two_directories("transfer-copy");
    fs::create_dir_all(work.join("project/src")).unwrap();
    fs::create_dir(work.join("project/empty")).unwrap();
    fs::write(work.join("project/src/code.txt"), "the code").unwrap();
    fs::write(work.join("notes.txt"), "the notes").unwrap();
    fs::write(work.join("untouched.txt"), "x").unwrap();
    symlink("src/code.txt", work.join("project/shortcut")).unwrap();
    fs::write(other.join("was here.txt"), "theirs").unwrap();
    // Dates and permissions go along.
    fs::set_permissions(
        work.join("project/src/code.txt"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    fs::set_permissions(
        work.join("project/empty"),
        fs::Permissions::from_mode(0o750),
    )
    .unwrap();
    let day = date_in_1999(&work.join("project/src/code.txt"));
    date_in_1999(&work.join("project/src"));
    date_in_1999(&work.join("project"));

    let lines = transferred_with(&work, &["project", "notes.txt"], &other, false, &[]);
    // It looks first, and says how much there is; the last line is the answer.
    assert_eq!(
        lines[0],
        Line::Total {
            items: 6,
            bytes: 17
        }
    );
    assert_eq!(
        lines.last(),
        Some(&Line::Transferred {
            done: 2,
            kept: Vec::new()
        })
    );
    assert_eq!(
        listed_names(&other),
        ["notes.txt", "project", "was here.txt"]
    );
    assert_eq!(
        listed_names(&other.join("project")),
        ["empty", "shortcut", "src"]
    );
    assert_eq!(
        fs::read_to_string(other.join("project/src/code.txt")).unwrap(),
        "the code"
    );
    assert_eq!(
        fs::read_link(other.join("project/shortcut")).unwrap(),
        Path::new("src/code.txt")
    );
    assert_eq!(mode_of(&other.join("project/src/code.txt")), 0o640);
    assert_eq!(mode_of(&other.join("project/empty")), 0o750);
    for dated in ["project/src/code.txt", "project/src", "project"] {
        let modified = fs::metadata(other.join(dated)).unwrap().modified().unwrap();
        assert_eq!(modified, day, "{dated}");
    }
    // The originals are as they were.
    assert_eq!(
        listed_names(&work),
        ["notes.txt", "project", "untouched.txt"]
    );
    assert_eq!(
        fs::read_to_string(work.join("project/src/code.txt")).unwrap(),
        "the code"
    );
}

#[test]
fn a_move_on_one_disk_renames_whatever_the_items_hold() {
    let (_outer, work, other) = two_directories("transfer-rename");
    fs::create_dir_all(work.join("folder/sub")).unwrap();
    fs::write(work.join("folder/sub/a.txt"), "inside").unwrap();
    fs::write(work.join("notes.txt"), "the notes").unwrap();
    fs::write(work.join("stays.txt"), "x").unwrap();
    let made = Command::new("mkfifo")
        .arg(work.join("folder/pipe"))
        .status()
        .unwrap();
    assert!(made.success());

    let lines = transferred_with(&work, &["folder", "notes.txt"], &other, true, &[]);
    // A renaming: the two items alone are counted.
    assert_eq!(lines[0], Line::Total { items: 2, bytes: 0 });
    assert_eq!(
        lines.last(),
        Some(&Line::Transferred {
            done: 2,
            kept: Vec::new()
        })
    );
    assert_eq!(listed_names(&work), ["stays.txt"]);
    assert_eq!(listed_names(&other), ["folder", "notes.txt"]);
    assert_eq!(
        fs::read_to_string(other.join("folder/sub/a.txt")).unwrap(),
        "inside"
    );
    assert!(other.join("folder/pipe").exists());
}

#[test]
fn a_move_to_another_disk_copies_and_then_removes_the_originals() {
    let (_outer, work, other) = two_directories("transfer-move-away");
    fs::create_dir_all(work.join("folder/sub")).unwrap();
    fs::write(work.join("folder/sub/a.txt"), "inside").unwrap();
    fs::write(work.join("folder/b.txt"), "x".repeat(2000)).unwrap();
    symlink("b.txt", work.join("folder/link")).unwrap();
    fs::write(work.join("notes.txt"), "the notes").unwrap();
    fs::write(work.join("stays.txt"), "x").unwrap();

    let names = ["folder", "notes.txt"];
    let lines = transferred_with(&work, &names, &other, true, &ON_ANOTHER_DISK);
    // Everything under the items is counted: it is copied, not renamed.
    assert_eq!(
        lines[0],
        Line::Total {
            items: 6,
            bytes: 2015
        }
    );
    assert_eq!(
        lines.last(),
        Some(&Line::Transferred {
            done: 2,
            kept: Vec::new()
        })
    );
    assert_eq!(listed_names(&work), ["stays.txt"]);
    assert_eq!(listed_names(&other), ["folder", "notes.txt"]);
    assert_eq!(
        listed_names(&other.join("folder")),
        ["b.txt", "link", "sub"]
    );
    assert_eq!(
        fs::read_to_string(other.join("folder/sub/a.txt")).unwrap(),
        "inside"
    );
    assert_eq!(
        fs::read_to_string(other.join("notes.txt")).unwrap(),
        "the notes"
    );
}

#[test]
fn nothing_is_copied_or_moved_while_something_stands_in_the_way() {
    let (_outer, work, other) = two_directories("transfer-refused");
    fs::create_dir(work.join("folder")).unwrap();
    fs::write(work.join("folder/a.txt"), "mine").unwrap();
    fs::write(work.join("notes.txt"), "mine").unwrap();
    fs::write(other.join("notes.txt"), "theirs").unwrap();
    for moving in [false, true] {
        let lines = transferred_with(&work, &["folder", "notes.txt"], &other, moving, &[]);
        assert_eq!(lines.len(), 1, "{lines:?}");
        match &lines[0] {
            Line::Error { kind, error } => {
                assert_eq!(*kind, FailureKind::Other);
                assert_eq!(
                    *error,
                    format!(
                        "nothing is {}: the destination already has an item of this name",
                        if moving { "moved" } else { "copied" }
                    )
                );
            }
            other => panic!("it started: {other:?}"),
        }
        // Not even the item whose name is free went.
        assert_eq!(listed_names(&work), ["folder", "notes.txt"]);
        assert_eq!(listed_names(&other), ["notes.txt"]);
        assert_eq!(
            fs::read_to_string(other.join("notes.txt")).unwrap(),
            "theirs"
        );
    }

    // Several things in the way: the first is said, and how many more there are.
    fs::hard_link(work.join("folder/a.txt"), work.join("folder/second name")).unwrap();
    let lines = transferred_with(&work, &["folder", "notes.txt"], &other, false, &[]);
    match &lines[0] {
        Line::Error { error, .. } => assert_eq!(
            error,
            "nothing is copied: the destination already has an item of this name, and 1 \
             thing more stands in the way"
        ),
        other => panic!("it started: {other:?}"),
    }
}

#[test]
fn a_large_copy_reports_how_far_it_is() {
    let (_outer, work, other) = two_directories("transfer-progress");
    fs::create_dir(work.join("many")).unwrap();
    for number in 0..3000 {
        fs::write(work.join(format!("many/{number}.txt")), "x".repeat(100)).unwrap();
    }
    // Large enough to be watched while it is copied.
    fs::write(work.join("large.bin"), vec![7u8; 9 * 1024 * 1024]).unwrap();
    let names = ["many", "large.bin"];
    let lines = transferred_with(&work, &names, &other, false, &ON_ANOTHER_DISK);
    let all_bytes = 3000 * 100 + 9 * 1024 * 1024;
    assert_eq!(
        lines[0],
        Line::Total {
            items: 3002,
            bytes: all_bytes
        }
    );
    assert_eq!(
        lines.last(),
        Some(&Line::Transferred {
            done: 2,
            kept: Vec::new()
        })
    );
    // No line says more than there is.
    for line in &lines {
        if let Line::Progress { items, bytes } = line {
            assert!(*items <= 3002 && *bytes <= all_bytes, "{line:?}");
        }
    }
    if let Some((items, bytes)) = last_progress(&lines) {
        assert!(items <= 3002 && bytes <= all_bytes);
    }
    assert_eq!(
        fs::metadata(other.join("large.bin")).unwrap().len(),
        9 * 1024 * 1024
    );
    assert_eq!(fs::read_dir(other.join("many")).unwrap().count(), 3000);
}

/// A directory to search in: text on three levels, a hidden directory, a file that is not
/// text, an empty file, and a link to a directory. `a.txt` ends without a line break, and
/// the files after it must still be told apart from it.
fn directory_to_search(test_name: &str) -> TestDirectory {
    let directory = fresh_directory(test_name).real();
    fs::create_dir_all(directory.join("docs/deep")).unwrap();
    fs::create_dir(directory.join(".hidden")).unwrap();
    let in_a = "first line\nError: disk is full here\n\tthe Errorless one and Error twice Error\nlast without a line break";
    fs::write(directory.join("a.txt"), in_a).unwrap();
    fs::write(directory.join("docs/notes.md"), "nothing here\n").unwrap();
    fs::write(
        directory.join("docs/deep/Error log.txt"),
        "an Error deep down\n",
    )
    .unwrap();
    fs::write(directory.join(".hidden/secret.txt"), "hidden Error\n").unwrap();
    fs::write(directory.join("binary.dat"), b"bin\0ary Error\n").unwrap();
    fs::write(directory.join("empty.txt"), "").unwrap();
    symlink(directory.join("docs"), directory.join("link-to-docs")).unwrap();
    directory
}

/// The `Search` operation for `text` below `directory`.
fn search_for(directory: &Path, text: &str, looks_in: SearchIn, reads_as: SearchAs) -> Operation {
    Operation::Search {
        directory: absolute(directory),
        text: text.to_string(),
        looks_in,
        reads_as,
    }
}

/// The finds among `lines`, each as a short text: the path from `top` on, and for a find
/// inside a file its line and the text around it, with the find between bars.
fn finds_in(lines: &[Line], top: &Path) -> Vec<String> {
    let mut finds = Vec::new();
    for line in lines {
        let Line::Hit { path, kind, place } = line else {
            continue;
        };
        let below = path
            .as_path()
            .strip_prefix(top)
            .expect("a find below the directory")
            .to_str()
            .unwrap();
        finds.push(match place {
            Some(place) => format!(
                "{below}:{}:{}|{}|{}",
                place.line, place.before, place.matched, place.after
            ),
            None => format!("{below} ({kind:?})"),
        });
    }
    finds
}

/// The last line of a search that ran to its end: how many names or files it went through,
/// how many directories it did not read, how many finds it had, and whether it was cut short.
fn end_of_search(lines: &[Line]) -> (u64, u64, u64, bool) {
    match lines.last() {
        Some(Line::Searched {
            searched,
            unread,
            hits,
            cut_short,
            ..
        }) => (*searched, *unread, *hits, *cut_short),
        other => panic!("not the end of a search: {other:?}"),
    }
}

#[test]
fn a_search_inside_files_gives_each_line_once_with_what_stands_around_the_find() {
    let directory = directory_to_search("search-content");
    let lines = run_worker(&search_for(
        &directory,
        "Error",
        SearchIn::Content,
        SearchAs::Exact,
    ));
    // The nearest level first, and each level in the order of the names. A line with the
    // text three times is one find, at the first of them. The file that is not text and the
    // files behind the link are not there.
    assert_eq!(
        finds_in(&lines, &directory),
        [
            "a.txt:2:|Error|: disk is full here",
            "a.txt:3:the |Error|less one and Error twice Error",
            ".hidden/secret.txt:1:hidden |Error|",
            "docs/deep/Error log.txt:1:an |Error| deep down",
        ]
    );
    // Four files of text were read: not the empty one, and not the one with a zero byte.
    assert_eq!(end_of_search(&lines), (4, 0, 4, false));
}

#[test]
fn a_search_tells_capital_letters_from_small_ones_and_reads_an_expression_only_when_asked() {
    let directory = directory_to_search("search-reading");
    let small = run_worker(&search_for(
        &directory,
        "error",
        SearchIn::Content,
        SearchAs::Exact,
    ));
    assert_eq!(end_of_search(&small), (4, 0, 0, false));
    let expression = "E[a-z]+ (twice|log)";
    let as_expression = run_worker(&search_for(
        &directory,
        expression,
        SearchIn::Content,
        SearchAs::Regex,
    ));
    assert_eq!(
        finds_in(&as_expression, &directory),
        ["a.txt:3:the Errorless one and |Error twice| Error"]
    );
    // As the very characters, the expression is in no file.
    let as_text = run_worker(&search_for(
        &directory,
        expression,
        SearchIn::Content,
        SearchAs::Exact,
    ));
    assert_eq!(finds_in(&as_text, &directory), Vec::<String>::new());
}

#[test]
fn a_search_in_names_finds_items_of_every_kind_on_every_level() {
    let directory = directory_to_search("search-names");
    let lines = run_worker(&search_for(
        &directory,
        "doc",
        SearchIn::Names,
        SearchAs::Exact,
    ));
    assert_eq!(
        finds_in(&lines, &directory),
        ["docs (Dir)", "link-to-docs (Other)"]
    );
    // Ten names: seven in the directory, one in the hidden one, two under docs.
    assert_eq!(end_of_search(&lines), (10, 0, 2, false));
    // An expression is matched against the name alone, not the path before it.
    let lines = run_worker(&search_for(
        &directory,
        r"^[A-Za-e].*\.(txt|md)$",
        SearchIn::Names,
        SearchAs::Regex,
    ));
    assert_eq!(
        finds_in(&lines, &directory),
        [
            "a.txt (File)",
            "empty.txt (File)",
            "docs/deep/Error log.txt (File)"
        ]
    );
}

#[test]
fn both_matching_programs_find_the_same() {
    use commander::worker::search::{search_with, Matcher};
    let directory = directory_to_search("search-programs");
    let searches = [
        ("Error", SearchIn::Content, SearchAs::Exact),
        ("E[a-z]+ (twice|log)", SearchIn::Content, SearchAs::Regex),
        ("doc", SearchIn::Names, SearchAs::Exact),
        (r"^[A-Za-e].*\.(txt|md)$", SearchIn::Names, SearchAs::Regex),
        ("nowhere at all", SearchIn::Content, SearchAs::Exact),
    ];
    // The programs this machine has; each is tried, and what they find is compared.
    let matchers: Vec<Matcher> = [Matcher::ripgrep(), Matcher::grep()]
        .into_iter()
        .flatten()
        .collect();
    assert!(
        !matchers.is_empty(),
        "neither ripgrep nor grep is installed"
    );
    for (text, looks_in, reads_as) in searches {
        let mut found_by_each = Vec::new();
        for matcher in &matchers {
            let mut output: Vec<u8> = Vec::new();
            let place = absolute(&directory);
            // How it ended is read from its last line, below.
            let _ = search_with(matcher, &place, text, looks_in, reads_as, &mut output);
            let lines: Vec<Line> = String::from_utf8(output)
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).expect("a line of the protocol"))
                .collect();
            assert!(
                matches!(lines.last(), Some(Line::Searched { engine, .. }) if *engine == matcher.engine),
                "{text}: {lines:?}"
            );
            found_by_each.push(finds_in(&lines, &directory));
        }
        for found in &found_by_each {
            assert_eq!(found, &found_by_each[0], "{text}");
        }
    }
}

#[test]
fn a_byte_order_mark_at_the_start_does_not_move_the_finds() {
    use commander::worker::search::{search_with, Matcher};
    let directory = fresh_directory("search-mark").real();
    fs::write(
        directory.join("marked.txt"),
        "\u{FEFF}with a mark Error here\nsecond Error\n",
    )
    .unwrap();
    // The mark is the first thing the matching program reads. Each find must still be
    // where the program says it is, or the text around it could not be shown.
    for matcher in [Matcher::ripgrep(), Matcher::grep()].into_iter().flatten() {
        let mut output: Vec<u8> = Vec::new();
        let place = absolute(&directory);
        // How it ended is not what is looked at here.
        let _ = search_with(
            &matcher,
            &place,
            "Error",
            SearchIn::Content,
            SearchAs::Exact,
            &mut output,
        );
        let lines: Vec<Line> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).expect("a line of the protocol"))
            .collect();
        assert_eq!(
            finds_in(&lines, &directory),
            [
                "marked.txt:1:\u{FEFF}with a mark |Error| here",
                "marked.txt:2:second |Error|"
            ],
            "{:?}",
            matcher.engine
        );
    }
}

#[test]
fn a_search_that_cannot_be_made_says_why() {
    let directory = directory_to_search("search-refused");
    let nothing = search_for(&directory, "", SearchIn::Names, SearchAs::Exact);
    assert_eq!(
        failure_of(&nothing),
        (FailureKind::Other, "cannot search for nothing".to_string())
    );
    let two_lines = search_for(&directory, "a\nb", SearchIn::Content, SearchAs::Exact);
    assert_eq!(
        failure_of(&two_lines).1,
        "cannot search for a text with a line break in it"
    );
    let missing = search_for(
        &directory.join("missing"),
        "a",
        SearchIn::Content,
        SearchAs::Exact,
    );
    assert_eq!(failure_of(&missing).0, FailureKind::NotFound);
    // The matching program says in its own words what is wrong with an expression.
    let unclosed = search_for(&directory, "a(", SearchIn::Content, SearchAs::Regex);
    let (kind, message) = failure_of(&unclosed);
    assert_eq!(kind, FailureKind::Other);
    assert!(
        message.contains("does not take this regular expression: "),
        "{message}"
    );
}

#[test]
fn a_search_stops_at_the_most_finds_it_gives() {
    use commander::worker::search::MOST_HITS;
    let directory = fresh_directory("search-many").real();
    let mut text = String::new();
    for number in 0..MOST_HITS + 50 {
        text.push_str(&format!("line {number} has it\n"));
    }
    fs::write(directory.join("many.txt"), text).unwrap();
    let lines = run_worker(&search_for(
        &directory,
        "has it",
        SearchIn::Content,
        SearchAs::Exact,
    ));
    let finds = finds_in(&lines, &directory);
    assert_eq!(finds.len() as u64, MOST_HITS);
    assert_eq!(finds[0], "many.txt:1:line 0 |has it|");
    assert_eq!(finds.last().unwrap(), "many.txt:1000:line 999 |has it|");
    let (_, _, hits, cut_short) = end_of_search(&lines);
    assert_eq!((hits, cut_short), (MOST_HITS, true));
}

#[test]
fn a_search_ends_when_nobody_reads_and_leaves_no_matching_program() {
    use std::io::{BufRead, BufReader, Write};
    let mut child = Command::new(env!("CARGO_BIN_EXE_commander"))
        .arg("worker")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // The names of the whole disk are far more than are gone through before the first line.
    let mut input = serde_json::to_vec(&search_for(
        Path::new("/"),
        "a name that no item has, surely \u{1F50D}",
        SearchIn::Names,
        SearchAs::Exact,
    ))
    .unwrap();
    input.push(b'\n');
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(
        matches!(serde_json::from_str(&line), Ok(Line::Progress { .. })),
        "{line}"
    );
    drop(reader);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(5) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("the worker went on searching with nobody reading");
    };
    assert!(!status.success());
}

/// A worker that follows a file, read a line at a time. It is killed when the test is done
/// with it.
struct Following {
    child: std::process::Child,
    /// What the worker writes; `None` once the test has stopped reading.
    reader: Option<std::io::BufReader<std::process::ChildStdout>>,
}

/// What a step of a following tells: what happened to the file, where in the file its bytes
/// start, and the bytes as text.
type News = (Option<FollowChange>, u64, String);

impl Following {
    /// Starts a worker that follows `file`.
    fn start(file: &Path) -> Following {
        use std::io::Write;
        let mut child = Command::new(env!("CARGO_BIN_EXE_commander"))
            .arg("worker")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = serde_json::to_vec(&Operation::Follow {
            file: absolute(file),
        })
        .unwrap();
        input.push(b'\n');
        child.stdin.take().unwrap().write_all(&input).unwrap();
        let reader = Some(std::io::BufReader::new(child.stdout.take().unwrap()));
        Following { child, reader }
    }

    /// The next line the worker writes; `None` when it has ended.
    fn next_line(&mut self) -> Option<Line> {
        use std::io::BufRead;
        let reader = self.reader.as_mut().expect("the test still reads");
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap() == 0 {
            return None;
        }
        Some(serde_json::from_str(&line).unwrap_or_else(|_| panic!("not a line: {line}")))
    }

    /// Closes the end the worker writes to, as when nobody reads any more, and waits for the
    /// worker to end; `None` when it has not ended after five seconds.
    fn stop_reading(&mut self) -> Option<std::process::ExitStatus> {
        self.reader = None;
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            if started.elapsed() > Duration::from_secs(5) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The next step that tells something: one with bytes, or with a change. The steps
    /// before it, which only say that nothing was written, are passed over.
    fn next_news(&mut self) -> News {
        // A step comes five times a second, so this is ten seconds of nothing.
        for _ in 0..50 {
            match self.next_line() {
                Some(Line::Followed {
                    change,
                    offset,
                    data,
                    ..
                }) => {
                    let bytes = decode(data.as_str());
                    if change.is_some() || !bytes.is_empty() {
                        return (change, offset, String::from_utf8(bytes).expect("text"));
                    }
                }
                other => panic!("expected a step of the following, got {other:?}"),
            }
        }
        panic!("the following told nothing");
    }

    /// The `Error` line the following ends with, after any steps, and whether the worker
    /// then ended as one that failed.
    fn end(mut self) -> (FailureKind, String, bool) {
        loop {
            match self.next_line() {
                Some(Line::Followed { .. }) => {}
                Some(Line::Error { kind, error }) => {
                    assert_eq!(self.next_line(), None, "a line after the error");
                    let failed = !self.child.wait().unwrap().success();
                    return (kind, error, failed);
                }
                other => panic!("expected the following to end in an error, got {other:?}"),
            }
        }
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Adds `text` at the end of `file`.
fn append(file: &Path, text: &str) {
    use std::io::Write;
    let mut opened = fs::OpenOptions::new().append(true).open(file).unwrap();
    opened.write_all(text.as_bytes()).unwrap();
}

#[test]
fn a_followed_file_gives_what_it_holds_and_then_what_is_added() {
    let directory = fresh_directory("follow-added");
    let log = directory.join("app.log");
    fs::write(&log, "one\ntwo\n").unwrap();
    let mut following = Following::start(&log);
    assert_eq!(following.next_news(), (None, 0, "one\ntwo\n".to_string()));

    // While nothing is written, a step comes all the same, with the size and no bytes.
    let quiet = following.next_line().unwrap();
    match quiet {
        Line::Followed {
            change: None,
            offset: 8,
            size: 8,
            ref data,
        } => assert_eq!(data.as_str(), ""),
        other => panic!("expected a step with nothing in it, got {other:?}"),
    }

    append(&log, "three\n");
    assert_eq!(following.next_news(), (None, 8, "three\n".to_string()));
    // A line that is written in two halves comes in two halves.
    append(&log, "half a line");
    assert_eq!(following.next_news(), (None, 14, "half a line".to_string()));
    append(&log, ", and its end\n");
    assert_eq!(
        following.next_news(),
        (None, 25, ", and its end\n".to_string())
    );
}

#[test]
fn a_long_file_is_begun_at_a_whole_line_near_its_end() {
    use commander::worker::follow::BEGINS_WITH;
    let directory = fresh_directory("follow-long");
    let log = directory.join("app.log");
    let content: String = (1..=4000)
        .map(|number| format!("line {number} of a log that is long enough\n"))
        .collect();
    assert!(content.len() as u64 > 2 * BEGINS_WITH);
    fs::write(&log, &content).unwrap();
    let mut following = Following::start(&log);
    let (change, offset, text) = following.next_news();
    assert_eq!(change, None);
    assert!(offset > 0);
    // It is the end of the file, at most as much as a file is begun with, from a whole line.
    assert_eq!(text, content[offset as usize..]);
    assert!(text.len() as u64 <= BEGINS_WITH, "{}", text.len());
    assert!(
        text.len() as u64 > BEGINS_WITH - 100,
        "more was left out than the line the cut fell in"
    );
    assert!(text.starts_with("line "), "{}", &text[..40]);
    assert!(text.ends_with("line 4000 of a log that is long enough\n"));
}

#[test]
fn a_followed_file_that_is_emptied_is_begun_again() {
    let directory = fresh_directory("follow-emptied");
    let log = directory.join("app.log");
    fs::write(&log, "a line that is longer than the new one\n").unwrap();
    let mut following = Following::start(&log);
    assert_eq!(following.next_news().0, None);

    fs::write(&log, "new\n").unwrap();
    assert_eq!(
        following.next_news(),
        (Some(FollowChange::Emptied), 0, "new\n".to_string())
    );
    append(&log, "more\n");
    assert_eq!(following.next_news(), (None, 4, "more\n".to_string()));
}

#[test]
fn a_followed_file_that_is_replaced_gives_the_rest_of_the_old_one_and_then_the_new() {
    let directory = fresh_directory("follow-replaced");
    let log = directory.join("app.log");
    fs::write(&log, "old\n").unwrap();
    let mut following = Following::start(&log);
    assert_eq!(following.next_news(), (None, 0, "old\n".to_string()));

    // The last line goes into the old file, and then another file takes its name, in one
    // step of the disk, as when a log is rotated.
    let new = directory.join("app.log.new");
    fs::write(&new, "fresh\n").unwrap();
    append(&log, "last of the old\n");
    fs::rename(&new, &log).unwrap();
    assert_eq!(
        following.next_news(),
        (None, 4, "last of the old\n".to_string())
    );
    assert_eq!(
        following.next_news(),
        (Some(FollowChange::Replaced), 0, "fresh\n".to_string())
    );
    append(&log, "more\n");
    assert_eq!(following.next_news(), (None, 6, "more\n".to_string()));
}

#[test]
fn a_followed_file_that_is_gone_is_read_on_until_it_is_back() {
    let directory = fresh_directory("follow-gone");
    let log = directory.join("app.log");
    fs::write(&log, "one\n").unwrap();
    let mut following = Following::start(&log);
    assert_eq!(following.next_news(), (None, 0, "one\n".to_string()));

    // The file loses its name, as when a log is renamed, and is still written to.
    let renamed = directory.join("app.log.1");
    fs::rename(&log, &renamed).unwrap();
    assert_eq!(
        following.next_news(),
        (Some(FollowChange::Gone), 4, String::new())
    );
    append(&renamed, "written without the name\n");
    assert_eq!(
        following.next_news(),
        (None, 4, "written without the name\n".to_string())
    );

    // It gets its name back, and is read on from where the reading stood.
    fs::rename(&renamed, &log).unwrap();
    assert_eq!(
        following.next_news(),
        (Some(FollowChange::Back), 29, String::new())
    );
    append(&log, "and with it\n");
    assert_eq!(
        following.next_news(),
        (None, 29, "and with it\n".to_string())
    );

    // Gone again, and this time another file comes under the name.
    fs::remove_file(&log).unwrap();
    assert_eq!(following.next_news().0, Some(FollowChange::Gone));
    fs::write(&log, "another file\n").unwrap();
    assert_eq!(
        following.next_news(),
        (
            Some(FollowChange::Replaced),
            0,
            "another file\n".to_string()
        )
    );
}

#[test]
fn a_following_ends_when_the_name_is_no_file_any_more() {
    let directory = fresh_directory("follow-no-file").real();
    let log = directory.join("app.log");
    fs::write(&log, "one\n").unwrap();
    let mut following = Following::start(&log);
    assert_eq!(following.next_news(), (None, 0, "one\n".to_string()));

    fs::remove_file(&log).unwrap();
    fs::create_dir(&log).unwrap();
    let (kind, error, failed) = following.end();
    assert_eq!(kind, FailureKind::NotARegularFile);
    assert_eq!(
        error,
        format!("not a regular file: {}", log.to_str().unwrap())
    );
    assert!(failed);
}

#[test]
fn only_a_regular_file_that_is_there_is_followed() {
    let directory = fresh_directory("follow-refused").real();
    let (kind, error) = failure_of(&Operation::Follow {
        file: absolute(&directory),
    });
    assert_eq!(kind, FailureKind::NotARegularFile);
    assert_eq!(
        error,
        format!("not a regular file: {}", directory.to_str().unwrap())
    );

    let missing = directory.join("missing.log");
    let (kind, error) = failure_of(&Operation::Follow {
        file: absolute(&missing),
    });
    assert_eq!(kind, FailureKind::NotFound);
    assert!(
        error.starts_with(&format!("cannot read {}", missing.to_str().unwrap())),
        "{error}"
    );
}

#[test]
fn a_following_ends_when_nobody_reads() {
    let directory = fresh_directory("follow-nobody-reads");
    let log = directory.join("app.log");
    fs::write(&log, "one\n").unwrap();
    let mut following = Following::start(&log);
    assert_eq!(following.next_news(), (None, 0, "one\n".to_string()));

    // The worker's next step does not go out, and that ends it.
    let status = following
        .stop_reading()
        .expect("the worker went on following with nobody reading");
    assert!(!status.success());
}

/// Reads `file` to be edited: its text and the version it is; fails the test on anything else.
fn text_to_edit(file: &Path) -> (String, FileVersion) {
    let lines = run_worker(&Operation::ReadText {
        file: absolute(file),
    });
    assert_eq!(lines.len(), 1);
    match lines.into_iter().next().unwrap() {
        Line::Text { text, version, .. } => (text, version),
        other => panic!("expected a text, got {other:?}"),
    }
}

/// Saves `text` to `file`, which must be the version `expected` when there is one: the one
/// line the worker answers with.
fn save_line(file: &Path, text: &str, expected: Option<FileVersion>) -> Line {
    let lines = run_worker(&Operation::Save {
        file: absolute(file),
        text: text.to_string(),
        expected,
    });
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

/// Saves `text` to `file`: the version the file is then and how it was written; fails the
/// test when it was not saved.
fn saved(file: &Path, text: &str, expected: Option<FileVersion>) -> (FileVersion, Written) {
    match save_line(file, text, expected) {
        Line::Saved {
            path,
            version,
            written,
        } => {
            assert_eq!(path.as_path(), file);
            (version, written)
        }
        other => panic!("expected a save, got {other:?}"),
    }
}

/// The error a save of `text` to `file` is refused with; fails the test when it was saved.
fn save_failure(file: &Path, text: &str, expected: Option<FileVersion>) -> (FailureKind, String) {
    match save_line(file, text, expected) {
        Line::Error { kind, error } => (kind, error),
        other => panic!("expected an error, got {other:?}"),
    }
}

/// The names of the items in `directory`, in name order.
fn names_in(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_is_read_to_be_edited_with_the_version_it_is() {
    let directory = fresh_directory("edit-read");
    let file = directory.join("notes.txt");
    fs::write(&file, "one\r\ntwo \u{e9}\n").unwrap();

    // The text is the file's, byte for byte, line endings included.
    let (text, version) = text_to_edit(&file);
    assert_eq!(text, "one\r\ntwo \u{e9}\n");
    let metadata = fs::metadata(&file).unwrap();
    assert_eq!(version.size, 12);
    assert_eq!(version.modified_seconds, metadata.mtime());
    assert_eq!(version.modified_nanoseconds, metadata.mtime_nsec());

    // An empty file is a text too.
    let empty = directory.join("empty.txt");
    fs::write(&empty, "").unwrap();
    assert_eq!(text_to_edit(&empty).0, "");

    // A file of exactly the most bytes is read.
    let largest = directory.join("largest.txt");
    fs::write(&largest, vec![b'a'; MAX_EDITED as usize]).unwrap();
    assert_eq!(text_to_edit(&largest).0.len() as u64, MAX_EDITED);
}

#[test]
fn what_cannot_be_edited_is_not_read_to_be_edited() {
    let directory = fresh_directory("edit-refused");
    let read = |file: &Path| {
        failure_of(&Operation::ReadText {
            file: absolute(file),
        })
    };

    // Bytes that are no UTF-8, and a text with a zero byte in it.
    for (name, bytes) in [
        ("latin.txt", &b"caf\xe9\n"[..]),
        ("zero.txt", &b"a\0b\n"[..]),
    ] {
        let file = directory.join(name);
        fs::write(&file, bytes).unwrap();
        let (kind, error) = read(&file);
        assert_eq!(kind, FailureKind::Other);
        assert!(
            error.ends_with("is not text in UTF-8, so it is not edited here; hex shows its bytes"),
            "{error}"
        );
    }

    // One byte more than is edited.
    let large = directory.join("large.txt");
    fs::write(&large, vec![b'a'; MAX_EDITED as usize + 1]).unwrap();
    let (kind, error) = read(&large);
    assert_eq!(kind, FailureKind::Other);
    assert!(error.contains("2097153"), "{error}");

    // A directory, and a file that is not there.
    assert_eq!(read(&directory).0, FailureKind::NotARegularFile);
    assert_eq!(
        read(&directory.join("missing.txt")).0,
        FailureKind::NotFound
    );

    // A file that may be read but not written is not offered for editing.
    let locked = directory.join("locked.txt");
    fs::write(&locked, "no changes\n").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o444)).unwrap();
    let (kind, error) = read(&locked);
    assert_eq!(kind, FailureKind::PermissionDenied);
    assert!(error.starts_with("cannot write "), "{error}");
}

#[test]
fn a_save_puts_a_new_file_in_the_place_of_the_old_one() {
    let directory = fresh_directory("edit-save");
    let file = directory.join("settings.conf");
    fs::write(&file, "port = 8080\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let before = fs::metadata(&file).unwrap();
    let (_, opened_as) = text_to_edit(&file);

    let (version, written) = saved(
        &file,
        "port = 9090\nhost = files.example\n",
        Some(opened_as),
    );
    assert_eq!(written, Written::SwappedIn);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "port = 9090\nhost = files.example\n"
    );
    // It is another file under the same name, with the permissions of the old one, and
    // nothing is left beside it.
    let after = fs::metadata(&file).unwrap();
    assert_ne!(after.ino(), before.ino());
    assert_eq!(after.mode(), before.mode());
    assert_eq!(names_in(&directory), ["settings.conf"]);
    // The version that is answered is the file's, so the next save goes through with it.
    assert_eq!(version.size, after.len());
    assert_eq!(version.modified_seconds, after.mtime());
    assert_eq!(version.modified_nanoseconds, after.mtime_nsec());
    let (_, written) = saved(&file, "", Some(version));
    assert_eq!(written, Written::SwappedIn);
    assert_eq!(fs::read_to_string(&file).unwrap(), "");
}

#[test]
fn a_save_is_refused_when_the_file_is_another_version_than_expected() {
    let directory = fresh_directory("edit-changed");
    let file = directory.join("notes.txt");
    fs::write(&file, "as it was opened\n").unwrap();
    let (_, opened_as) = text_to_edit(&file);

    // Another program writes the file: it is longer now.
    fs::write(&file, "written by another program\n").unwrap();
    let (kind, error) = save_failure(&file, "mine\n", Some(opened_as));
    assert_eq!(kind, FailureKind::ChangedMeanwhile);
    assert!(
        error.ends_with("notes.txt is not saved: it was changed on the disk after it was opened"),
        "{error}"
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "written by another program\n"
    );
    assert_eq!(names_in(&directory), ["notes.txt"]);

    // Without a version, whatever is there is written over.
    saved(&file, "mine\n", None);
    assert_eq!(fs::read_to_string(&file).unwrap(), "mine\n");

    // A file that is gone is not made again for a save that expects a version of it.
    fs::remove_file(&file).unwrap();
    let (kind, error) = save_failure(&file, "mine\n", Some(opened_as));
    assert_eq!(kind, FailureKind::ChangedMeanwhile);
    assert!(
        error.ends_with("notes.txt is not saved: it is not there any more"),
        "{error}"
    );
    assert!(!file.exists());

    // Without a version it is made.
    let (_, written) = saved(&file, "mine again\n", None);
    assert_eq!(written, Written::InPlace);
    assert_eq!(fs::read_to_string(&file).unwrap(), "mine again\n");
}

#[test]
fn a_file_with_a_second_name_or_behind_a_link_is_written_into() {
    let directory = fresh_directory("edit-in-place");
    let file = directory.join("first-name.txt");
    fs::write(&file, "a long text that is there before\n").unwrap();
    let inode = fs::metadata(&file).unwrap().ino();

    // A second name for the same file: a swap would leave it with the old text.
    let second = directory.join("second-name.txt");
    fs::hard_link(&file, &second).unwrap();
    let (version, written) = saved(&file, "short\n", None);
    assert_eq!(written, Written::InPlace);
    assert_eq!(fs::read_to_string(&second).unwrap(), "short\n");
    assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
    assert_eq!(version.size, 6);

    // A link to the file: the link stays a link, and the file it points at has the text.
    let link = directory.join("link.txt");
    symlink(&file, &link).unwrap();
    let (_, written) = saved(&link, "through the link\n", None);
    assert_eq!(written, Written::InPlace);
    assert!(fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_to_string(&file).unwrap(), "through the link\n");
    assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
}

#[test]
fn a_file_in_a_directory_that_may_not_be_changed_is_written_into() {
    let directory = fresh_directory("edit-locked-directory");
    let folder = directory.join("folder");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("notes.txt");
    fs::write(&file, "before\n").unwrap();
    let inode = fs::metadata(&file).unwrap().ino();
    // No new file can be made beside it, but the file itself may be written to.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

    let line = save_line(&file, "after\n", None);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    match line {
        Line::Saved { written, .. } => assert_eq!(written, Written::InPlace),
        other => panic!("expected a save, got {other:?}"),
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), "after\n");
    assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
    assert_eq!(names_in(&folder), ["notes.txt"]);
}

#[test]
fn what_could_not_be_opened_for_editing_again_is_not_saved() {
    let directory = fresh_directory("edit-save-refused");
    let file = directory.join("notes.txt");
    fs::write(&file, "before\n").unwrap();

    // A text with a zero byte, and one byte more than is edited.
    let (kind, error) = save_failure(&file, "a\0b", None);
    assert_eq!(kind, FailureKind::Other);
    assert!(
        error.ends_with("has a zero byte in it, and is not saved"),
        "{error}"
    );
    let too_long = "a".repeat(MAX_EDITED as usize + 1);
    let (kind, error) = save_failure(&file, &too_long, None);
    assert_eq!(kind, FailureKind::Other);
    assert!(error.contains("2097153"), "{error}");

    // A directory is no file to save to, and a file that may not be written to stays.
    assert_eq!(
        save_failure(&directory, "text", None).0,
        FailureKind::NotARegularFile
    );
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    assert_eq!(
        save_failure(&file, "text", None).0,
        FailureKind::PermissionDenied
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "before\n");
    assert_eq!(names_in(&directory), ["notes.txt"]);
}

/// A file with an access control list is written into: a new file in its place would not
/// have the list.
#[cfg(target_os = "macos")]
#[test]
fn macos_writes_into_a_file_that_has_an_access_control_list() {
    let directory = fresh_directory("edit-acl");
    let file = directory.join("shared.txt");
    fs::write(&file, "before\n").unwrap();
    let file_text = file.to_str().unwrap();
    assert!(ran("/bin/chmod", &["+a", "everyone allow read", file_text]));
    let inode = fs::metadata(&file).unwrap().ino();

    let (_, written) = saved(&file, "after\n", None);
    assert_eq!(written, Written::InPlace);
    assert_eq!(fs::read_to_string(&file).unwrap(), "after\n");
    assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
    let listed = Command::new("/bin/ls")
        .args(["-le", file_text])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&listed.stdout).contains("everyone allow read"));
}

/// The version of `file` that a part read from it says it is.
fn version_of_a_part(file: &Path) -> FileVersion {
    let lines = run_worker(&Operation::ReadPart {
        file: absolute(file),
        offset: 0,
    });
    match lines.into_iter().next().unwrap() {
        Line::FilePart { version, .. } => version,
        other => panic!("expected a file part, got {other:?}"),
    }
}

/// Writes `changes`, each a place and its bytes, over the bytes of `file`: the one line the
/// worker answers with.
fn patch_line(file: &Path, changes: &[(u64, &[u8])], expected: Option<FileVersion>) -> Line {
    let changes = changes
        .iter()
        .map(|(offset, bytes)| BytesAt {
            offset: *offset,
            bytes: bytes.to_vec(),
        })
        .collect();
    let lines = run_worker(&Operation::Patch {
        file: absolute(file),
        changes,
        expected,
    });
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

/// The error a patch is refused with; fails the test when it was written.
fn patch_failure(
    file: &Path,
    changes: &[(u64, &[u8])],
    expected: Option<FileVersion>,
) -> (FailureKind, String) {
    match patch_line(file, changes, expected) {
        Line::Error { kind, error } => (kind, error),
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn a_part_says_which_version_of_the_file_it_was_read_from() {
    let directory = fresh_directory("part-version");
    let file = directory.join("data.bin");
    fs::write(&file, b"0123456789").unwrap();
    let metadata = fs::metadata(&file).unwrap();
    let version = version_of_a_part(&file);
    assert_eq!(version.size, 10);
    assert_eq!(version.modified_seconds, metadata.mtime());
    assert_eq!(version.modified_nanoseconds, metadata.mtime_nsec());
}

#[test]
fn bytes_are_written_over_bytes_of_a_file_where_they_are() {
    let directory = fresh_directory("patch");
    let file = directory.join("data.bin");
    fs::write(&file, b"0123456789abcdef").unwrap();
    // A second name for the file: the file stays the same file, so it reads the change too.
    let second = directory.join("second-name.bin");
    fs::hard_link(&file, &second).unwrap();
    let inode = fs::metadata(&file).unwrap().ino();
    let opened_as = version_of_a_part(&file);

    let line = patch_line(&file, &[(2, b"XY"), (15, &[0xff])], Some(opened_as));
    let version = match line {
        Line::Saved {
            path,
            version,
            written,
        } => {
            assert_eq!(path.as_path(), file);
            assert_eq!(written, Written::InPlace);
            version
        }
        other => panic!("expected a save, got {other:?}"),
    };
    assert_eq!(fs::read(&file).unwrap(), b"01XY456789abcde\xff");
    assert_eq!(fs::read(&second).unwrap(), b"01XY456789abcde\xff");
    assert_eq!(fs::metadata(&file).unwrap().ino(), inode);
    assert_eq!(names_in(&directory), ["data.bin", "second-name.bin"]);
    // The version that is answered is the file's, and the one a part says next.
    assert_eq!(version, version_of_a_part(&file));
    assert_eq!(version.size, 16);

    // Through a link, the file it points at is written to.
    let link = directory.join("link.bin");
    symlink(&file, &link).unwrap();
    assert!(matches!(
        patch_line(&link, &[(0, b"Z")], None),
        Line::Saved { .. }
    ));
    assert_eq!(fs::read(&file).unwrap(), b"Z1XY456789abcde\xff");
    assert!(fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
}

#[test]
fn a_patch_that_cannot_be_written_whole_writes_nothing() {
    let directory = fresh_directory("patch-refused");
    let file = directory.join("data.bin");
    fs::write(&file, b"0123456789").unwrap();
    let opened_as = version_of_a_part(&file);
    let untouched = |file: &Path| assert_eq!(fs::read(file).unwrap(), b"0123456789");

    // A change that reaches past the end: the file is never made longer, and the change
    // before it is not written either.
    let (kind, error) = patch_failure(&file, &[(0, b"A"), (9, b"BC")], Some(opened_as));
    assert_eq!(kind, FailureKind::Other);
    assert!(
        error.ends_with("2 bytes at 9 are not inside the file, which holds 10 bytes"),
        "{error}"
    );
    untouched(&file);
    let (kind, _) = patch_failure(&file, &[(u64::MAX, b"A")], None);
    assert_eq!(kind, FailureKind::Other);
    untouched(&file);

    // No changes at all, and changes of no bytes.
    for changes in [&[][..], &[(3, &b""[..])][..]] {
        let (kind, error) = patch_failure(&file, changes, None);
        assert_eq!(kind, FailureKind::Other);
        assert!(
            error.ends_with("is not saved: there are no changed bytes"),
            "{error}"
        );
    }

    // What is no file to write to.
    assert_eq!(
        patch_failure(&directory, &[(0, b"A")], None).0,
        FailureKind::NotARegularFile
    );
    let missing = directory.join("missing.bin");
    assert_eq!(
        patch_failure(&missing, &[(0, b"A")], None).0,
        FailureKind::NotFound
    );
    let (kind, error) = patch_failure(&missing, &[(0, b"A")], Some(opened_as));
    assert_eq!(kind, FailureKind::ChangedMeanwhile);
    assert!(
        error.ends_with("is not saved: it is not there any more"),
        "{error}"
    );
    assert!(!missing.exists());

    // A file that may not be written to.
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    assert_eq!(
        patch_failure(&file, &[(0, b"A")], None).0,
        FailureKind::PermissionDenied
    );
    untouched(&file);
}

#[test]
fn a_patch_is_refused_when_the_file_is_another_version_than_expected() {
    let directory = fresh_directory("patch-changed");
    let file = directory.join("data.bin");
    fs::write(&file, b"0123456789").unwrap();
    let opened_as = version_of_a_part(&file);

    // Another program writes the file: it is longer now.
    fs::write(&file, b"0123456789 and more").unwrap();
    let (kind, error) = patch_failure(&file, &[(0, b"A")], Some(opened_as));
    assert_eq!(kind, FailureKind::ChangedMeanwhile);
    assert!(
        error.ends_with("data.bin is not saved: it was changed on the disk after it was opened"),
        "{error}"
    );
    assert_eq!(fs::read(&file).unwrap(), b"0123456789 and more");

    // Without a version the bytes are written whatever version is there.
    assert!(matches!(
        patch_line(&file, &[(0, b"A")], None),
        Line::Saved { .. }
    ));
    assert_eq!(fs::read(&file).unwrap(), b"A123456789 and more");
}

/// What `Receive` answers for a new file called `name` in `directory` that is told to have
/// `length` bytes, when `content` is what comes after the operation's line.
fn received(directory: &Path, name: &str, length: u64, content: &[u8]) -> Line {
    let operation = Operation::Receive {
        directory: absolute(directory),
        name: name.to_string(),
        length,
    };
    let mut input = serde_json::to_vec(&operation).expect("serialize the operation");
    input.push(b'\n');
    input.extend_from_slice(content);
    let (lines, _) = run_worker_with_input(&input);
    assert_eq!(lines.len(), 1);
    lines.into_iter().next().unwrap()
}

/// The text of a refusal of `Receive`.
fn refusal_of(line: Line) -> String {
    match line {
        Line::Error {
            kind: FailureKind::Other,
            error,
        } => error,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn an_uploaded_file_is_made_with_the_bytes_that_came() {
    let directory = fresh_directory("receive").real();
    // More than one piece, and every value a byte can have.
    let content: Vec<u8> = (0..700_000u32).map(|index| (index % 256) as u8).collect();

    match received(&directory, "my photo.jpg", content.len() as u64, &content) {
        Line::Received { path } => assert_eq!(path.as_path(), directory.join("my photo.jpg")),
        other => panic!("not received: {other:?}"),
    }
    assert_eq!(fs::read(directory.join("my photo.jpg")).unwrap(), content);
    assert_eq!(listed_names(&directory), ["my photo.jpg"]);

    // A file without content is a file too.
    assert!(matches!(
        received(&directory, "empty.txt", 0, b""),
        Line::Received { .. }
    ));
    assert_eq!(fs::read(directory.join("empty.txt")).unwrap(), b"");
}

#[test]
fn an_upload_never_takes_the_place_of_an_item() {
    let directory = fresh_directory("receive-taken").real();
    fs::write(directory.join("notes.txt"), "mine\n").unwrap();
    fs::create_dir(directory.join("drafts")).unwrap();
    symlink("nowhere", directory.join("link")).unwrap();

    for name in ["notes.txt", "drafts", "link"] {
        let error = refusal_of(received(&directory, name, 6, b"yours\n"));
        assert!(
            error.starts_with(&format!("there is already an item called {name} in ")),
            "{error}"
        );
    }
    assert_eq!(fs::read(directory.join("notes.txt")).unwrap(), b"mine\n");
    assert_eq!(listed_names(&directory), ["drafts", "link", "notes.txt"]);

    // An unfinished file of that name is in the way too, and stays as it is.
    fs::write(directory.join("report.pdf.partial"), "half").unwrap();
    let error = refusal_of(received(&directory, "report.pdf", 6, b"yours\n"));
    assert!(
        error.starts_with("an unfinished upload or copy is in the way, delete it first: "),
        "{error}"
    );
    assert_eq!(
        fs::read(directory.join("report.pdf.partial")).unwrap(),
        b"half"
    );
    assert!(!directory.join("report.pdf").exists());
}

#[test]
fn an_upload_that_breaks_off_leaves_nothing() {
    let directory = fresh_directory("receive-short").real();

    let error = refusal_of(received(&directory, "video.mov", 1000, b"only this much"));
    assert_eq!(
        error,
        "the upload of video.mov broke off: 14 of its 1000 bytes came, and nothing of it is kept"
    );
    assert_eq!(listed_names(&directory), Vec::<String>::new());
}

#[test]
fn an_upload_takes_only_its_own_bytes_and_one_name() {
    let directory = fresh_directory("receive-names").real();

    // What comes after the length is not the file's.
    assert!(matches!(
        received(&directory, "short.txt", 5, b"hello and more"),
        Line::Received { .. }
    ));
    assert_eq!(fs::read(directory.join("short.txt")).unwrap(), b"hello");

    for name in ["", ".", "..", "a/b", "../escaped.txt"] {
        let error = refusal_of(received(&directory, name, 2, b"hi"));
        assert!(
            error.starts_with("not a name an item can have: "),
            "{name:?}: {error}"
        );
    }
    assert_eq!(listed_names(&directory), ["short.txt"]);

    // A directory that is not there.
    let line = received(&directory.join("missing"), "a.txt", 2, b"hi");
    assert!(
        matches!(
            line,
            Line::Error {
                kind: FailureKind::NotFound,
                ..
            }
        ),
        "{line:?}"
    );
}

/// Whether `program` can be started on this machine.
fn is_installed(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// The endings of the archives these tests make: those `tar` and `gzip` make, and `zip`
/// where `zip` and `unzip` are installed.
fn endings_to_try() -> Vec<&'static str> {
    let mut endings = vec!["tgz", "tar.gz", "tar", "TGZ"];
    if is_installed("zip") && is_installed("unzip") {
        endings.push("zip");
    }
    endings
}

/// The lines of `Extract` for the archive called `name` in `directory`, unpacked as
/// `new_name`.
fn extract_lines(directory: &Path, name: &str, new_name: &str) -> Vec<Line> {
    run_worker(&Operation::Extract {
        directory: absolute(directory),
        name: name.to_string(),
        new_name: new_name.to_string(),
    })
}

/// The operation that packs the items called `names` in `directory` into `new_name`.
fn compress_of(directory: &Path, names: &[&str], new_name: &str) -> Operation {
    Operation::Compress {
        directory: absolute(directory),
        names: names.iter().map(|name| name.to_string()).collect(),
        new_name: new_name.to_string(),
    }
}

/// The last line of `Compress` for those items.
fn compressed(directory: &Path, names: &[&str], new_name: &str) -> Line {
    let lines = run_worker(&compress_of(directory, names, new_name));
    lines.into_iter().last().expect("a last line")
}

/// Fails the test unless `line` says that the archive at `expected` was made.
fn assert_compressed(line: &Line, expected: &Path) {
    match line {
        Line::Compressed { path, bytes } => {
            assert_eq!(path.as_path(), expected);
            let on_disk = fs::metadata(expected).expect("the archive").len();
            assert_eq!(*bytes, on_disk);
        }
        other => panic!("not compressed: {other:?}"),
    }
}

/// Fails the test unless the last of `lines` says that the archive was unpacked as `expected`.
fn assert_extracted(lines: &[Line], expected: &Path) {
    match lines.last() {
        Some(Line::Extracted { path }) => assert_eq!(path.as_path(), expected),
        other => panic!("not extracted: {other:?}"),
    }
}

/// Puts items to pack into `directory`: a directory with a file and a directory with a file
/// in it, a file, and a link.
fn items_to_pack(directory: &Path) {
    fs::create_dir_all(directory.join("docs/deep")).expect("make directories");
    fs::write(directory.join("docs/a.txt"), "first").expect("write a file");
    fs::write(directory.join("docs/deep/b.txt"), "second").expect("write a file");
    fs::write(directory.join("notes.txt"), "some notes").expect("write a file");
    symlink("docs/a.txt", directory.join("link")).expect("make a link");
}

#[test]
fn items_are_packed_into_an_archive_and_unpacked_again() {
    for ending in endings_to_try() {
        let directory = fresh_directory(&format!("archive-{ending}")).real();
        items_to_pack(&directory);
        let archive = format!("all.{ending}");
        let packing = run_worker(&compress_of(
            &directory,
            &["docs", "notes.txt", "link"],
            &archive,
        ));
        // It counts first: the items with everything under them, and the bytes of the
        // three files among them.
        match &packing[0] {
            Line::Total { items, bytes } => assert_eq!((*items, *bytes), (6, 21), "{ending}"),
            other => panic!("{ending}: no total first: {other:?}"),
        }
        assert_compressed(packing.last().unwrap(), &directory.join(&archive));

        let lines = extract_lines(&directory, &archive, "out");
        assert_extracted(&lines, &directory.join("out"));
        // It says first how much there is. For a zip file that is its items and the bytes
        // they have when they are unpacked, where a link has as many as the path it holds;
        // for the others it is the bytes of the archive.
        let archive_bytes = fs::metadata(directory.join(&archive)).unwrap().len();
        match &lines[0] {
            Line::Total { items, bytes } if ending == "zip" => {
                assert_eq!((*items, *bytes), (6, 31));
            }
            Line::Total { items, bytes } => assert_eq!((*items, *bytes), (1, archive_bytes)),
            other => panic!("{ending}: no total first: {other:?}"),
        }
        let out = directory.join("out");
        assert_eq!(fs::read_to_string(out.join("docs/a.txt")).unwrap(), "first");
        assert_eq!(
            fs::read_to_string(out.join("docs/deep/b.txt")).unwrap(),
            "second"
        );
        assert_eq!(
            fs::read_to_string(out.join("notes.txt")).unwrap(),
            "some notes"
        );
        // A link is packed as a link, and comes out as one.
        assert_eq!(
            fs::read_link(out.join("link")).expect("a link"),
            Path::new("docs/a.txt"),
            "{ending}"
        );
        // Nothing unfinished is left, and the items are where they were.
        assert_eq!(
            names_in(&directory),
            [archive.as_str(), "docs", "link", "notes.txt", "out"],
            "{ending}"
        );
    }
}

/// Fails the test unless `lines` begin with how much there is, and each line after it that
/// says how far the work is says no less than the one before it and no more than there is.
/// Returns the bytes there are.
fn assert_progress_within_the_total(lines: &[Line], what: &str) -> u64 {
    let Some(Line::Total { bytes: total, .. }) = lines.first() else {
        panic!("{what}: no total first: {:?}", lines.first());
    };
    let mut before = 0;
    for line in lines {
        if let Line::Progress { bytes, .. } = line {
            assert!(
                before <= *bytes && bytes <= total,
                "{what}: {bytes} after {before}, of {total}"
            );
            before = *bytes;
        }
    }
    *total
}

#[test]
fn a_packing_and_an_unpacking_never_say_more_than_there_is() {
    // Bytes that cannot be made smaller, enough of them for the work to take a moment.
    let mut state = 1u32;
    let noise: Vec<u8> = (0..24 * 1024 * 1024)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    let size = noise.len() as u64;
    for ending in endings_to_try() {
        let directory = fresh_directory(&format!("archive-progress-{ending}")).real();
        fs::create_dir(directory.join("large")).unwrap();
        fs::write(directory.join("large/noise.bin"), &noise).unwrap();
        fs::write(directory.join("large/small.txt"), "small").unwrap();
        let archive = format!("large.{ending}");

        let packing = run_worker(&compress_of(&directory, &["large"], &archive));
        assert_compressed(packing.last().unwrap(), &directory.join(&archive));
        let to_pack = assert_progress_within_the_total(&packing, &format!("packing {ending}"));
        assert_eq!(to_pack, size + 5, "{ending}");

        let unpacking = extract_lines(&directory, &archive, "out");
        assert_extracted(&unpacking, &directory.join("out"));
        let to_unpack =
            assert_progress_within_the_total(&unpacking, &format!("unpacking {ending}"));
        // A zip file is counted in the bytes that come out of it, the others in their own.
        let archive_bytes = fs::metadata(directory.join(&archive)).unwrap().len();
        let expected = if ending == "zip" {
            size + 5
        } else {
            archive_bytes
        };
        assert_eq!(to_unpack, expected, "{ending}");
        assert_eq!(fs::read(directory.join("out/noise.bin")).unwrap(), noise);
    }

    // A `.gz` file holds one file, whose bytes are counted as they are read.
    if is_installed("gzip") {
        let directory = fresh_directory("archive-progress-gz").real();
        fs::write(directory.join("noise.bin"), &noise).unwrap();
        let packing = run_worker(&compress_of(&directory, &["noise.bin"], "noise.bin.gz"));
        assert_compressed(packing.last().unwrap(), &directory.join("noise.bin.gz"));
        assert_eq!(
            assert_progress_within_the_total(&packing, "packing gz"),
            size
        );
        let unpacking = extract_lines(&directory, "noise.bin.gz", "back.bin");
        assert_extracted(&unpacking, &directory.join("back.bin"));
        assert_eq!(fs::read(directory.join("back.bin")).unwrap(), noise);
    }
}

#[test]
fn an_archive_that_holds_one_directory_is_unpacked_as_that_directory() {
    for ending in endings_to_try() {
        let directory = fresh_directory(&format!("archive-one-directory-{ending}")).real();
        items_to_pack(&directory);
        let of_directory = format!("docs.{ending}");
        assert_compressed(
            &compressed(&directory, &["docs"], &of_directory),
            &directory.join(&of_directory),
        );
        let lines = extract_lines(&directory, &of_directory, "unpacked");
        assert_extracted(&lines, &directory.join("unpacked"));
        // What was in `docs` is in `unpacked`, not in `unpacked/docs`.
        assert_eq!(names_in(&directory.join("unpacked")), ["a.txt", "deep"]);
        assert!(!directory.join("unpacked.partial").exists(), "{ending}");

        // An archive that holds one file is unpacked into a directory, as one that holds
        // several items is.
        let of_file = format!("one.{ending}");
        assert_compressed(
            &compressed(&directory, &["notes.txt"], &of_file),
            &directory.join(&of_file),
        );
        let lines = extract_lines(&directory, &of_file, "one");
        assert_extracted(&lines, &directory.join("one"));
        assert_eq!(names_in(&directory.join("one")), ["notes.txt"]);
    }
}

#[test]
fn a_gz_file_holds_one_file() {
    let directory = fresh_directory("archive-gz").real();
    items_to_pack(&directory);
    fs::write(directory.join("more.txt"), "more").expect("write a file");
    assert_compressed(
        &compressed(&directory, &["notes.txt"], "notes.txt.gz"),
        &directory.join("notes.txt.gz"),
    );
    // What it holds is unpacked as a file.
    let lines = extract_lines(&directory, "notes.txt.gz", "again.txt");
    assert_extracted(&lines, &directory.join("again.txt"));
    assert_eq!(
        fs::read_to_string(directory.join("again.txt")).unwrap(),
        "some notes"
    );
    // A directory, a link and two files are not one file.
    for names in [&["docs"][..], &["link"], &["notes.txt", "more.txt"]] {
        let (kind, error) = failure_of(&compress_of(&directory, names, "several.gz"));
        assert_eq!(kind, FailureKind::Other);
        assert!(error.starts_with("a .gz file holds one file"), "{error}");
    }
    assert!(!names_in(&directory)
        .iter()
        .any(|name| name.starts_with("several")));
}

#[test]
fn nothing_is_unpacked_or_packed_over_an_item() {
    let directory = fresh_directory("archive-taken").real();
    items_to_pack(&directory);
    assert_compressed(
        &compressed(&directory, &["docs"], "docs.tgz"),
        &directory.join("docs.tgz"),
    );
    let extract = |name: &str, new_name: &str| Operation::Extract {
        directory: absolute(&directory),
        name: name.to_string(),
        new_name: new_name.to_string(),
    };

    // A name that an item has.
    let (_, error) = failure_of(&extract("docs.tgz", "docs"));
    assert!(
        error.starts_with("there is already an item called docs in "),
        "{error}"
    );
    let (_, error) = failure_of(&compress_of(&directory, &["notes.txt"], "docs.tgz"));
    assert!(
        error.starts_with("there is already an item called docs.tgz in "),
        "{error}"
    );
    // Something unfinished under the name: it is not written over, and not removed.
    fs::write(directory.join("out.partial"), "kept").expect("write a file");
    let (_, error) = failure_of(&extract("docs.tgz", "out"));
    assert!(
        error.starts_with("an unfinished unpacking or copy is in the way"),
        "{error}"
    );
    fs::write(directory.join("new.tar.partial"), "kept").expect("write a file");
    let (_, error) = failure_of(&compress_of(&directory, &["notes.txt"], "new.tar"));
    assert!(
        error.starts_with("an unfinished archive or copy is in the way"),
        "{error}"
    );
    for unfinished in ["out.partial", "new.tar.partial"] {
        assert_eq!(
            fs::read_to_string(directory.join(unfinished)).unwrap(),
            "kept"
        );
    }

    // What is no archive, no name of an archive, no name at all, or not there.
    let (_, error) = failure_of(&extract("notes.txt", "x"));
    assert!(
        error.contains("is not an archive the Commander unpacks"),
        "{error}"
    );
    fs::create_dir(directory.join("directory.zip")).expect("make a directory");
    let (kind, error) = failure_of(&extract("directory.zip", "x"));
    assert_eq!(kind, FailureKind::NotARegularFile, "{error}");
    let (kind, _) = failure_of(&extract("gone.zip", "x"));
    assert_eq!(kind, FailureKind::NotFound);
    let (_, error) = failure_of(&compress_of(&directory, &["notes.txt"], "x.rar"));
    assert!(
        error.starts_with("the name of an archive ends in "),
        "{error}"
    );
    for (names, new_name) in [
        (&["../notes.txt"][..], "x.zip"),
        (&["notes.txt"], "a/x.zip"),
    ] {
        let (_, error) = failure_of(&compress_of(&directory, names, new_name));
        assert!(error.starts_with("not a name an item can have"), "{error}");
    }
    let (kind, _) = failure_of(&compress_of(&directory, &["gone.txt"], "x.tar"));
    assert_eq!(kind, FailureKind::NotFound);
    let (_, error) = failure_of(&compress_of(&directory, &[], "x.tar"));
    assert_eq!(error, "there is nothing to pack");
    assert!(!names_in(&directory)
        .iter()
        .any(|name| name.starts_with('x')));
}

#[test]
fn an_archive_that_cannot_be_read_leaves_nothing_behind() {
    let directory = fresh_directory("archive-broken").real();
    items_to_pack(&directory);
    assert_compressed(
        &compressed(&directory, &["docs", "notes.txt"], "whole.tgz"),
        &directory.join("whole.tgz"),
    );
    // The first half of an archive, and two files that are none.
    let whole = fs::read(directory.join("whole.tgz")).expect("read the archive");
    fs::write(directory.join("cut.tgz"), &whole[..whole.len() / 2]).expect("write a file");
    fs::write(directory.join("junk.gz"), "junk").expect("write a file");
    fs::write(directory.join("junk.tar"), "junk").expect("write a file");
    let mut broken = vec!["cut.tgz", "junk.gz", "junk.tar"];
    if is_installed("unzip") {
        fs::write(directory.join("junk.zip"), "junk").expect("write a file");
        broken.push("junk.zip");
    }
    for name in broken {
        let lines = extract_lines(&directory, name, "out");
        match lines.last() {
            Some(Line::Error { kind, error }) => {
                assert_eq!(*kind, FailureKind::Other, "{name}");
                assert!(error.contains(name), "{error}");
            }
            other => panic!("{name}: no error: {other:?}"),
        }
        assert!(!directory.join("out").exists(), "{name}");
        assert!(!directory.join("out.partial").exists(), "{name}");
    }
}

#[test]
fn nothing_of_an_archive_lands_outside_the_directory_it_is_unpacked_into() {
    let outer = fresh_directory("archive-outside").real();
    let inner = outer.join("inner");
    fs::create_dir(&inner).expect("make a directory");
    fs::write(outer.join("outside.txt"), "outside").expect("write a file");
    // Archives made in `inner` of a file one level up hold it as `../outside.txt`.
    let made_in_inner = |program: &str, arguments: &[&str]| {
        Command::new(program)
            .args(arguments)
            .current_dir(&inner)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    let mut archives = Vec::new();
    if made_in_inner("tar", &["-cf", "outside.tar", "../outside.txt"]) {
        archives.push("outside.tar");
    }
    if is_installed("zip")
        && is_installed("unzip")
        && made_in_inner("zip", &["-q", "outside.zip", "../outside.txt"])
    {
        archives.push("outside.zip");
    }
    for archive in archives {
        let unpacked_as = format!("from {archive}");
        let lines = extract_lines(&inner, archive, &unpacked_as);
        // One level above the directory it is unpacked into is `inner`.
        assert!(!inner.join("outside.txt").exists(), "{archive}");
        if archive == "outside.zip" {
            // The names of a zip file are looked at before anything is unpacked.
            match lines.last() {
                Some(Line::Error { error, .. }) => {
                    assert!(error.contains("would land outside"), "{error}");
                }
                other => panic!("no error: {other:?}"),
            }
            assert_eq!(lines.len(), 1);
            assert!(!inner.join(&unpacked_as).exists());
        }
        assert!(!inner.join(format!("{unpacked_as}.partial")).exists());
    }
}
