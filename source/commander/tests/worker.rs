//! The worker process, run for real: list, read, send, decide whether a page runs, and reveal.

mod common;

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use commander::path::AbsolutePath;
use commander::protocol::{
    ByteRange, Entry, EntryKind, FailureKind, Line, Operation, RequestedRange, TreeNode,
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
        unreadable,
        root,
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
    let TreeNode::Directory { children, .. } = root else {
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
