//! The messages between server, worker and page: operations asked, lines answered.

use std::io::Write;

use serde::{Deserialize, Serialize};

use crate::base64::Base64Text;
use crate::path::AbsolutePath;

/// The most bytes one `ReadPart` answers with (a multiple of 16, so a part begins a hex row).
pub const MAX_PART: u64 = 256 * 1024;

/// The most bytes a file may hold to be edited: `ReadText` gives no larger file, and `Save`
/// writes no longer text.
pub const MAX_EDITED: u64 = 2 * 1024 * 1024;

/// One thing asked of the disk. Each runs as a process of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Operation {
    /// Everything in a directory.
    List { directory: AbsolutePath },
    /// Up to MAX_PART bytes of a regular file.
    ReadPart { file: AbsolutePath, offset: u64 },
    /// What a directory takes up on the disk, and when its files were last modified.
    Measure {
        directory: AbsolutePath,
        /// What the reader's clock is ahead of UTC, for telling which day a file is of. Empty
        /// for a clock that goes by UTC.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        zone: Vec<ZoneChange>,
    },
    /// What each item of a directory takes up on the disk, with everything below it.
    Sizes { directory: AbsolutePath },
    /// How two directories differ, with everything below them. It only reads.
    Compare {
        left: AbsolutePath,
        right: AbsolutePath,
        by: ComparedBy,
    },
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
    /// Who may do what with the item at `path`, and who owns it. It only reads.
    Permissions { path: AbsolutePath },
    /// What reading every byte of a regular file tells about it: its checksums, what it is
    /// by its content, and what its text and its bytes are made of. It only reads.
    Insight { file: AbsolutePath },
    /// Which applications the desktop has for the item at `path`. It asks the desktop and
    /// changes nothing.
    Openers { path: AbsolutePath },
    /// The item at `path` opened with an application of the desktop. It starts that
    /// application and changes nothing on the disk itself.
    Open { path: AbsolutePath, with: OpenWith },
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
    /// A new, empty item called `name`, made in `directory` unless an item has that name.
    Create {
        directory: AbsolutePath,
        name: String,
        kind: NewItem,
    },
    /// A new symlink called `new_name`, made in `destination` unless an item has that name,
    /// that leads to the item called `name` in `directory`.
    Symlink {
        directory: AbsolutePath,
        name: String,
        destination: AbsolutePath,
        new_name: String,
        target: SymlinkTarget,
    },
    /// What copying the items called `names` in `directory` to the directory `destination`
    /// would meet, or moving them there when `moving`: how much there is, what the user
    /// should know, and what stands in the way. It only reads.
    Survey {
        directory: AbsolutePath,
        names: Vec<String>,
        destination: AbsolutePath,
        moving: bool,
        home: AbsolutePath,
    },
    /// The items called `names` in `directory` copied to the directory `destination`, or
    /// moved there when `moving`. It changes the disk, and never replaces an item.
    Transfer {
        directory: AbsolutePath,
        names: Vec<String>,
        destination: AbsolutePath,
        moving: bool,
        home: AbsolutePath,
    },
    /// The items below `directory`, on every level, whose name has `text`, or the lines of
    /// the files there that have it. It only reads.
    Search {
        directory: AbsolutePath,
        /// What is looked for. Capital and small letters are different letters.
        text: String,
        /// Where it is looked for.
        looks_in: SearchIn,
        /// How `text` is read.
        reads_as: SearchAs,
    },
    /// The whole of the regular file `file` as text, to be edited. It only reads.
    ReadText { file: AbsolutePath },
    /// `text` written as the whole content of `file`. It changes the disk.
    Save {
        file: AbsolutePath,
        text: String,
        /// The version the file must still be, as `ReadText` gave it; `None` writes over
        /// whatever is there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected: Option<FileVersion>,
    },
    /// Each of `changes` written over the bytes of `file` at its place; the file keeps its
    /// length. It changes the disk.
    Patch {
        file: AbsolutePath,
        changes: Vec<BytesAt>,
        /// The version the file must still be, as `ReadPart` gave it; `None` writes whatever
        /// version is there.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected: Option<FileVersion>,
    },
    /// The end of the regular file `file`, and then what is added to it, for as long as
    /// somebody reads. It only reads, and it never has a result: it ends with an error, or
    /// when nobody reads any more.
    Follow { file: AbsolutePath },
    /// A new file called `name`, made in `directory` unless an item has that name, with the
    /// `length` bytes that follow the operation's line on the worker's standard input as its
    /// content. It changes the disk, and never replaces an item.
    Receive {
        directory: AbsolutePath,
        name: String,
        /// How many bytes of content follow the line.
        length: u64,
    },
    /// What the archive called `name` in `directory` holds, unpacked there as `new_name`: a
    /// new directory for a zip, tar or tgz file, a new file for a gz file. It changes the
    /// disk, and never replaces an item.
    Extract {
        directory: AbsolutePath,
        name: String,
        new_name: String,
    },
    /// The items called `names` in `directory`, packed into a new archive called `new_name`
    /// there, whose ending says which kind. It changes the disk, and never replaces an item.
    Compress {
        directory: AbsolutePath,
        names: Vec<String>,
        new_name: String,
    },
}

/// Where a search looks for its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchIn {
    /// In the names of the items: files, directories and everything else.
    Names,
    /// In the lines of the files that hold text.
    Content,
}

/// How the text of a search is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchAs {
    /// As the very characters to find.
    Exact,
    /// As a regular expression, in the syntax of the program that does the matching.
    Regex,
}

/// The program a search has its matching done by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    /// `rg`, when it is installed.
    Ripgrep,
    /// The system's `grep`, otherwise.
    Grep,
}

impl SearchEngine {
    /// The name people call the program.
    pub fn name(self) -> &'static str {
        match self {
            SearchEngine::Ripgrep => "ripgrep",
            SearchEngine::Grep => "grep",
        }
    }
}

/// Where in a file a search found its text: the line, and the text around the find.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitPlace {
    /// The number of the line in the file, the first being 1.
    pub line: u64,
    /// What stands on the line before the find: the last few characters of it, after an
    /// ellipsis when there is more.
    pub before: String,
    /// The text that was found.
    pub matched: String,
    /// What stands on the line after the find: the first few characters of it, before an
    /// ellipsis when there is more.
    pub after: String,
}

/// Who may do what with one item, and who holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemPermissions {
    /// The permission bits: read, write and execute for the owner, the group and everyone
    /// else, in the low nine, and above them set-user-id, set-group-id and the sticky bit.
    pub mode: u32,
    /// The user who owns the item.
    pub owner: Holder,
    /// The group the item belongs to.
    pub group: Holder,
    /// The flags the system keeps on the item beside the permission bits, by the names its
    /// own tools have for them: `hidden` or `uchg` on macOS, `i (immutable)` elsewhere.
    /// `None` when the system has no such flags, or they could not be read.
    pub flags: Option<Vec<String>>,
    /// The entries of the item's access control list, as the system writes them; empty for
    /// an item that has no list. `None` when the system could not be asked.
    pub access_control: Option<Vec<String>>,
    /// The item's extended attributes, among them its resource fork and its named streams.
    /// `None` when the system could not be asked.
    pub extended_attributes: Option<Vec<ExtendedAttribute>>,
}

/// Bytes that an item carries beside its content, under a name of their own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedAttribute {
    /// Its name, as the system's own tool writes it.
    pub name: String,
    /// How many bytes it holds. `None` when the system did not say.
    pub size: Option<u64>,
    /// What it is taken for.
    pub kind: AttributeKind,
}

/// What an extended attribute is taken for, by its name and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeKind {
    /// A note that the system or a common program keeps.
    Ordinary,
    /// The resource fork of macOS, a second content beside the one that is shown.
    ResourceFork,
    /// Data under a name that is not a usual one, or more of it than such a note has.
    Unexpected,
}

/// Who the Commander is to the system: the user its worker runs as, and the groups that
/// user is in. With an item's permissions it tells which of them count for the Commander.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunsAs {
    /// The user the worker runs as.
    pub user: Holder,
    /// The numbers of the groups that user is a member of.
    pub groups: Vec<u32>,
}

/// A user or a group that holds an item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    /// The number the system knows it by.
    pub id: u32,
    /// Its name; `None` when the system has none for the number, or could not be asked.
    pub name: Option<String>,
}

/// What a new item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewItem {
    /// A directory with nothing in it.
    Directory,
    /// A file of no bytes.
    File,
}

/// How a symlink says where the item it leads to is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymlinkTarget {
    /// By its path from the root. The link can be moved, and the item cannot.
    Full,
    /// By the way from the directory of the link. The two can be moved together.
    Relative,
}

/// An application of the desktop that opens an item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opener {
    /// What the desktop knows it by: the application's path on macOS, and the path of its
    /// desktop file on a desktop of the freedesktop.org conventions.
    pub id: String,
    /// Its name, as the desktop shows it.
    pub name: String,
}

/// What an item is opened with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpenWith {
    /// The application the desktop has for the item.
    Default,
    /// The application with this `id`, which must be one that `Openers` named for the item.
    Application { id: String },
    /// Whatever the user picks in the desktop's own window for choosing an application.
    Chooser,
}

/// Something a `Survey` found: what the user should know before a copy or a move, or what
/// stands in its way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// What was found, in a sentence.
    pub what: String,
    /// How many items it is about; 0 when it is about the whole of it.
    pub count: u64,
    /// The first few of those items, as paths from the directory the items are in.
    pub examples: Vec<String>,
}

/// An item that stays where it is, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The item's name in its directory.
    pub name: String,
    /// Why it stays, as the end of a sentence that begins with its name.
    pub reason: String,
}

/// How far a download is that a page follows: what the server has sent of it to the browser
/// that saves it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    /// The token the page gave the download.
    pub token: String,
    /// The bytes of the file that have been sent, counted from the file's start.
    pub sent: u64,
    /// The file's size in bytes; 0 until the file was looked at.
    pub total: u64,
    /// Whether it is still being sent, and how it ended when it is not.
    pub state: DownloadState,
}

/// Where a download is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum DownloadState {
    /// Bytes of it are still to be sent.
    Sending,
    /// Every byte was sent.
    Whole,
    /// It ended before its last byte, or never began; `error` says why.
    Broken { error: String },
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

/// How far a clock is ahead of UTC from a moment on: a change to or from summer time, or of the
/// zone itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneChange {
    /// The moment, in seconds since 1970.
    pub from: i64,
    pub minutes_ahead: i32,
}

/// By what two files of the same name and size are taken to be the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparedBy {
    /// By the time they were last modified.
    Date,
    /// By every byte of them.
    Contents,
}

/// How an item of one directory differs from the one of the same name in the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HowDifferent {
    /// Only one side has it.
    OnlyLeft,
    OnlyRight,
    /// Two files that differ, one of them modified later.
    NewerLeft,
    NewerRight,
    /// They differ, and no time says which is newer; or they are not of one kind.
    Different,
}

/// An item as it is on one side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SideOfDifference {
    /// The size of a file, or of everything in a directory.
    pub bytes: u64,
    /// When it was last modified, in seconds since 1970.
    pub mtime: f64,
}

/// One difference between two directories.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Difference {
    /// Where it is, from the compared directories on.
    pub path: String,
    pub how: HowDifferent,
    /// What it is; on the left when the two sides are not the same kind.
    pub kind: EntryKind,
    /// How many items it stands for: more than one for a directory only one side has.
    pub items: u64,
    pub left: Option<SideOfDifference>,
    pub right: Option<SideOfDifference>,
}

/// So many items, and the bytes in them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupCount {
    pub items: u64,
    pub bytes: u64,
}

/// How many items there are of each `HowDifferent`, and how many are the same.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Groups {
    pub only_left: GroupCount,
    pub only_right: GroupCount,
    pub newer_left: GroupCount,
    pub newer_right: GroupCount,
    pub different: GroupCount,
    pub same: GroupCount,
}

/// What `Compare` found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub groups: Groups,
    /// The first differences, by directory and name.
    pub differences: Vec<Difference>,
    /// How many more there are.
    pub not_listed: u64,
    /// How many directories or items could not be read.
    pub unread: u64,
    /// How many directories were left out, being on another disk or in the cloud.
    pub left_out: u64,
    /// How many pairs of files were to be compared by their contents and were judged by their
    /// dates, because their contents are in the cloud or may not be read.
    pub by_date_only: u64,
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

/// What an item is that is neither a directory nor a regular file. None of these has
/// content that is kept on a disk, and none of them is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecialKind {
    /// A device that gives and takes bytes one after another: a terminal, `/dev/null`.
    CharacterDevice,
    /// A device that holds blocks: a disk, or a part of one.
    BlockDevice,
    /// A named pipe: what one program writes into it, another reads out of it.
    Pipe,
    /// A socket: a place where programs connect to talk to each other.
    Socket,
}

/// One item of a directory listing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The item's name.
    pub name: String,
    /// What the item is.
    pub kind: EntryKind,
    /// For an item of the kind `Other`: which of the special kinds it is. For a link it is
    /// the kind of what it points at. `None` when the system has another kind for it, or
    /// could not be asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special: Option<SpecialKind>,
    /// The size of a regular file.
    pub size: Option<u64>,
    /// When the item was last modified, in seconds since 1970. For a link this is the time
    /// of what it points at, and the link's own when it points at nothing.
    pub mtime: Option<f64>,
    /// When the item was made, in seconds since 1970, counted like `mtime`. `None` where
    /// the system or the disk does not keep that time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<f64>,
    /// Where a link points, as the link has it written: often a path that starts from the
    /// directory the link is in.
    pub link: Option<String>,
    /// For a link: the absolute path of what it points at, with every link on the way
    /// followed. For a link that points at nothing: the path where that would be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_path: Option<String>,
    /// For a link: the times of the link itself, which are not those of what it points at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_times: Option<LinkTimes>,
    /// A link that points at nothing.
    pub broken: bool,
}

/// The times of a link itself, in seconds since 1970.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkTimes {
    /// When the link was last modified: it is, when it is made to point elsewhere.
    pub mtime: f64,
    /// When the link was made; `None` where the system or the disk does not keep that time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<f64>,
}

/// Whether a count is zero: such a count is left out of the JSON.
fn is_zero(count: &u64) -> bool {
    *count == 0
}

/// The checksums of a file's bytes, each as hex digits in lower case.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checksums {
    /// CRC-32 as zip, gzip and PNG count it.
    pub crc32: String,
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub sha512: String,
}

/// What a file is, by the bytes it begins with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentKind {
    /// In words that follow "It begins like": "a PNG image".
    pub what: String,
    /// What the names of such files usually end in, without the dot and in lower case.
    /// Empty for a kind whose files are named any way.
    pub usual_endings: Vec<String>,
    /// Whether the name of this file ends in one of them. `None` when there are none.
    pub name_fits: Option<bool>,
}

/// How the bytes of a file read as text, as far as the bytes say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    /// Every byte is a character of ASCII.
    Ascii,
    /// UTF-8, with characters beyond ASCII.
    Utf8,
    /// UTF-8 that begins with a byte-order mark.
    Utf8WithMark,
    /// By their byte-order mark; the bytes after it are not looked at as text.
    Utf16LittleEndian,
    Utf16BigEndian,
    Utf32LittleEndian,
    Utf32BigEndian,
    /// No UTF-8, and none of the bytes that text does not hold: text in an older encoding of
    /// one byte for a character, by the look of it.
    EightBit,
    /// Bytes that are no text.
    NoText,
}

/// How the lines of a text end: how many with a line feed alone, how many with a carriage
/// return and a line feed, and how many carriage returns stand alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineEndings {
    pub lf: u64,
    pub crlf: u64,
    pub cr: u64,
}

/// What a text is made of. A line ends at a line feed, and text after the last one is a line
/// too; the carriage return before a line feed is not part of the line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextFacts {
    pub lines: u64,
    /// Runs of characters between white space.
    pub words: u64,
    /// Characters of Unicode, line breaks among them.
    pub characters: u64,
    /// The characters of the longest line.
    pub longest_line: u64,
    /// Lines of nothing but white space.
    pub blank_lines: u64,
    /// Lines that end in a space or a tab.
    pub lines_ending_in_space: u64,
    /// Lines that begin with a tab, and lines that begin with a space.
    pub lines_beginning_with_tab: u64,
    pub lines_beginning_with_space: u64,
    /// Characters beyond ASCII.
    pub beyond_ascii: u64,
    /// Control characters other than tab, line feed and carriage return.
    pub control_characters: u64,
    pub line_endings: LineEndings,
    /// Whether the last character is a line feed.
    pub ends_with_line_break: bool,
}

/// What the bytes of a file are made of, whatever they mean.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ByteFacts {
    /// How many bits of information a byte holds, from 0 (every byte the same) to 8 (every
    /// value as often as any other), by how often each value occurs.
    pub entropy: f64,
    /// How many bytes are zero.
    pub zeros: u64,
    /// How many bytes are printable characters of ASCII, tabs or line breaks.
    pub printable: u64,
    /// How many of the 256 values a byte can have occur.
    pub different: u16,
    /// How often each value occurs: 256 counts, that of the value 0 first.
    pub histogram: Vec<u64>,
}

/// The runs of printable characters in bytes that are no text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strings {
    /// How many runs there are.
    pub count: u64,
    /// The first of them, each cut where it gets long.
    pub first: Vec<String>,
}

/// What a part of a file is, by the bytes in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// Characters that can be read.
    Text,
    /// One and the same byte over and over: zeros, usually.
    Filler,
    /// Bytes that hold about as much as bytes can: compressed or encrypted.
    Dense,
    /// Anything else, such as a program or numbers.
    Other,
}

/// What is where in a file: the kind of each of its parts, from its first byte to its last.
/// All parts but the last are `part_length` bytes long.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strip {
    pub part_length: u64,
    pub parts: Vec<PartKind>,
}

/// When the lines of a log were written, by the dates in them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timeline {
    /// When the first bar begins, in seconds since 1970, of the time as the lines have it: no
    /// time zone is looked at. When `without_year`, its year says nothing.
    pub start: i64,
    /// How many seconds a bar stands for.
    pub step: u64,
    /// How many lines have a time in each bar.
    pub lines: Vec<u64>,
    /// How many of them speak of an error.
    pub errors: Vec<u64>,
    /// How many lines have a date in all.
    pub dated: u64,
    /// Whether the dates are written without a year.
    pub without_year: bool,
}

/// What `Insight` found in a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileInsight {
    pub checksums: Checksums,
    /// `None` when the file begins like nothing the Commander knows.
    pub kind: Option<ContentKind>,
    pub encoding: Encoding,
    /// For text in ASCII or UTF-8.
    pub text: Option<TextFacts>,
    pub bytes: ByteFacts,
    pub strip: Strip,
    /// For a text whose lines have dates, as those of a log do.
    pub timeline: Option<Timeline>,
    /// For bytes that are no text.
    pub strings: Option<Strings>,
}

/// A node of the size tree that `Measure` answers with. A node's bytes are what it takes on
/// the disk, and for a file whose content is in the cloud, which takes no room here, the
/// file's size; `cloud_bytes` says how many of the bytes are of that second kind.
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
        /// How many of the bytes are in the cloud, not on this disk.
        #[serde(rename = "cloud", default, skip_serializing_if = "is_zero")]
        cloud_bytes: u64,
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
        /// All of the bytes when the file's content is in the cloud, and otherwise none.
        #[serde(rename = "cloud", default, skip_serializing_if = "is_zero")]
        cloud_bytes: u64,
    },
    /// Small items gathered into one.
    Rest {
        /// How many items were gathered.
        #[serde(rename = "rest")]
        count: u64,
        /// Their size together, in bytes.
        #[serde(rename = "s")]
        bytes: u64,
        /// How many of the bytes are in the cloud, not on this disk.
        #[serde(rename = "cloud", default, skip_serializing_if = "is_zero")]
        cloud_bytes: u64,
    },
}

/// A file with the time it was last modified, in seconds since 1970. Its bytes are what they are
/// in the size tree, and its path goes from the measured directory on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatedFile {
    pub path: String,
    pub bytes: u64,
    pub mtime: i64,
}

/// The files that were last modified on one day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    /// Which day it is where the reader is: how many days after 1970-01-01.
    pub day: i64,
    pub files: u64,
    pub bytes: u64,
    /// The largest of them, the largest first.
    pub largest: Vec<DatedFile>,
}

/// An item of a measured directory with what it takes up, everything below it included.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizeOfItem {
    pub name: String,
    pub bytes: u64,
}

/// One line on the way to the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Line {
    /// From the server, while the worker has said nothing.
    Waiting { seconds: f64 },
    /// From `Measure`, `Assess` and `Survey`, several times a second: what was counted so
    /// far. From `Insight`, as often: no items, and the bytes of the file read so far. From `Duplicate` and `Transfer`, as often: what was copied so far. From `Trash`,
    /// after each item: how many items were dealt with, and no bytes. From `Extract` and
    /// `Compress`, as often as from a copy: how far the unpacking or the packing is, counted
    /// as their `Total` line counts.
    Progress { items: u64, bytes: u64 },
    /// From `Transfer`, once, before anything is copied or moved: how many items and bytes
    /// there are in all, so that the `Progress` lines after it can be set against them. For
    /// a move on one disk, which is a renaming, the items alone are counted, and no bytes.
    /// From `Extract`, once, before anything is unpacked: for a zip file its items and the
    /// bytes they have when they are unpacked, for the other kinds one item and the bytes of
    /// the archive. From `Compress`, once, before anything is packed: the items with
    /// everything under them, and the bytes of the files among them.
    Total { items: u64, bytes: u64 },
    /// The answer of `List`. `writable` says whether the worker may change the directory:
    /// add an item to it, take one out of it, give one another name. `None` when the
    /// system could not be asked.
    Listing {
        path: AbsolutePath,
        parent: Option<AbsolutePath>,
        entries: Vec<Entry>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        writable: Option<bool>,
    },
    /// The answer of `ReadPart`.
    FilePart {
        path: AbsolutePath,
        size: u64,
        offset: u64,
        length: u64,
        data: Base64Text,
        /// The version of the file the part was read from.
        version: FileVersion,
    },
    /// The answer of `Measure`.
    Tree {
        /// How many items were found.
        items: u64,
        /// What they take on this disk.
        bytes: u64,
        /// The bytes of the files whose content is in the cloud; they take no room here, and
        /// are in the tree with their sizes.
        cloud_bytes: u64,
        /// How many files have their content in the cloud.
        cloud_files: u64,
        /// How many directories have their content in the cloud; they were not read.
        cloud_directories: u64,
        /// How many directories could not be read.
        unreadable: u64,
        /// The tree, whose bytes are `bytes` and `cloud_bytes` together. Boxed, so that a
        /// line stays small to hand around.
        root: Box<TreeNode>,
        /// The largest files on any level, the largest first.
        largest: Vec<DatedFile>,
        /// The days on which files were last modified, the earliest first.
        days: Vec<Day>,
    },
    /// The answer of `Sizes`: every directory that was read, and the largest files. `bytes` is
    /// what all items take together, counted as the size tree counts.
    Sizes {
        path: AbsolutePath,
        bytes: u64,
        items: Vec<SizeOfItem>,
    },
    /// The answer of `Compare`.
    Compared {
        left: AbsolutePath,
        right: AbsolutePath,
        by: ComparedBy,
        /// Boxed, so that a line stays small to hand around.
        comparison: Box<Comparison>,
    },
    /// The answer of `Insight`. `size` is how many bytes were read, which is the size of the
    /// file unless it was written to meanwhile.
    Insight {
        path: AbsolutePath,
        size: u64,
        /// Boxed, so that a line stays small to hand around.
        insight: Box<FileInsight>,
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
    /// The answer of `Permissions`.
    Permissions {
        /// Those of the item itself: of the link, for a link. They are kept apart from the
        /// line, so that a line stays small to hand around.
        item: Box<ItemPermissions>,
        /// For a link that leads somewhere: those of what it points at.
        target: Option<Box<ItemPermissions>>,
        /// Who the Commander runs as; `None` when the system could not be asked.
        runs_as: Option<Box<RunsAs>>,
    },
    /// The answer of `Openers`: the applications the desktop has for the item.
    Openers {
        /// The application the item opens with when none is chosen; `None` when the
        /// desktop has none for it, or does not tell.
        default_app: Option<Opener>,
        /// Every application the desktop offers for the item, the usual one first.
        apps: Vec<Opener>,
        /// Whether the desktop has a window of its own to choose an application in, and
        /// names no applications here.
        system_chooser: bool,
    },
    /// The answer of `Open`: the desktop was asked to open the item.
    Opened { path: AbsolutePath },
    /// The answer of `Assess`. The counts take in the items themselves and everything under
    /// them.
    Assessment {
        /// How many directories.
        directories: u64,
        /// How many regular files.
        files: u64,
        /// How many items that are neither: links, sockets, devices.
        others: u64,
        /// The bytes of the files, as their sizes say: what a listing shows.
        bytes: u64,
        /// What all of them take on this disk, as `du` counts it. Less than `bytes` when
        /// files are kept in the cloud.
        on_disk: u64,
        /// How many of the files have their content in the cloud, not on this disk.
        in_cloud: u64,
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
    /// The answer of `Create` and of `Symlink`: where the new item is.
    Created { path: AbsolutePath },
    /// The answer of `Receive`: where the new file is.
    Received { path: AbsolutePath },
    /// The answer of `Extract`: where what was unpacked is.
    Extracted { path: AbsolutePath },
    /// The answer of `Compress`: where the archive is, and how many bytes it has.
    Compressed { path: AbsolutePath, bytes: u64 },
    /// From the server: how far the downloads are that a page asked about. A download the
    /// browser has not asked for yet is not among them.
    Downloads { downloads: Vec<Download> },
    /// The answer of `Survey`. The counts take in the items themselves and everything under
    /// them.
    Survey {
        /// How many directories.
        directories: u64,
        /// How many regular files.
        files: u64,
        /// How many links. They are copied as links.
        links: u64,
        /// How many of the files are aliases of the macOS desktop.
        aliases: u64,
        /// The bytes of the files: what a copy has to write.
        bytes: u64,
        /// Whether this is a move on one disk. That is a renaming: nothing is copied, so
        /// what is under the items was not looked at, and the counts are of the items alone.
        by_renaming: bool,
        /// Whether the destination is on the disk the items are on.
        same_disk: bool,
        /// About how many bytes the copy takes on the destination's disk; 0 for a renaming.
        needed: u64,
        /// How many bytes can still be written to the destination's disk, when it tells.
        available: Option<u64>,
        /// What stands in the way. Nothing is copied or moved while there is one.
        refused: Vec<Finding>,
        /// What the user should know before starting.
        warned: Vec<Finding>,
    },
    /// The answer of `Transfer`: how many items were copied or moved, and which were not.
    Transferred { done: u64, kept: Vec<Kept> },
    /// From `Search`, once for each find: the item whose name has the text, or the file and
    /// the place in it where a line has the text. A file is here once for each such line.
    Hit {
        path: AbsolutePath,
        /// What the item is.
        kind: EntryKind,
        /// Where in the file the text is; `None` for a find in a name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<Box<HitPlace>>,
    },
    /// The answer of `Search`, after its `Hit` lines.
    Searched {
        /// The program that did the matching.
        engine: SearchEngine,
        /// How many names were looked at, or how many files were read.
        searched: u64,
        /// How many directories could not be read, or were not because their content is
        /// in the cloud.
        unread: u64,
        /// How many `Hit` lines there were.
        hits: u64,
        /// Whether the search stopped because it had as many finds as it gives, so that
        /// there may be more.
        cut_short: bool,
    },
    /// The answer of `ReadText`: the file's content, and which version of the file it is.
    Text {
        path: AbsolutePath,
        text: String,
        version: FileVersion,
    },
    /// The answer of `Save` and of `Patch`: the file has the text, or the changed bytes.
    Saved {
        path: AbsolutePath,
        /// The version the file is now.
        version: FileVersion,
        /// How the text got into the file.
        written: Written,
    },
    /// A step of `Follow`. There is at least one for every look at the file, so they keep
    /// coming while the disk answers: with the bytes that were added to the file, or with
    /// none when nothing was.
    Followed {
        /// What happened to the file since the step before, when it did more than grow.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change: Option<FollowChange>,
        /// Where in the file `data` starts. In the first step, and in one that begins a
        /// file again, more than 0 says that the file has more before it.
        offset: u64,
        /// How large the file that is read is now.
        size: u64,
        /// The bytes from `offset` on; at most `MAX_PART` of them.
        data: Base64Text,
    },
    /// Why an operation failed.
    Error { kind: FailureKind, error: String },
}

/// Which version of a file a text is: the file's size and when it was last modified. A file
/// that is written to gets another one, so a save can tell that the file is not the one that
/// was opened any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileVersion {
    /// How many bytes the file holds.
    pub size: u64,
    /// When the file was last modified, in whole seconds since 1970.
    pub modified_seconds: i64,
    /// The part of a second that follows, in nanoseconds.
    pub modified_nanoseconds: i64,
}

/// Bytes, and where in a file they belong: one change of a `Patch`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BytesAt {
    /// The place of the first byte, counted from the start of the file.
    pub offset: u64,
    /// The bytes, each a number from 0 to 255.
    pub bytes: Vec<u8>,
}

/// How a save got its text into the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Written {
    /// It was written to a new file, which then took the name: the file was never half
    /// written, and is another file than before.
    SwappedIn,
    /// It was written into the file itself, which is the same file as before.
    InPlace,
}

/// What happened to a file that is followed, other than that it grew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowChange {
    /// It got shorter than what was read of it, so it is begun again: the step holds its
    /// end as it is now.
    Emptied,
    /// Another file has its name now, as after a log was rotated. What was still written
    /// to the old file came in the steps before; this step begins the new one.
    Replaced,
    /// Nothing has its name any more. The file is read on, since a program that has it
    /// open may still write to it.
    Gone,
    /// It has its name again, after it was `Gone`.
    Back,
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
    /// The file is another version than the save expected: it was changed after it was
    /// opened, or is gone.
    ChangedMeanwhile,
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
            Operation::List { directory }
            | Operation::Measure { directory, .. }
            | Operation::Sizes { directory }
            | Operation::Compare {
                left: directory, ..
            } => directory.clone(),
            Operation::ReadPart { file, .. }
            | Operation::ResolvePage { file, .. }
            | Operation::SendFile { file, .. }
            | Operation::ReadText { file }
            | Operation::Insight { file }
            | Operation::Save { file, .. }
            | Operation::Patch { file, .. }
            | Operation::Follow { file } => file.parent().unwrap_or_else(|| file.clone()),
            Operation::Reveal { path }
            | Operation::Permissions { path }
            | Operation::Openers { path }
            | Operation::Open { path, .. } => path.parent().unwrap_or_else(|| path.clone()),
            Operation::Assess { directory, .. }
            | Operation::Trash { directory, .. }
            | Operation::Rename { directory, .. }
            | Operation::Duplicate { directory, .. }
            | Operation::Create { directory, .. }
            | Operation::Symlink { directory, .. }
            | Operation::Receive { directory, .. }
            | Operation::Extract { directory, .. }
            | Operation::Compress { directory, .. }
            | Operation::Survey { directory, .. }
            | Operation::Search { directory, .. }
            | Operation::Transfer { directory, .. } => directory.clone(),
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
    /// `Waiting`, `Progress`, `Total`, `Hit`, `Followed` and `FileHeader`.
    pub fn is_last_type(line_type: &str) -> bool {
        !matches!(
            line_type,
            "waiting" | "progress" | "total" | "hit" | "followed" | "file_header"
        )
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
            special: None,
            size: None,
            mtime: Some(915148800.5),
            created: Some(915148700.25),
            link: None,
            link_path: None,
            link_times: None,
            broken: false,
        }
    }

    /// A link to a directory.
    fn entry_of_a_link() -> Entry {
        Entry {
            name: "to-docs".into(),
            link: Some("docs".into()),
            link_path: Some("/Users/you/docs".into()),
            link_times: Some(LinkTimes {
                mtime: 915149000.0,
                created: Some(915149000.0),
            }),
            ..entry_of_a_directory()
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
                zone: vec![ZoneChange {
                    from: 915_148_800,
                    minutes_ahead: -300,
                }],
            },
            Operation::Sizes {
                directory: path("/a"),
            },
            Operation::Compare {
                left: path("/a"),
                right: path("/b"),
                by: ComparedBy::Contents,
            },
            Operation::Insight {
                file: path("/a/b.txt"),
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
            Operation::Permissions {
                path: path("/a/b.txt"),
            },
            Operation::Openers {
                path: path("/a/b.txt"),
            },
            Operation::Open {
                path: path("/a/b.txt"),
                with: OpenWith::Default,
            },
            Operation::Open {
                path: path("/a/b.txt"),
                with: OpenWith::Application {
                    id: "/Applications/Editor.app".into(),
                },
            },
            Operation::Open {
                path: path("/a/b.txt"),
                with: OpenWith::Chooser,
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
            Operation::Create {
                directory: path("/a"),
                name: "drafts".into(),
                kind: NewItem::Directory,
            },
            Operation::Create {
                directory: path("/a"),
                name: "notes.txt".into(),
                kind: NewItem::File,
            },
            Operation::Symlink {
                directory: path("/a"),
                name: "b.txt".into(),
                destination: path("/c"),
                new_name: "b.txt".into(),
                target: SymlinkTarget::Relative,
            },
            Operation::Receive {
                directory: path("/a"),
                name: "photo.jpg".into(),
                length: 4096,
            },
            Operation::Extract {
                directory: path("/a"),
                name: "photos.zip".into(),
                new_name: "photos".into(),
            },
            Operation::Compress {
                directory: path("/a"),
                names: vec!["b.txt".into(), "c".into()],
                new_name: "Archive.tgz".into(),
            },
            Operation::Survey {
                directory: path("/a"),
                names: vec!["b.txt".into(), "c".into()],
                destination: path("/d"),
                moving: false,
                home: path("/Users/you"),
            },
            Operation::Transfer {
                directory: path("/a"),
                names: vec!["b.txt".into()],
                destination: path("/d"),
                moving: true,
                home: path("/Users/you"),
            },
            Operation::Search {
                directory: path("/a"),
                text: "Error: [a-z]+".into(),
                looks_in: SearchIn::Content,
                reads_as: SearchAs::Regex,
            },
            Operation::Search {
                directory: path("/a"),
                text: "notes".into(),
                looks_in: SearchIn::Names,
                reads_as: SearchAs::Exact,
            },
            Operation::Follow {
                file: path("/a/app.log"),
            },
            Operation::ReadText {
                file: path("/a/b.txt"),
            },
            Operation::Save {
                file: path("/a/b.txt"),
                text: "one\ntwo\n".into(),
                expected: Some(FileVersion {
                    size: 4,
                    modified_seconds: 945_672_300,
                    modified_nanoseconds: 123_456_789,
                }),
            },
            Operation::Save {
                file: path("/a/b.txt"),
                text: String::new(),
                expected: None,
            },
            Operation::Patch {
                file: path("/a/b.bin"),
                changes: vec![
                    BytesAt {
                        offset: 0,
                        bytes: vec![0, 255],
                    },
                    BytesAt {
                        offset: 4096,
                        bytes: vec![7],
                    },
                ],
                expected: Some(FileVersion {
                    size: 8192,
                    modified_seconds: 945_672_300,
                    modified_nanoseconds: 1,
                }),
            },
        ];
        for operation in operations {
            survives_json(operation);
        }
    }

    /// An `Insight` line, of a text of three bytes.
    fn an_insight_line() -> Line {
        let mut histogram = vec![0u64; 256];
        histogram[usize::from(b'a')] = 2;
        histogram[usize::from(b'\n')] = 1;
        Line::Insight {
            path: path("/a/b.txt"),
            size: 3,
            insight: Box::new(FileInsight {
                checksums: Checksums {
                    crc32: "0f3d2a1b".into(),
                    md5: "0".repeat(32),
                    sha1: "1".repeat(40),
                    sha256: "2".repeat(64),
                    sha512: "3".repeat(128),
                },
                kind: Some(ContentKind {
                    what: "a PNG image".into(),
                    usual_endings: vec!["png".into()],
                    name_fits: Some(false),
                }),
                encoding: Encoding::Utf8WithMark,
                text: Some(TextFacts {
                    lines: 1,
                    words: 1,
                    characters: 3,
                    longest_line: 2,
                    line_endings: LineEndings {
                        lf: 1,
                        crlf: 0,
                        cr: 0,
                    },
                    ends_with_line_break: true,
                    ..TextFacts::default()
                }),
                bytes: ByteFacts {
                    entropy: 0.5,
                    zeros: 0,
                    printable: 3,
                    different: 2,
                    histogram,
                },
                strip: Strip {
                    part_length: 256,
                    parts: vec![PartKind::Text, PartKind::Filler],
                },
                timeline: Some(Timeline {
                    start: 915_148_800,
                    step: 60,
                    lines: vec![3, 0, 9],
                    errors: vec![0, 0, 2],
                    dated: 12,
                    without_year: false,
                }),
                strings: Some(Strings {
                    count: 1,
                    first: vec!["a string".into()],
                }),
            }),
        }
    }

    #[test]
    fn every_line_survives_json() {
        let tree = TreeNode::Directory {
            name: "a".into(),
            bytes: 1305,
            cloud_bytes: 100,
            items: 4,
            children: vec![
                TreeNode::File {
                    name: "b".into(),
                    bytes: 5,
                    cloud_bytes: 0,
                },
                TreeNode::File {
                    name: "c".into(),
                    bytes: 100,
                    cloud_bytes: 100,
                },
                TreeNode::Rest {
                    count: 300,
                    bytes: 1200,
                    cloud_bytes: 0,
                },
            ],
        };
        let lines = vec![
            Line::Waiting { seconds: 0.25 },
            Line::Total {
                items: 12,
                bytes: 3400,
            },
            Line::Progress { items: 3, bytes: 9 },
            Line::Listing {
                path: path("/a"),
                parent: Some(path("/")),
                entries: vec![entry_of_a_directory(), entry_of_a_link()],
                writable: Some(false),
            },
            Line::Listing {
                path: path("/"),
                parent: None,
                entries: vec![],
                writable: None,
            },
            Line::FilePart {
                path: path("/a/b"),
                size: 3,
                offset: 0,
                length: 3,
                data: Base64Text::encode(b"foo"),
                version: FileVersion {
                    size: 3,
                    modified_seconds: 945_672_300,
                    modified_nanoseconds: 0,
                },
            },
            Line::Tree {
                items: 4,
                bytes: 1205,
                cloud_bytes: 100,
                cloud_files: 1,
                cloud_directories: 2,
                unreadable: 1,
                root: Box::new(tree),
                largest: vec![DatedFile {
                    path: "c".into(),
                    bytes: 100,
                    mtime: 915_148_700,
                }],
                days: vec![Day {
                    day: 10_591,
                    files: 1,
                    bytes: 100,
                    largest: vec![],
                }],
            },
            Line::Sizes {
                path: path("/a"),
                bytes: 5,
                items: vec![SizeOfItem {
                    name: "b".into(),
                    bytes: 5,
                }],
            },
            Line::Compared {
                left: path("/a"),
                right: path("/b"),
                by: ComparedBy::Date,
                comparison: Box::new(Comparison {
                    differences: vec![Difference {
                        path: "c/d.txt".into(),
                        how: HowDifferent::OnlyLeft,
                        kind: EntryKind::File,
                        items: 1,
                        left: Some(SideOfDifference {
                            bytes: 5,
                            mtime: 915_148_700.25,
                        }),
                        right: None,
                    }],
                    ..Comparison::default()
                }),
            },
            an_insight_line(),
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
            Line::Openers {
                default_app: Some(Opener {
                    id: "/Applications/Editor.app".into(),
                    name: "Editor".into(),
                }),
                apps: vec![Opener {
                    id: "/Applications/Editor.app".into(),
                    name: "Editor".into(),
                }],
                system_chooser: false,
            },
            Line::Openers {
                default_app: None,
                apps: Vec::new(),
                system_chooser: true,
            },
            Line::Opened {
                path: path("/a/b.txt"),
            },
            Line::Permissions {
                item: Box::new(ItemPermissions {
                    mode: 0o755,
                    owner: Holder {
                        id: 501,
                        name: Some("you".into()),
                    },
                    group: Holder { id: 20, name: None },
                    flags: Some(vec!["hidden".into()]),
                    access_control: Some(vec!["group:everyone deny delete".into()]),
                    extended_attributes: Some(vec![ExtendedAttribute {
                        name: "com.apple.ResourceFork".into(),
                        size: Some(300),
                        kind: AttributeKind::ResourceFork,
                    }]),
                }),
                target: None,
                runs_as: Some(Box::new(RunsAs {
                    user: Holder {
                        id: 501,
                        name: Some("you".into()),
                    },
                    groups: vec![20, 12],
                })),
            },
            Line::Assessment {
                directories: 2,
                files: 40,
                others: 1,
                bytes: 5000,
                on_disk: 4096,
                in_cloud: 3,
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
            Line::Created {
                path: path("/a/drafts"),
            },
            Line::Received {
                path: path("/a/photo.jpg"),
            },
            Line::Extracted {
                path: path("/a/photos"),
            },
            Line::Compressed {
                path: path("/a/Archive.tgz"),
                bytes: 52_400_000,
            },
            Line::Downloads {
                downloads: vec![
                    Download {
                        token: "0123456789abcdef".into(),
                        sent: 4096,
                        total: 9000,
                        state: DownloadState::Sending,
                    },
                    Download {
                        token: "fedcba9876543210".into(),
                        sent: 9000,
                        total: 9000,
                        state: DownloadState::Whole,
                    },
                    Download {
                        token: "00112233445566778899".into(),
                        sent: 12,
                        total: 9000,
                        state: DownloadState::Broken {
                            error: "the browser stopped taking it".into(),
                        },
                    },
                ],
            },
            Line::Survey {
                directories: 2,
                files: 40,
                links: 1,
                aliases: 1,
                bytes: 4096,
                by_renaming: false,
                same_disk: false,
                needed: 8192,
                available: Some(65536),
                refused: vec![Finding {
                    what: "1 file has more than one name".into(),
                    count: 1,
                    examples: vec!["c/linked.txt".into()],
                }],
                warned: Vec::new(),
            },
            Line::Transferred {
                done: 1,
                kept: vec![Kept {
                    name: "c".into(),
                    reason: "it is not there any more".into(),
                }],
            },
            Line::Text {
                path: path("/a/b.txt"),
                text: "one\n".into(),
                version: FileVersion {
                    size: 4,
                    modified_seconds: 945_672_300,
                    modified_nanoseconds: 123_456_789,
                },
            },
            Line::Saved {
                path: path("/a/b.txt"),
                version: FileVersion {
                    size: 8,
                    modified_seconds: 945_672_301,
                    modified_nanoseconds: 0,
                },
                written: Written::SwappedIn,
            },
            Line::Followed {
                change: None,
                offset: 120,
                size: 126,
                data: Base64Text::encode(b"added\n"),
            },
            Line::Followed {
                change: Some(FollowChange::Replaced),
                offset: 0,
                size: 0,
                data: Base64Text::encode(b""),
            },
            Line::Hit {
                path: path("/a/notes.md"),
                kind: EntryKind::File,
                place: None,
            },
            Line::Hit {
                path: path("/a/b.txt"),
                kind: EntryKind::File,
                place: Some(Box::new(HitPlace {
                    line: 12,
                    before: "the disk said ".into(),
                    matched: "Error: full".into(),
                    after: " and stopped".into(),
                })),
            },
            Line::Searched {
                engine: SearchEngine::Ripgrep,
                searched: 40,
                unread: 1,
                hits: 2,
                cut_short: false,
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
            FailureKind::ChangedMeanwhile,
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
                bytes: 1200,
                cloud_bytes: 0,
            }),
            r#"{"rest":300,"s":1200}"#
        );
        assert_eq!(
            json(&TreeNode::File {
                name: "a".into(),
                bytes: 5,
                cloud_bytes: 0,
            }),
            r#"{"n":"a","s":5}"#
        );
        // What is in the cloud is said only when something is.
        assert_eq!(
            json(&TreeNode::File {
                name: "a".into(),
                bytes: 5,
                cloud_bytes: 5,
            }),
            r#"{"n":"a","s":5,"cloud":5}"#
        );
        assert!(json(&entry_of_a_directory()).contains(r#""kind":"dir""#));
        assert!(json(&Line::error(FailureKind::NotARegularFile, "x"))
            .contains(r#""kind":"not_a_regular_file""#));
    }

    #[test]
    fn absent_values_are_null() {
        assert!(json(&entry_of_a_directory()).contains(r#""size":null"#));
        // When an item was made, and a link's own times, as the page reads them. An entry
        // that has none of the two says nothing about it.
        assert!(json(&entry_of_a_directory()).contains(r#""created":915148700.25"#));
        assert!(!json(&entry_of_a_directory()).contains("link_times"));
        assert!(!json(&entry_of_a_directory()).contains("link_path"));
        assert!(json(&entry_of_a_link()).contains(r#""link_path":"/Users/you/docs""#));
        assert!(json(&entry_of_a_link())
            .contains(r#""link_times":{"mtime":915149000.0,"created":915149000.0}"#));
        let root_listing = Line::Listing {
            path: path("/"),
            parent: None,
            entries: vec![],
            writable: None,
        };
        assert!(json(&root_listing).contains(r#""parent":null"#));
        assert!(!json(&root_listing).contains("writable"));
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
        let follow = Operation::Follow {
            file: path("/a/app.log"),
        };
        assert_eq!(follow.place(), path("/a"));
        let list = Operation::List {
            directory: path("/a"),
        };
        assert_eq!(list.place(), path("/a"));
        let reveal = Operation::Reveal {
            path: path("/a/b.txt"),
        };
        assert_eq!(reveal.place(), path("/a"));
        let open = Operation::Open {
            path: path("/a/b.txt"),
            with: OpenWith::Default,
        };
        assert_eq!(open.place(), path("/a"));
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
            (Line::Total { items: 0, bytes: 0 }, false),
            (header, false),
            (
                Line::Hit {
                    path: path("/a/b"),
                    kind: EntryKind::File,
                    place: None,
                },
                false,
            ),
            (
                Line::Searched {
                    engine: SearchEngine::Grep,
                    searched: 0,
                    unread: 0,
                    hits: 0,
                    cut_short: false,
                },
                true,
            ),
            (
                Line::Followed {
                    change: None,
                    offset: 0,
                    size: 0,
                    data: Base64Text::encode(b""),
                },
                false,
            ),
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
            (
                Line::Transferred {
                    done: 0,
                    kept: Vec::new(),
                },
                true,
            ),
            (an_insight_line(), true),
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
