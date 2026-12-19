//! The worker process, run for real: list and read.

mod common;

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

// `protocol.rs` names `crate::base64` and `crate::path`, so this crate root re-exports them.
#[allow(unused_imports)]
use common::base64;
use common::path;
use common::path::AbsolutePath;
use common::protocol::{Entry, EntryKind, FailureKind, Line, Operation};
use common::{fresh_directory, run_worker, run_worker_with_input};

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

#[test]
fn only_regular_files_are_read() {
    let directory = fresh_directory("read-irregular");
    let pipe = directory.join("pipe");
    let status = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(status.success());
    for target in [directory.clone(), pipe] {
        let started = Instant::now();
        let (kind, _) = failure_of(&Operation::ReadPart {
            file: absolute(&target),
            offset: 0,
        });
        assert_eq!(kind, FailureKind::NotARegularFile);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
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
