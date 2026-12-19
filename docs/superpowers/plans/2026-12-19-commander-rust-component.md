# Commander as a Rust Component — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the Commander out of the Rainbox web app into `source/commander/`, a standalone component whose backend is one Rust program, and make Rainbox host it.

**Architecture:** `commander serve` takes HTTP requests and never reads the browsed disk. Each disk operation is a child process, `commander worker`, that reads one typed `Operation` from standard input and writes typed `Line`s; the server relays them, adds `waiting` lines, and kills the worker when the page closes the request. A host forwards one path prefix to the server's Unix socket.

**Tech Stack:** Rust (standard library, `serde`, `serde_json`, `tiny_http`), plain browser JavaScript, a thin Flask forwarder in Rainbox.

**Spec:** `docs/superpowers/specs/2026-12-19-commander-rust-component-design.md`. Read it first; this plan does not repeat its rules.

**Branch:** `commander-rust`, created from `main` before Task 1. One commit per task at least; never amend. Before any push, re-read `git log -p origin/main..HEAD` for personal data.

## Global Constraints

- Dependencies, exactly: `serde = "=1.0.230"` with `derive`, `serde_json = "=1.0.157"`, `tiny_http = "=0.12.0"` with `default-features = false`. Nothing else. `Cargo.lock` committed; every cargo command in this plan runs with `--locked` after Task 1.
- `#![forbid(unsafe_code)]` in `src/main.rs`.
- `tiny_http` is named only in `src/server/http.rs`.
- No one-letter names: not for variables, parameters, closure parameters or fields. Wire names such as `n`, `s`, `c`, `k` appear only in `#[serde(rename = "…")]`.
- A doc comment on every module, type and function, saying what it does. Comments describe how it works now, never how it used to.
- A path is an `AbsolutePath`, a kind is an enum. No function that opens a file takes a `&str`.
- The server process never calls a function that reads the browsed disk (`std::fs` on a request's path, `canonicalize`, `metadata`). Only `src/worker/` does.
- No `unwrap` or `expect` on anything a request or the disk can cause; failures are `Line::Error` values.
- macOS and Linux. No Windows code paths.
- Error messages are plain sentences in the voice of today's (`cannot open PATH: REASON`).
- Dates in tests and examples are in 1999. No real names or home paths; use `/Users/you`.
- `cargo fmt --check` and `cargo clippy --locked -- -D warnings` are clean at every commit.

## Review Focus

Inputs the spec implies and no task would otherwise test. Each has its test in the task named.

1. **A directory with 20,000 entries** — all are listed, in one `listing` line, within a few seconds (Task 2).
2. **Names with a space, `+`, `%`, `#`, `?` and a non-ASCII letter** — listed, read through `/api/file`, and served through `/files/` (Tasks 6 and 7).
3. **Range forms a browser sends** — `bytes=4-6`, `bytes=4-`, `bytes=-3`, a range past the end (416), an empty file (Tasks 3 and 7).
4. **Starting where something is already there** — a socket file left by a server that died is replaced; one that a live server holds, or a port in use, ends the program with one clear line and a non-zero exit (Task 4).
5. **A directory that cannot be read, and an entry that vanishes while it is listed** — `permission_denied` for the first; the second is listed without size and time, as today (Task 2).

## File Structure

As drawn in the spec under "The component". In addition:

- `source/commander/.gitignore` — `/target`
- `source/commander/tests/common/mod.rs` — starts the built program for a test and talks HTTP to it
- `source/commander/web/index.html` — the page by itself
- `source/commander/web/vendor/VERSIONS` — each vendored file, its version, where it came from, its SHA-256
- `source/services/commander_host.py` — Rainbox: builds, starts and reaches the server
- `source/webapp/commander_views.py` — Rainbox: the page with navigation, and the forwarder

Removed in Task 10: `source/webapp/commander_api.py`, `source/services/dirsize.py`, `source/native/dirsize/`, `source/static/commander.js`, `source/static/commander-treemap.js`. `source/notes/commander-design.md` moves in Task 11.

---

### Task 1: The package, paths and the protocol

**Files:**
- Create: `source/commander/Cargo.toml`, `Cargo.lock`, `.gitignore`, `src/main.rs`, `src/path.rs`, `src/protocol.rs`, `src/base64.rs`, `src/content_type.rs`

**Interfaces:**
- Produces:

```rust
// path.rs — always absolute, always UTF-8, `.` and `..` resolved by the text alone
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AbsolutePath { /* private */ }
pub enum PathRefused { ContainsZeroByte, NotAbsolute, HomeUnknown }   // implements Display
impl AbsolutePath {
    pub fn from_request(text: &str, home: &AbsolutePath) -> Result<AbsolutePath, PathRefused>;
    pub fn home_from_environment() -> Result<AbsolutePath, PathRefused>;   // $HOME
    pub fn parent(&self) -> Option<AbsolutePath>;                           // None at "/"
    pub fn file_name(&self) -> Option<&str>;
    pub fn is_inside(&self, directory: &AbsolutePath) -> bool;              // itself or below, by the text
    pub fn as_path(&self) -> &std::path::Path;
    pub fn as_str(&self) -> &str;
}

// protocol.rs — Operation, RequestedRange, Line, FailureKind, Entry as in the spec, plus:
pub const MAX_PART: u64 = 256 * 1024;
pub enum EntryKind { Dir, File, Other }                 // "dir" | "file" | "other"
pub struct ByteRange { pub first: u64, pub last: u64 }  // inclusive
pub enum TreeNode {                                     // #[serde(untagged)]; wire names n, s, c, k, rest
    Directory { name: String, bytes: u64, items: u64, children: Vec<TreeNode> },
    File { name: String, bytes: u64 },
    Rest { count: u64, bytes: u64 },
}
// Line gains the variant the byte operations start with:
//   FileHeader { size: u64, range: Option<ByteRange>, file_name: String }   -> {"type":"file_header",…}
//   `file_name` is the name of the file that is sent (for a directory of a running page, "index.html")
impl Operation { pub fn place(&self) -> AbsolutePath; } // its directory; for a file, the directory it is in
impl Line {
    pub fn error(kind: FailureKind, message: impl Into<String>) -> Line;
    pub fn is_last(&self) -> bool;                       // everything but Waiting, Progress, FileHeader
}
pub fn write_line(output: &mut dyn std::io::Write, line: &Line) -> std::io::Result<()>;  // JSON, '\n', flush

// base64.rs
pub struct Base64Text(String);                           // serializes as a plain string
impl Base64Text { pub fn encode(bytes: &[u8]) -> Base64Text; }

// content_type.rs
pub fn content_type(file_name: &str) -> &'static str;    // by extension, any case; else application/octet-stream
```

- [ ] **Step 1: Create the package.** `cargo init --name commander --vcs none` in `source/commander/`, edition 2021, the three pinned dependencies, `[profile.release] panic = "abort"`. `main.rs` declares the modules and prints a usage line. Run `cargo build`, which writes `Cargo.lock`; commit both.

- [ ] **Step 2: Write the failing tests** (unit tests in each file):

```rust
// path.rs
fn home() -> AbsolutePath { AbsolutePath::from_request("/Users/you", &root()).unwrap() }
#[test] fn empty_is_home()            { assert_eq!(from("").as_str(), "/Users/you"); }
#[test] fn tilde_is_expanded()        { assert_eq!(from("~/notes").as_str(), "/Users/you/notes"); }
#[test] fn dots_are_resolved_by_text(){ assert_eq!(from("/a/./b/../c/").as_str(), "/a/c"); }
#[test] fn cannot_climb_above_root()  { assert_eq!(from("/../..").as_str(), "/"); }
#[test] fn root_has_no_parent()       { assert!(from("/").parent().is_none()); }
#[test] fn zero_byte_is_refused()     { assert!(matches!(try_from("/a\0b"), Err(PathRefused::ContainsZeroByte))); }
#[test] fn relative_is_refused()      { assert!(matches!(try_from("a/b"), Err(PathRefused::NotAbsolute))); }
#[test] fn inside_is_by_whole_names() { assert!(from("/a/b").is_inside(&from("/a"))); assert!(!from("/ab").is_inside(&from("/a"))); }
#[test] fn json_refuses_what_from_request_refuses() { assert!(serde_json::from_str::<AbsolutePath>("\"a/../b\"").is_err()); }

// protocol.rs
#[test] fn every_operation_survives_json()   // one value of each variant: to_string, from_str, assert_eq
#[test] fn every_line_survives_json()        // the same for Line
#[test] fn wire_shapes_are_the_pages() {
    // exact text the page depends on
    assert_eq!(json(&Line::Waiting { seconds: 0.25 }), r#"{"type":"waiting","seconds":0.25}"#);
    assert_eq!(json(&TreeNode::Rest { count: 300, bytes: 1200 }), r#"{"rest":300,"s":1200}"#);
    assert_eq!(json(&TreeNode::File { name: "a".into(), bytes: 5 }), r#"{"n":"a","s":5}"#);
    assert!(json(&entry_of_a_directory()).contains(r#""kind":"dir""#));
    assert!(json(&Line::error(FailureKind::NotARegularFile, "x")).contains(r#""kind":"not_a_regular_file""#));
}
#[test] fn a_files_place_is_its_directory()  // ReadPart /a/b.txt -> /a ; List /a -> /a

// base64.rs — "", "f", "fo", "foo", "foob", "fooba", "foobar" -> "", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy"; and all 256 byte values round-trip through a decoder written in the test

// content_type.rs
#[test] fn types_browsers_play() {
    for (name, kind) in [("a.m4a","audio/mp4"),("a.WAV","audio/wav"),("a.mp3","audio/mpeg"),("a.mov","video/mp4"),
                         ("a.webm","video/webm"),("a.png","image/png"),("a.svg","image/svg+xml"),("s.css","text/css"),
                         ("app.mjs","text/javascript"),("p.html","text/html"),("x","application/octet-stream")] {
        assert_eq!(content_type(name), kind);
    }
}
```

- [ ] **Step 3: Run** `cargo test --locked` — expect failures to compile.
- [ ] **Step 4: Implement** the four modules. `Operation`, `Line`, `FailureKind`, `Entry`, `RequestedRange` are copied from the spec; derive `Debug, Clone, PartialEq` on all of them. The content-type table also covers: `htm js json txt md xml pdf wasm apng jpg jpeg gif webp avif bmp ico tif tiff heic jxl aac ogg oga opus flac aif aiff weba mp4 m4v ogv mkv woff woff2 ttf otf`.
- [ ] **Step 5: Run** `cargo test --locked`, `cargo fmt --check`, `cargo clippy --locked -- -D warnings` — all clean.
- [ ] **Step 6: Commit** — `Commander: the package, paths and the protocol`

---

### Task 2: The worker: list and read

**Files:**
- Create: `src/worker/mod.rs`, `src/worker/list.rs`, `src/worker/read_part.rs`, `tests/common/mod.rs`, `tests/worker.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: `Operation`, `Line`, `write_line`, `AbsolutePath`, `Base64Text` (Task 1).
- Produces:

```rust
// worker/mod.rs
pub fn run(input: &mut dyn BufRead, output: &mut dyn Write) -> ExitCode;   // one Operation in, lines out; exit 0 after a result, 1 after an Error
pub fn failure_from(error: &std::io::Error, what: &str, path: &AbsolutePath) -> Line;  // kind from ErrorKind, "cannot WHAT PATH: REASON"
// worker/list.rs
pub fn list(directory: &AbsolutePath) -> Line;          // Listing or Error
// worker/read_part.rs
pub fn read_part(file: &AbsolutePath, offset: u64) -> Line;   // FilePart or Error

// tests/common/mod.rs
pub fn fresh_directory(test_name: &str) -> PathBuf;     // empty, under std::env::temp_dir(), removed first if it exists
pub fn run_worker(operation: &Operation) -> Vec<Line>;  // runs env!("CARGO_BIN_EXE_commander") worker
```

`main.rs`: `commander worker` calls `worker::run` on locked standard input and output. An unknown first word prints usage to standard error and exits 2.

- [ ] **Step 1: Write the failing tests** in `tests/worker.rs`, each through `run_worker`:

```rust
#[test] fn list_has_directories_first_then_files_in_name_order()
    // make: dir "b", dir "A", file "c.txt" (5 bytes), file "B.txt", file ".hidden"
    // names == ["A", "b", ".hidden", "B.txt", "c.txt"]; kinds dir,dir,file,file,file; c.txt size Some(5), a dir's size None; mtime Some
#[test] fn root_has_no_parent()                 // List "/" -> parent None, path "/"
#[test] fn links_report_their_target()          // link -> dir: kind dir, link Some(target), broken false;
                                                // link -> "missing": kind other, link Some("missing"), broken true
#[test] fn a_path_that_cannot_be_listed_is_an_error()
    // a file: kind NotADirectory; a missing path: NotFound; error text starts "cannot open " and holds the path
#[test] fn a_directory_without_permission_is_permission_denied()   // chmod 000; skip when running as root
#[test] fn twenty_thousand_entries_are_listed() // 20_000 empty files; entries.len() == 20_000; under 5 s
#[test] fn file_is_read_in_parts()
    // 300_000 bytes of a repeating pattern: part at 0 has length 262_144, size 300_000;
    // part at 262_144 has length 37_856; part at 300_000 has length 0; data decodes to the same bytes
#[test] fn only_regular_files_are_read()        // a directory and a named pipe (made with `mkfifo`): NotARegularFile, within 2 s
#[test] fn a_bad_operation_is_an_error_line()   // standard input "not json\n" -> one Error of kind Other, exit code 1
```

- [ ] **Step 2: Run** `cargo test --locked --test worker` — expect FAIL.
- [ ] **Step 3: Implement.** `list` follows today's `_entry` in `webapp/commander_api.py` rule for rule, including an entry that vanishes mid-listing (kept, with no size and no time). Sort key: `(kind != Dir, name.to_lowercase(), name)`. Names that are not UTF-8 are listed with `to_string_lossy`. `read_part` asks `metadata` (which follows links) and refuses anything but a regular file before it opens.
- [ ] **Step 4: Run** the tests, fmt, clippy — clean.
- [ ] **Step 5: Commit** — `Commander: a worker that lists a directory and reads part of a file`

---

### Task 3: The worker: sending a file, a running page's file, and whether a page may run

**Files:**
- Create: `src/worker/send_file.rs`, `src/worker/resolve_page.rs`
- Modify: `src/worker/mod.rs`, `tests/common/mod.rs`, `tests/worker.rs`

**Interfaces:**
- Produces:

```rust
// worker/send_file.rs — write a FileHeader line and then the bytes, or one Error line
pub fn send_file(file: &AbsolutePath, range: Option<RequestedRange>, output: &mut dyn Write) -> ExitCode;
pub fn send_run_file(folder: &AbsolutePath, url_path: &str, range: Option<RequestedRange>, output: &mut dyn Write) -> ExitCode;
pub fn resolve_range(range: RequestedRange, size: u64) -> Option<ByteRange>;   // None: the file has no such part
pub fn file_of_running_page(folder: &AbsolutePath, url_path: &str) -> Option<PathBuf>;
// worker/resolve_page.rs
pub fn resolve_page(file: &AbsolutePath, home: &AbsolutePath) -> Line;          // Page or Error(NotRunnable)
// tests/common/mod.rs
pub fn run_worker_for_bytes(operation: &Operation) -> (Line, Vec<u8>);          // the first line, then everything after it
```

`url_path` arrives percent-decoded, split on `/` by the server (Task 8); the worker treats it as names.

- [ ] **Step 1: Write the failing tests:**

```rust
// unit, send_file.rs
#[test] fn ranges() {
    assert_eq!(resolve_range(FromTo { first: 4, last: 6 }, 10), Some(ByteRange { first: 4, last: 6 }));
    assert_eq!(resolve_range(FromTo { first: 4, last: 99 }, 10), Some(ByteRange { first: 4, last: 9 }));
    assert_eq!(resolve_range(From { first: 4 }, 10), Some(ByteRange { first: 4, last: 9 }));
    assert_eq!(resolve_range(Last { count: 3 }, 10), Some(ByteRange { first: 7, last: 9 }));
    assert_eq!(resolve_range(Last { count: 99 }, 10), Some(ByteRange { first: 0, last: 9 }));
    assert_eq!(resolve_range(From { first: 10 }, 10), None);
    assert_eq!(resolve_range(FromTo { first: 6, last: 4 }, 10), None);
    assert_eq!(resolve_range(Last { count: 0 }, 10), None);
    assert_eq!(resolve_range(From { first: 0 }, 0), None);
}

// tests/worker.rs
#[test] fn a_file_is_sent_whole_or_in_a_range()
    // "0123456789" in "digits.txt": no range -> FileHeader{size:10, range:None, file_name:"digits.txt"} + all bytes;
    // FromTo{4,6} -> range Some{4,6} + b"456"; From{10} -> Error RangeNotSatisfiable, no bytes; an empty file -> size 0, no bytes
#[test] fn only_a_regular_file_is_sent()        // directory, missing: NotARegularFile / NotFound
#[test] fn a_running_page_gets_the_files_of_its_folder()
    // the fixture of today's `running` in webapp/test_commander.py; "my page.html", "app.mjs" are sent; "sub/" sends sub/index.html with file_name "index.html"
#[test] fn a_running_page_gets_nothing_else()
    // each is Error(NotFound): ".env", ".git/config", "leak.txt" (link to a file outside), "leakdir/outside.txt",
    // "../outside.txt", "missing", "" (the folder has no index.html), "a\0b"
#[test] fn a_page_may_run_from_a_folder_of_its_own()   // Page { folder: the real path of the folder, name: "my page.html" }
#[test] fn a_page_in_the_home_directory_does_not_run() // home = D/home: p.html in D and in D/home -> NotRunnable, message holds "every file under it"
#[test] fn only_an_html_page_runs()                    // a.txt, missing.html, a directory -> NotRunnable; "P.HTM" runs
```

- [ ] **Step 2: Run** — expect FAIL.
- [ ] **Step 3: Implement,** following `_run_file` and `commander_run_route` in `webapp/commander_api.py` rule for rule: no part of the path may begin with `.` or hold a zero byte; the real path (`canonicalize`) must stay inside the real path of the folder; a directory means its `index.html`. `Page.folder` is the canonical folder, which must be UTF-8 or the page is `NotRunnable`. Bytes are copied in 64 KiB pieces; a write that fails ends the worker quietly.
- [ ] **Step 4: Run** tests, fmt, clippy — clean.
- [ ] **Step 5: Commit** — `Commander: a worker that sends files, and decides whether a page may run`

---

### Task 4: The server: taking requests, writing answers, the page's files

**Files:**
- Create: `src/server/mod.rs`, `src/server/http.rs`, `src/server/options.rs`, `src/server/static_files.rs`, `web/index.html`, `tests/http.rs`
- Modify: `src/main.rs`, `tests/common/mod.rs`
- Copy unchanged for now: `source/static/commander.js` → `web/commander.js`, `source/static/commander-treemap.js` → `web/commander-treemap.js` (Task 9 changes them; the originals stay until Task 10)

**Interfaces:**
- Produces:

```rust
// server/options.rs
pub enum ListenOn { Loopback(SocketAddr), Socket(PathBuf) }
pub struct Limits { pub header: Duration, pub bytes: Duration }   // 10 s and 30 s; COMMANDER_HEADER_LIMIT_MS / COMMANDER_BYTES_LIMIT_MS
pub struct ServeOptions {
    pub listen_on: ListenOn,
    pub base_path: String,                 // "" or "/commander": begins with '/', no '/' at the end
    pub allowed_hosts: Vec<String>,        // lower case; default localhost, 127.0.0.1, [::1]
    pub exit_with_parent: bool,
    pub web_directory: Option<PathBuf>,
    pub worker_program: PathBuf,           // COMMANDER_WORKER, else std::env::current_exe()
    pub limits: Limits,
}
impl ServeOptions { pub fn parse(arguments: &[String]) -> Result<ServeOptions, String>; }

// server/http.rs
pub enum Method { Get, Head, Post, Other }
pub struct IncomingRequest { /* wraps tiny_http::Request */ }
impl IncomingRequest {
    pub fn method(&self) -> Method;
    pub fn path(&self) -> &str;                              // as sent, still percent-encoded, without the query
    pub fn path_names(&self) -> Option<Vec<String>>;         // split on '/', each part percent-decoded; None if not UTF-8
    pub fn query_value(&self, name: &str) -> Option<String>; // percent-decoded, '+' is a space
    pub fn has_query_name(&self, name: &str) -> bool;
    pub fn header(&self, name: &str) -> Option<&str>;        // name in any case
    pub fn host_name(&self) -> Option<String>;               // the Host header without its port, lower case, no dot at the end
    pub fn peer_is_loopback(&self) -> Option<bool>;          // None on a Unix socket
    pub fn read_body(&mut self, at_most: usize) -> std::io::Result<Vec<u8>>;
    pub fn answer(self, head: AnswerHead) -> std::io::Result<AnswerBody>;   // status line and headers, sent at once
}
pub enum BodyLength { Known(u64), InLines, Nothing }         // InLines: Transfer-Encoding: chunked
pub struct AnswerHead { pub status: u16, pub headers: Vec<(&'static str, String)>, pub length: BodyLength }
pub struct AnswerBody { /* the raw writer */ }
impl AnswerBody {
    pub fn write_line(&mut self, line: &[u8]) -> std::io::Result<()>;    // one chunk, flushed; `line` ends in '\n'
    pub fn write_bytes(&mut self, bytes: &[u8]) -> std::io::Result<()>;  // for Known
    pub fn finish(self) -> std::io::Result<()>;                          // the last chunk for InLines; flush
}
pub struct Listener { /* tiny_http::Server */ }
impl Listener {
    pub fn bind(listen_on: &ListenOn) -> Result<Listener, String>;
    pub fn next_request(&self) -> std::io::Result<IncomingRequest>;
}
pub fn answer_with_text(request: IncomingRequest, status: u16, content_type: &str, text: &str);
pub fn answer_with_error(request: IncomingRequest, status: u16, kind: FailureKind, message: &str);  // one Error line, application/x-ndjson

// server/static_files.rs
pub struct StaticFiles { /* embedded with include_bytes!, or read from web_directory */ }
impl StaticFiles {
    pub fn new(web_directory: Option<PathBuf>) -> StaticFiles;
    pub fn answer(&self, request: IncomingRequest, name: &str);   // 200 with ETag and Cache-Control: no-cache; 304 on If-None-Match; 404
    pub fn answer_page(&self, request: IncomingRequest, base_path: &str);   // index.html with {{base}} replaced
}

// server/mod.rs
pub fn serve(options: ServeOptions) -> ExitCode;   // one thread for each request

// tests/common/mod.rs
pub struct TestServer { /* the child and its socket path; Drop kills it */ }
impl TestServer {
    pub fn start() -> TestServer;                                       // --socket in a fresh directory, --exit-with-parent
    pub fn start_with(arguments: &[&str], environment: &[(&str, &str)]) -> TestServer;
    pub fn get(&self, path: &str) -> TestAnswer;                        // Host: localhost, Connection: close
    pub fn request(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> TestAnswer;
    pub fn open(&self, path: &str) -> OpenAnswer;                       // for answers read a line at a time
    pub fn process_id(&self) -> u32;
}
pub struct TestAnswer { pub status: u16, pub headers: Vec<(String, String)>, pub body: Vec<u8> }   // chunks already joined
impl TestAnswer { pub fn header(&self, name: &str) -> Option<&str>; pub fn lines(&self) -> Vec<Line>; pub fn last_line(&self) -> Line; }
impl OpenAnswer { pub fn status(&self) -> u16; pub fn next_line(&mut self, within: Duration) -> Option<Line>; pub fn close(self); }
pub fn is_alive(process_id: u32) -> bool;                               // `kill -0`
```

`web/index.html` is the page by itself: a doctype, a title, `<link rel="stylesheet" href="{{base}}/static/commander.css">`, `<div id="commander"></div>`, `<script src="{{base}}/static/commander.js"></script>`, and `html,body{height:100%;margin:0}`.

- [ ] **Step 1: Write the failing tests** in `tests/http.rs`:

```rust
#[test] fn the_page_and_its_files_are_served()
    // GET / -> 200 text/html, holds `id="commander"` and `/static/commander.js`
    // GET /static/commander.js -> 200 text/javascript, has ETag, Cache-Control: no-cache; again with If-None-Match -> 304
    // GET /static/missing.js, GET /static/../Cargo.toml, GET /nowhere -> 404
#[test] fn a_base_path_is_where_everything_lives()
    // --base-path /commander: GET /commander/ -> 200 and the page names /commander/static/commander.js;
    // GET /commander/static/commander.js -> 200; GET /static/commander.js -> 404
#[test] fn the_server_ends_when_its_parent_closes_standard_input()   // drop the pipe; within 2 s is_alive is false
#[test] fn a_socket_file_left_behind_is_replaced()
    // start, kill -9, start again on the same path -> answers
#[test] fn a_socket_in_use_is_refused()
    // a second server on the same live path exits non-zero and says "is already in use" on standard error
#[test] fn the_socket_is_only_its_owners()          // file mode & 0o777 == 0o600
#[test] fn listen_takes_only_loopback()             // --listen 0.0.0.0:0 exits non-zero: "only a loopback address"
#[test] fn a_loopback_port_answers()
    // --listen 127.0.0.1:0: the first line on standard error is "listening on http://127.0.0.1:PORT/"; GET / on that port -> 200
#[test] fn options_are_checked()                    // both --listen and --socket, neither, --base-path "x", an unknown option: non-zero with a line that names it
```

Unit tests in `http.rs` for the pure parts: `path_names` on `/files/a%20b/c%2Fd` → `["files","a b","c/d"]`; `query_value` on `?path=%2Fa+b%2B%25` → `/a b+%`; a path that decodes to invalid UTF-8 → `None`; `host_name` for `LocalHost:5000`, `[::1]:5000`, `a.localhost.` → `localhost`, `[::1]`, `a.localhost`.

- [ ] **Step 2: Run** — expect FAIL.
- [ ] **Step 3: Implement.**
  - `Listener::bind` for a socket: if the path exists, try to connect to it; a refused connection means nobody listens, so remove it. Bind a `std::os::unix::net::UnixListener`, set its file to mode 0600, hand it to `tiny_http::Server::from_listener(listener, None)`.
  - `answer` takes the request's raw writer with `into_writer()` and writes `HTTP/1.1 STATUS REASON`, `Date`, the headers, and `Content-Length` or `Transfer-Encoding: chunked`, then flushes. A HEAD request gets the head and an `AnswerBody` that drops what is written to it.
  - `--exit-with-parent`: a thread reads standard input to its end and calls `std::process::exit(0)`. (Task 6 makes it call `Operations::kill_all` first.)
  - `serve` writes `listening on ADDRESS` to standard error once it can take requests: `http://127.0.0.1:PORT/` or the socket's path.
  - Percent-decoding is written here; there is no crate for it.
  - `StaticFiles` embeds the files of `web/` that exist now (`index.html`, `commander.js`, `commander-treemap.js`); Task 9 adds the rest to its list.
- [ ] **Step 4: Run** tests, fmt, clippy — clean.
- [ ] **Step 5: Commit** — `Commander: a server that answers with the page and its files`

---

### Task 5: Who may ask, and the routes

**Files:**
- Create: `src/server/access.rs`, `src/server/route.rs`
- Modify: `src/server/mod.rs`, `tests/http.rs`

**Interfaces:**
- Produces:

```rust
// server/access.rs
pub struct Asker<'a> { pub host_name: Option<&'a str>, pub sec_fetch_site: Option<&'a str>, pub peer_is_loopback: Option<bool> }
pub enum Verdict { Allowed, RunHost { token: String }, Refused(&'static str) }
pub fn judge(asker: &Asker, allowed_hosts: &[String]) -> Verdict;
pub const REFUSAL: &str = "files are only shown to a browser that the Commander's host allows";

// server/route.rs
pub enum Route { Page, StaticFile, ApiList, ApiFile, ApiTreemap, ApiRun, File }
impl Route {
    pub const ALL: [Route; 7];
    pub fn method(&self) -> Method;                       // ApiRun is Post; the rest Get (Head is answered wherever Get is)
    pub fn find(names_below_base: &[String]) -> Option<Route>;
}
```

`judge`, in this order: a host name ending in `.localhost` is `RunHost` with what precedes `.localhost` stripped of a leading `run-` (the token may be unknown; Task 8 answers 404), unless `peer_is_loopback == Some(false)`, which is `Refused`. Otherwise `Refused` when `peer_is_loopback == Some(false)`, when the host name is missing or not in `allowed_hosts`, or when `sec_fetch_site` is anything but absent, `same-origin` or `none`.

- [ ] **Step 1: Write the failing tests:**

```rust
// access.rs, unit — a table: (host, site, peer) -> verdict
//   ("localhost", None, None) Allowed            ("127.0.0.1", Some("same-origin"), Some(true)) Allowed
//   ("[::1]", Some("none"), None) Allowed        ("evil.example", None, None) Refused
//   (None, None, None) Refused                   ("localhost", Some("cross-site"), None) Refused
//   ("localhost", Some("same-site"), None) Refused   ("localhost", None, Some(false)) Refused
//   ("run-abc.localhost", Some("cross-site"), None) RunHost{"abc"}   ("x.localhost", None, None) RunHost{"x"}
//   ("run-abc.localhost", None, Some(false)) Refused
// route.rs, unit
#[test] fn the_api_takes_no_writes() { for route in Route::ALL { if !matches!(route, Route::ApiRun) { assert!(matches!(route.method(), Method::Get)); } } }
#[test] fn routes_are_found()  // [""]->Page, ["static","x.js"]->StaticFile, ["api","list"]->ApiList, ["files","a","b"]->File, ["api","nope"]->None

// tests/http.rs
#[test] fn files_are_only_for_an_allowed_browser()
    // GET /api/list?path=/ with Host evil.example -> 403; with Sec-Fetch-Site: cross-site -> 403; the body is one Error line
    // --allowed-host router.example: Host router.example -> not 403; Host localhost -> 403
#[test] fn a_wrong_method_is_refused()   // POST /api/list -> 405; GET /api/run -> 405; PUT / -> 405
```

- [ ] **Step 2: Run** — expect FAIL.
- [ ] **Step 3: Implement.** `server/mod.rs` judges every request first, then strips the base path, finds the route, checks the method (405 with `Allow`), and dispatches. `ApiList`, `ApiFile`, `ApiTreemap`, `ApiRun`, `File` and `RunHost` answer 501 until their tasks.
- [ ] **Step 4: Run** tests, fmt, clippy — clean.
- [ ] **Step 5: Commit** — `Commander: who may ask, and the table of routes`

---

### Task 6: Operations: a worker for each request, waiting, stopping

**Files:**
- Create: `src/server/operation.rs`, `src/server/stuck.rs`
- Modify: `src/server/mod.rs`, `tests/http.rs`

**Interfaces:**
- Consumes: `Operation::place`, `Line`, `IncomingRequest::answer`, `AnswerBody`, `ServeOptions.worker_program`.
- Produces:

```rust
// server/stuck.rs — pure; the caller says what time it is
pub const STUCK_AFTER: Duration = Duration::from_millis(500);
pub const MAX_STUCK: usize = 32;
pub struct StuckWorkers { /* (worker id, place, when it was killed) */ }
impl StuckWorkers {
    pub fn killed(&mut self, worker_id: u32, place: AbsolutePath, now: Instant);
    pub fn exited(&mut self, worker_id: u32);
    pub fn blocking(&self, place: &AbsolutePath, now: Instant) -> Option<&AbsolutePath>;  // a stuck worker's place that is `place` itself
    pub fn count(&self, now: Instant) -> usize;                                            // those past STUCK_AFTER
}

// server/operation.rs
pub const WAITING_EVERY: Duration = Duration::from_millis(250);
pub const MAX_OPERATIONS: usize = 64;
pub enum Waited<Value> { Got(Value), Silent, Ended }
pub struct Operations { /* the worker program, the count of open operations, StuckWorkers, the reaper */ }
impl Operations {
    pub fn new(worker_program: PathBuf) -> Arc<Operations>;
    pub fn start(self: &Arc<Self>, operation: &Operation) -> Result<RunningWorker, Line>;   // Err: Error of kind Busy or Stuck
    pub fn kill_all(&self);                                                                  // for --exit-with-parent
}
pub struct RunningWorker { /* the child, a reading thread, a channel, bytes not yet handed out */ }
impl RunningWorker {
    pub fn read_line(&mut self, within: Duration) -> Waited<Vec<u8>>;    // with its '\n'
    pub fn read_bytes(&mut self, within: Duration) -> Waited<Vec<u8>>;
    pub fn finished(self);     // it wrote its last line: let it end, collect its exit
    pub fn abandon(self);      // kill it without waiting; it may become stuck
}
/// Answer a request with an operation's lines. `change` may replace the last line (Task 8 uses it).
pub fn answer_in_lines(operations: &Arc<Operations>, operation: Operation, request: IncomingRequest, change: &dyn Fn(Line) -> Line);
```

Routes wired here: `ApiList` (`path`, may be empty), `ApiFile` (`path` and `offset`, both required, offset a whole number of 0 or more; else 400 "a path and an offset of 0 or more are required"), `ApiTreemap` (`path` required; else 400 "a path is required"). A path that `AbsolutePath::from_request` refuses is a 400.

- [ ] **Step 1: Write the failing tests.** Stand-in workers are shell scripts the test writes into its fresh directory and passes as `COMMANDER_WORKER`.

```rust
// stuck.rs, unit, with made-up Instants
#[test] fn a_killed_worker_is_stuck_after_half_a_second()   // blocking() None at +400 ms, Some at +600 ms; None again after exited()
#[test] fn it_blocks_its_own_place()                       // killed at /mnt/dead/a blocks /mnt/dead/a; not /mnt/dead/a/b, not /mnt/dead, not /mnt/dead/ab (one test each)

// tests/http.rs
#[test] fn a_directory_is_listed_over_http()        // last_line is Listing with the fixture's names; status 200; application/x-ndjson; Cache-Control: no-store
#[test] fn an_empty_path_is_home()                  // HOME set for the server to a fresh directory; path == that directory
#[test] fn a_file_is_read_over_http()               // /api/file?path=…&offset=0 -> FilePart; missing offset, offset=-1, offset=x -> 400
#[test] fn a_listing_failure_is_the_last_line()     // a missing directory: status 200, last_line is Error NotFound
#[test] fn odd_names_travel_through_the_address()   // a file named "a b+c%d#e?é.txt": listed; read through /api/file with the name percent-encoded
#[test] fn a_silent_worker_gives_waiting_lines_and_dies_when_the_request_closes()
    // worker: `#!/bin/sh\necho $$ > PIDFILE\nexec sleep 60`
    // open /api/list?path=/ ; next_line within 1 s is Waiting, and again; read the pid, is_alive;
    // close(); within 1 s is_alive is false
#[test] fn another_request_is_answered_while_one_waits()
    // worker: sleeps when its input holds "/slow", otherwise execs the real program with `worker`
    // open /api/list?path=/slow ; then get /api/list?path=<fixture> answers within 2 s
#[test] fn a_worker_that_ends_without_a_result_is_worker_ended()   // worker: `exit 0` -> last_line Error WorkerEnded
#[test] fn the_sixty_fifth_operation_is_busy()      // 64 open against the sleeping worker; the 65th: last_line Error Busy at once; close all
#[test] fn the_server_takes_its_workers_with_it()   // sleeping worker, open one request, close the server's standard input: both pids gone within 2 s
```

- [ ] **Step 2: Run** — expect FAIL.
- [ ] **Step 3: Implement.**
  - `start` spawns the worker with piped standard input and output and standard error to null, writes the operation as one JSON line, closes the input. `Operation::Measure` is spawned as `nice -n 10 PROGRAM worker`.
  - A thread per worker reads its output in pieces into an `mpsc` channel; `read_line` and `read_bytes` use `recv_timeout` and a buffer.
  - `answer_in_lines`: answer 200 `InLines` at once, then loop on `read_line(WAITING_EVERY)`: `Silent` writes a `Waiting` line with the seconds since the start; `Got` is relayed (parsed only to learn `is_last`); `Ended` before a last line writes `WorkerEnded`. Any failed write calls `abandon`.
  - `abandon` kills and hands the child to the reaper thread, which polls `try_wait` every 100 ms and tells `StuckWorkers`.
  - The open-operations count goes down when the `RunningWorker` is dropped, however it ends.
- [ ] **Step 4: Run** tests, fmt, clippy — clean. Run `cargo test --locked` three times in a row: no test may fail once.
- [ ] **Step 5: Commit** — `Commander: every operation is a worker that the request keeps alive`

---

### Task 7: Bytes: `/files/`, ranges, and time limits

**Files:**
- Create: `src/server/byte_stream.rs`, `src/server/files_route.rs`
- Modify: `src/server/mod.rs`, `tests/http.rs`

**Interfaces:**
- Consumes: `Operations::start`, `RunningWorker`, `Limits`, `content_type`.
- Produces:

```rust
// server/byte_stream.rs
pub fn requested_range(header: Option<&str>) -> Option<RequestedRange>;   // one range of bytes; anything else is None (the whole file)
pub enum ErrorAnswers { ByKind, AllNotFound }        // AllNotFound: every Error is a 404 "Not found." (the run host, Task 8)
/// Start the operation and answer with its bytes. `headers` go on a 200 or 206. The type is `content_type`
/// when given, else by the header line's `file_name`.
pub fn answer_with_bytes(operations: &Arc<Operations>, operation: Operation, request: IncomingRequest,
                         content_type: Option<&str>, headers: Vec<(&'static str, String)>, errors: ErrorAnswers, limits: &Limits);
// server/files_route.rs
pub fn answer_file(operations: &Arc<Operations>, request: IncomingRequest, names_after_files: &[String], base_path: &str, limits: &Limits);
pub fn content_security_policy(scheme: &str, host: &str, base_path: &str) -> String;
```

Statuses from the worker's first line: `FileHeader` without a range → 200; with one → 206 and `Content-Range: bytes FIRST-LAST/SIZE`; `Error` → 416 for `RangeNotSatisfiable`, 400 for every other kind, as today; no line within `limits.header` → 504 "the disk did not answer"; `Busy` or `Stuck` from `start` → 503. Error bodies are one `Error` line.

- [ ] **Step 1: Write the failing tests:**

```rust
// byte_stream.rs, unit
#[test] fn range_headers() {
    assert_eq!(requested_range(Some("bytes=4-6")), Some(FromTo { first: 4, last: 6 }));
    assert_eq!(requested_range(Some("bytes=4-")), Some(From { first: 4 }));
    assert_eq!(requested_range(Some("bytes=-3")), Some(Last { count: 3 }));
    for other in [None, Some("bytes=1-2,4-5"), Some("lines=1-2"), Some("bytes=a-b"), Some("bytes=-")] { assert_eq!(requested_range(other), None); }
}
// files_route.rs, unit
#[test] fn the_policy_names_only_the_files_route() {
    let policy = content_security_policy("http", "localhost:5000", "/commander");
    assert!(policy.starts_with("sandbox allow-same-origin; default-src 'none'; base-uri 'none'; "));
    assert!(!policy.contains("allow-scripts") && !policy.contains("script-src"));
    assert_eq!(policy.matches("http").count(), policy.matches("http://localhost:5000/commander/files/").count());
}

// tests/http.rs
#[test] fn html_mode_gets_a_page_without_scripts_or_remote_content()
    // today's test of that name in webapp/test_commander.py, assertion for assertion (statuses 200, 400 for missing.css, 400 or 404 for the directory, 403 for the three askers)
#[test] fn media_has_a_type_browsers_play_and_can_be_read_from_anywhere()
    // the seven names of today's test, each with Range: bytes=4-6 -> (206, type, b"456"), Content-Range "bytes 4-6/10", Accept-Ranges: bytes
#[test] fn the_other_range_forms()         // bytes=4- -> b"456789"; bytes=-3 -> b"789"; bytes=20- -> 416; an empty file -> 200, Content-Length 0
#[test] fn a_whole_file_has_its_length()   // 200_000 bytes: Content-Length 200000, no Transfer-Encoding, the same bytes back
#[test] fn head_has_the_headers_and_no_body()
#[test] fn odd_names_are_served()          // "a b+c%d#e?é.txt" under /files/, percent-encoded
#[test] fn a_silent_worker_is_a_504()      // sleeping worker, COMMANDER_HEADER_LIMIT_MS=300 -> 504 within 2 s, the worker's pid gone
#[test] fn bytes_that_stop_coming_end_the_answer()
    // worker: prints a file_header of size 100, 10 bytes, then sleeps; COMMANDER_BYTES_LIMIT_MS=300;
    // the request (Connection: close) sees the connection closed within 2 s with 10 body bytes; the worker's pid gone
```

- [ ] **Step 2: Run** — expect FAIL.
- [ ] **Step 3: Implement.** The file's path is `/` + the names after `files`, joined, through `AbsolutePath::from_request`. `?page` present means `text/html`. The policy text is today's (`commander_page_file_route`), built from `X-Forwarded-Proto` or `http`, the `Host` header, and the base path. Every answer carries `X-Content-Type-Options: nosniff` and `Cache-Control: no-store`.
- [ ] **Step 4: Run** tests, fmt, clippy — clean.
- [ ] **Step 5: Commit** — `Commander: files for the inspector, with ranges and time limits`

---

### Task 8: Run: a page with its scripts on, and the treemap's worker

**Files:**
- Create: `src/server/run_host.rs`, `src/worker/measure.rs`
- Modify: `src/server/mod.rs`, `src/worker/mod.rs`, `tests/http.rs`, `tests/worker.rs`

**Interfaces:**
- Produces:

```rust
// server/run_host.rs
pub struct RunFolders { /* token -> folder, until the server ends */ }
impl RunFolders {
    pub fn new() -> RunFolders;
    pub fn token_for(&self, folder: &AbsolutePath) -> String;    // the same token each time; 32 hex digits
    pub fn folder_of(&self, token: &str) -> Option<AbsolutePath>;
}
pub fn answer_run(operations: &Arc<Operations>, folders: &Arc<RunFolders>, request: IncomingRequest, home: &AbsolutePath);
pub fn answer_run_host(operations: &Arc<Operations>, folders: &RunFolders, request: IncomingRequest, token: &str, limits: &Limits);
// worker/measure.rs
pub fn measure(directory: &AbsolutePath, output: &mut dyn Write) -> ExitCode;   // Progress lines, then Tree or Error
```

- [ ] **Step 1: Write the failing tests:**

```rust
// tests/http.rs — the `running` fixture of today's tests, built by a helper
#[test] fn a_running_page_gets_the_files_of_its_folder()
    // POST /api/run {"path": ".../my page.html"} with Host 127.0.0.1:5055 -> last_line RunAddress,
    // url == "http://run-<32 hex>.localhost:5055/my%20page.html"
    // with that Host: /my%20page.html -> 200 text/html, Referrer-Policy: no-referrer, nosniff, no-store; /app.mjs is javascript; /sub/ -> b"sub"
    // the same request with Sec-Fetch-Site: cross-site -> 200
    // a second POST gives the same host
#[test] fn a_running_page_gets_nothing_else()
    // today's list of paths -> 404 and no "secret" in the body; add "/api/list?path=/", "/static/commander.js", "/" -> 404
    // POST, PUT, DELETE -> 405; hosts "run-unknown.localhost", "x.localhost:5000", "RUN-1.LOCALHOST", "a.localhost." -> 404
#[test] fn a_page_in_the_home_directory_does_not_run()   // HOME set for the server: last_line Error NotRunnable
#[test] fn only_an_html_page_runs_and_only_for_the_commander()
    // a.txt, missing.html, a directory -> last_line Error NotRunnable; a path of "" or a body that is not JSON -> 400 "a path is required";
    // Host evil.example / Sec-Fetch-Site cross-site / same-site -> 403
#[test] fn run_needs_a_browser_on_this_machine()         // --allowed-host router.example, Host router.example -> Error NotRunnable
#[test] fn a_directory_is_measured_over_http()           // /api/treemap?path=<fixture> -> last_line Tree; no path -> 400

// tests/worker.rs
#[test] fn measure_counts_like_du()            // today's test_treemap_measures_like_du, assertion for assertion (bytes == du -sk * 1024, items == 6, the odd name present, children sum to their parent)
#[test] fn measure_gathers_small_items()       // today's test_treemap_gathers_small_items: children are ["big", Rest{count:300}]
#[test] fn measure_ends_when_nobody_reads()    // spawn the worker on "/", read one line, close the pipe: it exits within 5 s
#[test] fn a_directory_that_cannot_be_measured_is_an_error()   // "/nowhere": Error, message holds "/nowhere"
```

- [ ] **Step 2: Run** — expect FAIL.
- [ ] **Step 3: Implement.**
  - `measure.rs` is `native/dirsize/src/main.rs` moved in: the same `Scan`, four threads, device and cloud checks, hard links counted once, 200 named files per directory, 1/4000 as the smallest part, a `Progress` line every 200 ms. Its hand-built JSON is replaced by `TreeNode` and `write_line`. Its one-letter and abbreviated names are written out (`metadata`, `directory_index`). The macOS-only flag check keeps its `#[cfg]`.
  - `answer_run`: body is JSON `{"path": "…"}` (at most 64 KiB); a host name that is not `localhost`, `127.0.0.1` or `[::1]` answers `NotRunnable` ("a page runs only in a browser on the machine the Commander runs on"); otherwise `answer_in_lines` with `ResolvePage`, whose `change` turns `Page { folder, name }` into `RunAddress { url }` with `token_for(folder)`, the port taken from the `Host` header, and the name percent-encoded.
  - `answer_run_host`: GET and HEAD only; an unknown token answers 404 "This page is no longer running. Run it again from the Commander."; otherwise `answer_with_bytes` with `SendRunFile` and `ErrorAnswers::AllNotFound`. The token is random: read 16 bytes from `/dev/urandom` (the server may read that; it is not the browsed disk).
- [ ] **Step 4: Run** tests, fmt, clippy — clean.
- [ ] **Step 5: Commit** — `Commander: run mode on a host of its own, and measuring as a worker`

---

### Task 9: The page lives in the component

**Files:**
- Create: `web/commander.css`, `web/vendor/marked.min.js`, `web/vendor/purify.min.js`, `web/vendor/highlight.min.js`, `web/vendor/github.min.css`, `web/vendor/VERSIONS`, `tests/web.rs`
- Modify: `web/commander.js`, `web/commander-treemap.js`, `src/server/static_files.rs`

**Interfaces:**
- Consumes: the HTTP answers of Tasks 6 to 8.
- Produces: a page that a host shows with a stylesheet link, `<div id="commander"></div>` and one script (spec, "What a host does").

- [ ] **Step 1: Write the failing tests** in `tests/web.rs`. A helper runs `node -e` on an expression against a `web/` file and returns the JSON; every test returns early with a printed note when `node` is not installed.

```rust
#[test] fn shift_selection_grows_shrinks_and_deselects()   // the five cases of today's test
#[test] fn hex_rows()                                      // today's expected text
#[test] fn mode_and_size()                                 // today's cases
#[test] fn squarify_fills_the_rectangle()                  // today's cases
#[test] fn the_last_line_of_an_answer_is_its_result()
    // new, page-free: m.lastLine('{"type":"waiting","seconds":1}\n{"type":"listing","path":"/"}\n') -> {type:"listing",path:"/"}
    // m.lastLine('') -> null
#[test] fn the_page_fetches_nothing_from_elsewhere()       // no file under web/ outside vendor/ holds "://" except "http://disk" and the two patterns that test a link's scheme
#[test] fn vendored_files_match_their_checksums()          // each line of VERSIONS: the file's SHA-256 (through `shasum -a 256`) is the one recorded
```

- [ ] **Step 2: Run** — expect FAIL.
- [ ] **Step 3: Vendor the libraries.** Download marked 12.0.2 (`marked.min.js`), DOMPurify 3.1.6 (`dist/purify.min.js`), highlight.js 11.9.0 (`highlight.min.js` and `styles/github.min.css` from `@highlightjs/cdn-assets`) from the jsdelivr addresses `webapp/commander_views.py` names today. Write `VERSIONS`: one line each with file, version, address and SHA-256.
- [ ] **Step 4: Move the styles.** `web/commander.css` is the `<style>` block of `webapp/commander_views.py`, with the `body{…}` rule replaced by `.cmd-root{display:flex;flex-direction:column;height:100%;min-height:0;overflow:hidden;font-family:system-ui,sans-serif;background:#fff;color:#111827}` and one new rule for the Stop button in a foot.
- [ ] **Step 5: Change `commander.js`:**
  - `const BASE` is the script's own address up to `/static/`. Every `'/commander/api/'`, `'/commander/files'` becomes `BASE + '/api/'`, `BASE + '/files'`.
  - At start it adds class `cmd-root` to `#commander`, builds the two panels and the key legend inside it (the markup of today's template, as one function `buildPage(root)`), and loads `commander-treemap.js` and the three vendor scripts and the vendor style from `BASE + '/static/…'` before the first listing.
  - `lastLine(text)` (page-free, exported for node) and `ask(name, params, holder)`: fetch with an `AbortController` kept in `holder.request`, read the answer as lines, return the last one; a failed or aborted fetch returns `{type:'error', kind:'stopped' | 'other', error}`. `POST /api/run` goes through it too.
  - Every `d.ok` test becomes `d.type !== 'error'`.
  - Each panel and the inspector hold one request; asking again aborts the one before.
  - A request without an answer after 300 ms shows `Waiting for NAME … N s` and a Stop button in that panel's foot (the inspector: a note with the button in its body), counting by the page's clock. Stop, or Esc while that panel has the keyboard and waits, aborts; the foot says `Stopped.`
  - A panel with no listing yet that is stopped, or whose directory is gone, opens home and keeps the message.
  - `rememberPaths` replaces the address on `location.pathname`.
  - The key handler returns early when the event's target is a link, button, input, select, textarea or editable element outside `#commander`; the `.pp-nav` test is removed.
  - `'no answer from Rainbox'` becomes `'no answer from the Commander's server'`.
- [ ] **Step 6: Run** `cargo test --locked` — all pass.
- [ ] **Step 7: See it work** (done by whoever coordinates the tasks, in the browser pane, after the commit). `cargo run --locked -- serve --listen 127.0.0.1:7878 --web-directory web`, open `http://127.0.0.1:7878/` in the browser pane, and check: both panels list home; arrows, Enter, Backspace, Tab, Shift-selection; Space inspects; a text file in raw and hex; a markdown file; an image; an `.html` file in html and run mode; a directory's treemap with Stop; the console has no errors. Then restart with `COMMANDER_WORKER` set to a script that sleeps for paths under one chosen directory and execs the real worker otherwise: entering that directory shows the waiting line, the other panel still works, Esc stops it.
- [ ] **Step 8: Commit** — `Commander: the page and its libraries live in the component`

---

### Task 10: Rainbox hosts it

**Files:**
- Create: `source/services/commander_host.py`
- Modify: `source/webapp/commander_views.py`, `source/webapp/__init__.py` (drop the `commander_api` import), `source/webapp/test_commander.py`
- Delete: `source/webapp/commander_api.py`, `source/services/dirsize.py`, `source/native/dirsize/`, `source/static/commander.js`, `source/static/commander-treemap.js`

**Interfaces:**
- Consumes: `commander serve --socket PATH --base-path /commander --exit-with-parent`.
- Produces:

```python
# services/commander_host.py
CRATE: Path                                   # source/commander
BINARY: Path                                  # CRATE / "target/release/commander"
@dataclass(frozen=True)
class State: kind: str; detail: str = ""      # kind: "ready" | "building" | "failed"
def state() -> State                          # never blocks: starts the build or the server in a thread when needed
def socket_path() -> str | None               # where a ready server listens
def forward(method: str, raw_path: str, headers: list[tuple[str, str]], body: bytes
            ) -> tuple[int, list[tuple[str, str]], Iterator[bytes]]   # closing the iterator closes the connection
```

- [ ] **Step 1: Check today's tests against the component's.** For each `def test_` in `source/webapp/test_commander.py`, name its counterpart in `source/commander/tests/`. Add any that is missing to the component before going on.
- [ ] **Step 2: Write the failing tests** — `source/webapp/test_commander.py` becomes:

```python
@pytest.fixture
def stand_in(tmp_path_factory, monkeypatch):
    """An HTTP server on a Unix socket in a short directory, in a thread; records what it is asked.
    Patches commander_host.state to return State("ready") and commander_host.socket_path to its path."""

def test_page_is_in_the_navigation_and_names_the_component(stand_in)
    # GET /commander: ">Commander<", "pp-active", 'id="commander"', "/commander/static/commander.js", "/commander/static/commander.css"; no "cdn."
def test_a_repository_links_to_commander()            # unchanged
def test_a_request_is_passed_on_as_it_came(stand_in)
    # GET /commander/files/a%20b/c%2Fd?page=1 with Range and Sec-Fetch-Site: the stand-in saw that exact path and query,
    # Host unchanged, Range and Sec-Fetch-Site present, Connection: close; its status, Content-Type and body come back
def test_a_post_is_passed_on_with_its_body(stand_in)  # POST /commander/api/run
def test_an_answer_in_lines_arrives_line_by_line(stand_in)
    # the stand-in writes one chunk, waits for an Event, writes the next: the first line is read from the test client's response iterator before the Event is set
def test_only_a_browser_on_this_machine_is_passed_on(stand_in)   # REMOTE_ADDR 192.168.1.20 -> 403, and the stand-in saw nothing
def test_a_run_host_reaches_no_route_of_the_app(stand_in)
    # Host run-abc.localhost: GET /git, /commander, /static/git.js are all passed on (the stand-in saw them), none answered by Flask
def test_while_it_builds_the_page_says_so(monkeypatch)
    # state() -> State("building"): GET /commander holds "Building the Commander" and a refresh; /commander/api/list -> 503
def test_a_failed_build_shows_why(monkeypatch)        # State("failed", "error[E0308]…") -> the page holds that text
```

- [ ] **Step 3: Run** `cd source && venv/bin/python -m pytest webapp/test_commander.py -q` — expect FAIL.
- [ ] **Step 4: Implement.**
  - `commander_host.py`: the build is `services/dirsize.py`'s `_build` and `_needs_build`, with every file under `CRATE/src`, `CRATE/web`, `Cargo.toml` and `Cargo.lock` as sources, run in a thread. The server is started with `stdin=PIPE` (kept open for its life), its socket in a `tempfile.mkdtemp()` directory, and started again when `poll()` shows it has ended. `forward` uses `http.client.HTTPConnection` over `AF_UNIX`, sends the headers it was given plus `Connection: close`, and yields the body in pieces as they arrive.
  - `commander_views.py`: `/commander` renders the navigation, the stylesheet link, `<div id="commander">` and the script, or the building or failed page. `/commander/<path:rest>` (GET, HEAD, POST) and a `before_request` hook for hosts ending in `.localhost` call one `_pass_on()`, which refuses a browser that is not on loopback (`request_is_local`), takes the raw path from `request.environ.get("RAW_URI")` or, without it, quotes `request.path` and appends the query string, and returns a streamed `Response`. Hop-by-hop headers (`Connection`, `Transfer-Encoding`, `Keep-Alive`) of the answer are not copied.
  - The body keeps `flex` layout: the page's own `<style>` gives `body` today's `height:100vh;display:flex;flex-direction:column;margin:0` and `#commander{flex:1;min-height:0}`.
- [ ] **Step 5: Delete** the five listed paths. `grep -rn "commander_api\|dirsize\|static/commander" source --include=*.py --include=*.js --include=*.md` shows only `source/commander/` and `source/notes/commander-design.md`.
- [ ] **Step 6: Run** `venv/bin/python -m pytest webapp/test_commander.py webapp/test_git_views.py -q` (the second if it exists) — PASS. Then `venv/bin/python -m pytest webapp -q -x -k "nav or pages or git"` — PASS.
- [ ] **Step 7: See it work in Rainbox.** With the web app running through `python -m tools.serve_ui`, open `/commander`: the building page appears once, then the panels. Repeat the checks of Task 9 Step 7 that involve the server (listing, inspector modes, treemap, run mode), and "Open in Commander" from `/git`.
- [ ] **Step 8: Commit** — `/commander: Rainbox hosts the Commander component; the Python backend is gone`

---

### Task 11: The component's own documentation

**Files:**
- Create: `source/commander/README.md`
- Move: `source/notes/commander-design.md` → `source/commander/DESIGN.md`

- [ ] **Step 1: Write `README.md`:** what it is in three sentences; build (`cargo build --release --locked`) and test (`cargo test --locked`); run it alone; the table of options from the spec; "Hosting it" with the four things a host does, the nginx lines (`proxy_pass http://unix:…`, `proxy_buffering off`, `proxy_set_header Host $host`, `proxy_set_header Connection close`), the three lines for the host's page, and that the socket belongs in a directory only the host can enter; the dependencies and how one is updated.
- [ ] **Step 2: Bring `DESIGN.md` up to date** after `git mv`: the table of pieces names the component's files; "Treemap", "Who may read" and the run host describe the worker, the waiting line, stopping, stuck workers and the limits as built; sections on keys, the inspector and state stay. Present tense throughout.
- [ ] **Step 3: Check** every file, option and number the two documents name against the code (`grep`), and that no document in `source/` still points at a removed file.
- [ ] **Step 4: Commit** — `Commander: its README and design note travel with it`

---

## After the last task

- [ ] `cd source/commander && cargo fmt --check && cargo clippy --locked -- -D warnings && cargo test --locked` — clean, three runs in a row.
- [ ] `cd source && venv/bin/python -m pytest webapp/test_commander.py -q` — PASS.
- [ ] `grep -rnE "\b(let|fn|\|)\s*\(?[a-z]\b[,:|)]" source/commander/src` finds no one-letter name; read each hit.
- [ ] `grep -rn "tiny_http" source/commander/src` names only `server/http.rs`. `grep -rn "std::fs\|canonicalize\|metadata(" source/commander/src/server` shows only `static_files.rs`, the socket in `http.rs` and `/dev/urandom` in `run_host.rs`.
- [ ] Re-read `git log -p main..HEAD` for personal data, then report to the operator with the branch name; merging and pushing are theirs to call.
