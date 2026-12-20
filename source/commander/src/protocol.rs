//! The messages between server, worker and page: operations asked, lines answered.

use std::io::Write;

use serde::{Deserialize, Serialize};

use crate::base64::Base64Text;
use crate::path::AbsolutePath;

/// The most bytes one `ReadPart` answers with (a multiple of 16, so a part begins a hex row).
pub const MAX_PART: u64 = 256 * 1024;

/// One thing asked of the disk. Each runs as a process of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Operation {
    /// Everything in a directory.
    List { directory: AbsolutePath },
    /// Up to MAX_PART bytes of a regular file.
    ReadPart { file: AbsolutePath, offset: u64 },
    /// What a directory takes up on the disk.
    Measure { directory: AbsolutePath },
    /// Whether `file` is a page that may be run, and the folder it gets.
    ResolvePage {
        file: AbsolutePath,
        home: AbsolutePath,
    },
    /// The bytes of a regular file, for the browser to read itself.
    SendFile {
        file: AbsolutePath,
        range: Option<RequestedRange>,
    },
    /// The same for a running page: only inside `folder`, also after
    /// following links, and nothing hidden.
    SendRunFile {
        folder: AbsolutePath,
        url_path: String,
        range: Option<RequestedRange>,
    },
    /// The item at `path` shown in the desktop's file manager. It starts that program and
    /// changes nothing on the disk.
    Reveal { path: AbsolutePath },
    /// What moving the items called `names` in `directory` to the Trash would take with it,
    /// and what stands in the way. It only reads.
    Assess {
        directory: AbsolutePath,
        names: Vec<String>,
        home: AbsolutePath,
    },
    /// The items called `names` in `directory` moved to the Trash. This, `Rename` and
    /// `Duplicate` are the operations that change the disk.
    Trash {
        directory: AbsolutePath,
        names: Vec<String>,
        home: AbsolutePath,
    },
    /// The item called `name` in `directory` given the name `new_name` there, unless another
    /// item has it.
    Rename {
        directory: AbsolutePath,
        name: String,
        new_name: String,
        home: AbsolutePath,
    },
    /// A copy of the item called `name` in `directory`, made there under the name `new_name`,
    /// unless another item has it.
    Duplicate {
        directory: AbsolutePath,
        name: String,
        new_name: String,
    },
}

/// An item that stays where it is, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The item's name in its directory.
    pub name: String,
    /// Why it stays, as the end of a sentence that begins with its name.
    pub reason: String,
}

/// The part of a file a browser asked for, before the file's size is known.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestedRange {
    /// `bytes=100-199`
    FromTo { first: u64, last: u64 },
    /// `bytes=100-`
    From { first: u64 },
    /// `bytes=-100`
    Last { count: u64 },
}

/// The part of a file that is sent, with both ends included.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ByteRange {
    /// The first byte sent.
    pub first: u64,
    /// The last byte sent.
    pub last: u64,
}

/// What a directory entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// A directory.
    Dir,
    /// A regular file.
    File,
    /// Anything else.
    Other,
}

/// One item of a directory listing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The item's name.
    pub name: String,
    /// What the item is.
    pub kind: EntryKind,
    /// The size of a regular file.
    pub size: Option<u64>,
    /// Seconds since 1970.
    pub mtime: Option<f64>,
    /// Where a link points.
    pub link: Option<String>,
    /// A link that points at nothing.
    pub broken: bool,
}

/// A node of the size tree that `Measure` answers with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TreeNode {
    /// A directory with what is below it.
    Directory {
        /// The directory's name.
        #[serde(rename = "n")]
        name: String,
        /// Everything below it, in bytes.
        #[serde(rename = "s")]
        bytes: u64,
        /// The number of items below it.
        #[serde(rename = "c")]
        items: u64,
        /// The largest items directly inside it.
        #[serde(rename = "k")]
        children: Vec<TreeNode>,
    },
    /// A file.
    File {
        /// The file's name.
        #[serde(rename = "n")]
        name: String,
        /// Its size in bytes.
        #[serde(rename = "s")]
        bytes: u64,
    },
    /// Small items gathered into one.
    Rest {
        /// How many items were gathered.
        #[serde(rename = "rest")]
        count: u64,
        /// Their size together, in bytes.
        #[serde(rename = "s")]
        bytes: u64,
    },
}

/// One line on the way to the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Line {
    /// From the server, while the worker has said nothing.
    Waiting { seconds: f64 },
    /// From `Measure` and `Assess`, several times a second: what was counted so far. From
    /// `Duplicate`, as often: what was copied so far. From `Trash`, after each item: how many
    /// items were dealt with, and no bytes.
    Progress { items: u64, bytes: u64 },
    /// The answer of `List`.
    Listing {
        path: AbsolutePath,
        parent: Option<AbsolutePath>,
        entries: Vec<Entry>,
    },
    /// The answer of `ReadPart`.
    FilePart {
        path: AbsolutePath,
        size: u64,
        offset: u64,
        length: u64,
        data: Base64Text,
    },
    /// The answer of `Measure`.
    Tree {
        items: u64,
        bytes: u64,
        unreadable: u64,
        root: TreeNode,
    },
    /// From ResolvePage; the server answers the page with RunAddress instead.
    Page { folder: AbsolutePath, name: String },
    /// Where a running page can be reached.
    RunAddress { url: String },
    /// The first line of `SendFile` and `SendRunFile`, before the bytes; `file_name` is the
    /// file that is sent, which for a directory of a running page is its `index.html`.
    FileHeader {
        size: u64,
        range: Option<ByteRange>,
        file_name: String,
    },
    /// The answer of `Reveal`: the file manager was asked to show the item.
    Revealed { path: AbsolutePath },
    /// The answer of `Assess`. The counts take in the items themselves and everything under
    /// them; `bytes` is what they take up on the disk, as `du` counts it.
    Assessment {
        /// How many directories.
        directories: u64,
        /// How many regular files.
        files: u64,
        /// How many items that are neither: links, sockets, devices.
        others: u64,
        /// The bytes of all of them.
        bytes: u64,
        /// How many directories were not read, so that what is in them is not counted.
        unread: u64,
        /// Why nothing can be taken out of the directory, when that is so.
        closed: Option<String>,
        /// The items that would stay where they are.
        kept: Vec<Kept>,
    },
    /// The answer of `Trash`: how many items went to the Trash, and which stayed.
    Trashed { moved: u64, kept: Vec<Kept> },
    /// The answer of `Rename`: where the item is, under its new name.
    Renamed { path: AbsolutePath },
    /// The answer of `Duplicate`: where the copy is.
    Duplicated { path: AbsolutePath },
    /// Why an operation failed.
    Error { kind: FailureKind, error: String },
}

/// The reason an operation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The path does not exist.
    NotFound,
    /// The disk refused to open it.
    PermissionDenied,
    /// A directory was expected.
    NotADirectory,
    /// A regular file was expected.
    NotARegularFile,
    /// The file is not a page that may be run.
    NotRunnable,
    /// The file does not have the requested range.
    RangeNotSatisfiable,
    /// An earlier worker for the same place was killed and has not exited yet.
    Stuck,
    /// Too many operations are running.
    Busy,
    /// The worker ended without an answer.
    WorkerEnded,
    /// Anything else.
    Other,
}

impl Operation {
    /// The directory the operation is about; for a file, the directory it is in.
    pub fn place(&self) -> AbsolutePath {
        match self {
            Operation::List { directory } | Operation::Measure { directory } => directory.clone(),
            Operation::ReadPart { file, .. }
            | Operation::ResolvePage { file, .. }
            | Operation::SendFile { file, .. } => file.parent().unwrap_or_else(|| file.clone()),
            Operation::Reveal { path } => path.parent().unwrap_or_else(|| path.clone()),
            Operation::Assess { directory, .. }
            | Operation::Trash { directory, .. }
            | Operation::Rename { directory, .. }
            | Operation::Duplicate { directory, .. } => directory.clone(),
            Operation::SendRunFile { folder, .. } => folder.clone(),
        }
    }
}

impl Line {
    /// An `Error` line.
    pub fn error(kind: FailureKind, message: impl Into<String>) -> Line {
        Line::Error {
            kind,
            error: message.into(),
        }
    }

    /// The `Error` line for a worker that wrote something that is not a line of the protocol.
    pub fn not_of_the_protocol() -> Line {
        Line::error(
            FailureKind::Other,
            "the worker wrote something that is not a line of the protocol",
        )
    }

    /// Whether nothing follows a line whose `type` is `line_type`: every type but those of
    /// `Waiting`, `Progress` and `FileHeader`.
    pub fn is_last_type(line_type: &str) -> bool {
        !matches!(line_type, "waiting" | "progress" | "file_header")
    }
}

/// Writes `line` as JSON followed by a newline, and flushes; the line goes out in one write,
/// so it is never half written.
pub fn write_line(output: &mut dyn Write, line: &Line) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(line)?;
    bytes.push(b'\n');
    output.write_all(&bytes)?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that must be absolute already.
    fn path(text: &str) -> AbsolutePath {
        AbsolutePath::try_from(text.to_string()).unwrap()
    }

    /// A value as JSON text.
    fn json<Value: Serialize>(value: &Value) -> String {
        serde_json::to_string(value).unwrap()
    }

    /// A directory entry.
    fn entry_of_a_directory() -> Entry {
        Entry {
            name: "docs".into(),
            kind: EntryKind::Dir,
            size: None,
            mtime: Some(915148800.5),
            link: None,
            broken: false,
        }
    }

    /// Asserts that `value` is unchanged by a trip through JSON.
    fn survives_json<Value>(value: Value)
    where
        Value: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let text = json(&value);
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back, value, "{text}");
    }

    #[test]
    fn every_operation_survives_json() {
        let operations = vec![
            Operation::List {
                directory: path("/a"),
            },
            Operation::ReadPart {
                file: path("/a/b.txt"),
                offset: 16,
            },
            Operation::Measure {
                directory: path("/a"),
            },
            Operation::ResolvePage {
                file: path("/a/p.html"),
                home: path("/Users/you"),
            },
            Operation::SendFile {
                file: path("/a/b.mp3"),
                range: None,
            },
            Operation::SendFile {
                file: path("/a/b.mp3"),
                range: Some(RequestedRange::FromTo { first: 1, last: 9 }),
            },
            Operation::SendRunFile {
                folder: path("/a"),
                url_path: "/index.html".into(),
                range: Some(RequestedRange::From { first: 100 }),
            },
            Operation::SendRunFile {
                folder: path("/a"),
                url_path: "/".into(),
                range: Some(RequestedRange::Last { count: 100 }),
            },
            Operation::Reveal {
                path: path("/a/b.txt"),
            },
            Operation::Assess {
                directory: path("/a"),
                names: vec!["b.txt".into(), "c".into()],
                home: path("/Users/you"),
            },
            Operation::Trash {
                directory: path("/a"),
                names: vec!["b.txt".into()],
                home: path("/Users/you"),
            },
            Operation::Rename {
                directory: path("/a"),
                name: "b.txt".into(),
                new_name: "c.txt".into(),
                home: path("/Users/you"),
            },
            Operation::Duplicate {
                directory: path("/a"),
                name: "b.txt".into(),
                new_name: "b copy.txt".into(),
            },
        ];
        for operation in operations {
            survives_json(operation);
        }
    }

    #[test]
    fn every_line_survives_json() {
        let tree = TreeNode::Directory {
            name: "a".into(),
            bytes: 1205,
            items: 3,
            children: vec![
                TreeNode::File {
                    name: "b".into(),
                    bytes: 5,
                },
                TreeNode::Rest {
                    count: 300,
                    bytes: 1200,
                },
            ],
        };
        let lines = vec![
            Line::Waiting { seconds: 0.25 },
            Line::Progress { items: 3, bytes: 9 },
            Line::Listing {
                path: path("/a"),
                parent: Some(path("/")),
                entries: vec![entry_of_a_directory()],
            },
            Line::Listing {
                path: path("/"),
                parent: None,
                entries: vec![],
            },
            Line::FilePart {
                path: path("/a/b"),
                size: 3,
                offset: 0,
                length: 3,
                data: Base64Text::encode(b"foo"),
            },
            Line::Tree {
                items: 3,
                bytes: 1205,
                unreadable: 1,
                root: tree,
            },
            Line::Page {
                folder: path("/a"),
                name: "p.html".into(),
            },
            Line::RunAddress {
                url: "http://127.0.0.1:1/".into(),
            },
            Line::FileHeader {
                size: 10,
                range: Some(ByteRange { first: 0, last: 9 }),
                file_name: "index.html".into(),
            },
            Line::FileHeader {
                size: 10,
                range: None,
                file_name: "b.mp3".into(),
            },
            Line::Revealed {
                path: path("/a/b.txt"),
            },
            Line::Assessment {
                directories: 2,
                files: 40,
                others: 1,
                bytes: 4096,
                unread: 1,
                closed: Some("it is on a disk that is read-only".into()),
                kept: vec![Kept {
                    name: "b.txt".into(),
                    reason: "it is locked".into(),
                }],
            },
            Line::Trashed {
                moved: 3,
                kept: Vec::new(),
            },
            Line::Renamed {
                path: path("/a/c.txt"),
            },
            Line::Duplicated {
                path: path("/a/b copy.txt"),
            },
            Line::error(FailureKind::Other, "cannot open /a: gone"),
        ];
        for line in lines {
            survives_json(line);
        }
    }

    #[test]
    fn every_failure_kind_survives_json() {
        for kind in [
            FailureKind::NotFound,
            FailureKind::PermissionDenied,
            FailureKind::NotADirectory,
            FailureKind::NotARegularFile,
            FailureKind::NotRunnable,
            FailureKind::RangeNotSatisfiable,
            FailureKind::Stuck,
            FailureKind::Busy,
            FailureKind::WorkerEnded,
            FailureKind::Other,
        ] {
            survives_json(kind);
        }
    }

    #[test]
    fn wire_shapes_are_the_pages() {
        assert_eq!(
            json(&Line::Waiting { seconds: 0.25 }),
            r#"{"type":"waiting","seconds":0.25}"#
        );
        assert_eq!(
            json(&TreeNode::Rest {
                count: 300,
                bytes: 1200
            }),
            r#"{"rest":300,"s":1200}"#
        );
        assert_eq!(
            json(&TreeNode::File {
                name: "a".into(),
                bytes: 5
            }),
            r#"{"n":"a","s":5}"#
        );
        assert!(json(&entry_of_a_directory()).contains(r#""kind":"dir""#));
        assert!(json(&Line::error(FailureKind::NotARegularFile, "x"))
            .contains(r#""kind":"not_a_regular_file""#));
    }

    #[test]
    fn absent_values_are_null() {
        assert!(json(&entry_of_a_directory()).contains(r#""size":null"#));
        let root_listing = Line::Listing {
            path: path("/"),
            parent: None,
            entries: vec![],
        };
        assert!(json(&root_listing).contains(r#""parent":null"#));
        let header = Line::FileHeader {
            size: 1,
            range: None,
            file_name: "a".into(),
        };
        assert_eq!(
            json(&header),
            r#"{"type":"file_header","size":1,"range":null,"file_name":"a"}"#
        );
    }

    #[test]
    fn a_files_place_is_its_directory() {
        let read = Operation::ReadPart {
            file: path("/a/b.txt"),
            offset: 0,
        };
        assert_eq!(read.place(), path("/a"));
        let list = Operation::List {
            directory: path("/a"),
        };
        assert_eq!(list.place(), path("/a"));
        let reveal = Operation::Reveal {
            path: path("/a/b.txt"),
        };
        assert_eq!(reveal.place(), path("/a"));
        let trash = Operation::Trash {
            directory: path("/a"),
            names: vec!["b.txt".into()],
            home: path("/Users/you"),
        };
        assert_eq!(trash.place(), path("/a"));
    }

    #[test]
    fn only_the_final_lines_are_last() {
        let header = Line::FileHeader {
            size: 0,
            range: None,
            file_name: "a".into(),
        };
        let lines = [
            (Line::Waiting { seconds: 1.0 }, false),
            (Line::Progress { items: 0, bytes: 0 }, false),
            (header, false),
            (Line::error(FailureKind::Other, "x"), true),
            (Line::RunAddress { url: "u".into() }, true),
            (Line::Revealed { path: path("/a/b") }, true),
            (
                Line::Trashed {
                    moved: 0,
                    kept: Vec::new(),
                },
                true,
            ),
        ];
        for (line, is_last) in lines {
            let value = serde_json::to_value(&line).unwrap();
            let line_type = value["type"].as_str().unwrap();
            assert_eq!(Line::is_last_type(line_type), is_last, "{line_type}");
        }
    }

    #[test]
    fn write_line_ends_with_a_newline() {
        let mut output: Vec<u8> = Vec::new();
        write_line(&mut output, &Line::Waiting { seconds: 0.25 }).unwrap();
        assert_eq!(output, b"{\"type\":\"waiting\",\"seconds\":0.25}\n");
    }
}
