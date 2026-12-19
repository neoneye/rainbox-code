# Commander: a standalone component with a Rust backend

## Intent

The Commander is a file browser with two panels, driven by the keyboard. Today
its backend is a module of the Rainbox web app (`webapp/commander_api.py`, Flask)
and its page is a Rainbox template.

It becomes a component of its own: one Rust program plus the page's files, in
one directory, with its own tests. Rainbox is the first app that hosts it. The
reasons, in the operator's order of weight:

1. **It is for daily use, and a hang must stay small.** A dead network volume
   or a sleeping disk must cost one panel a "waiting" line, never the server or
   the page. This is the failure other file managers have.
2. **More is coming, including changes to the disk** (copy, move, delete,
   rename). The backend must be typesafe before that is added.
3. **It plugs into other web apps**, for example an administration page that
   has a poor file view of its own.
4. **Its tests are its own.** A change elsewhere in Rainbox does not run them,
   and a change here does not grow Rainbox's suite.

## Goals

- Everything the Commander does today works the same from the reader's seat:
  both panels, the keys, the inspector with its modes (raw, hex, markdown,
  html, run, image, audio, video), the treemap, the state in the URL.
- The server never reads the browsed disk itself. Every such read is a child
  process that can be killed.
- A slow operation shows as waiting, in its own panel, and can be stopped. The
  other panel and all keys keep working meanwhile.
- Every message between page, server and worker is a Rust type.
- One program file to deploy. The page's files are inside it.
- Few dependencies, each pinned to an exact version.
- Code a person reads comfortably: full words for names, a comment on every
  module, type and function that says what it does.

## Not in this round

- Changing the disk. The design of that begins with its UX, after this lands.
- A new look. The page keeps its plain appearance.
- Running anything as another user. Mounting remote file systems.
- A login of its own. Who may use the Commander is the host's decision.
- Keeping the reader inside one directory tree (a `--root`). An administration
  host will want it; it needs its own care with links.
- Windows. The program is for macOS and Linux.
- File names that are not UTF-8 are listed (shown with replacement characters)
  and cannot be opened, as today.

## What would make it a failure

- A request that hangs takes a second request with it.
- A stopped or abandoned operation leaves a process reading the disk.
- Rainbox's test suite still has to run for a change in the Commander, or the
  reverse.
- Types that stop at a boundary: a hand-built JSON string, a path passed
  around as a bare `String`, a kind as a bare `&str`.

## Approaches

**How a hang is contained**

| | | |
|---|---|---|
| A | One process per operation, killed when it is no longer wanted | chosen |
| B | One long-lived worker per panel | no spawn cost; needs request ids and respawning, and a hung worker holds up its panel's queue |
| C | Threads with timeouts inside the server | a thread stuck in a system call cannot be killed; they pile up |

The operator chose A. It is how the treemap already works. The cost is a few
milliseconds to start a process for each listing.

**How it plugs into a host**

| | | |
|---|---|---|
| A | The host forwards one path prefix to the component | chosen |
| B | The component on a port of its own, shown in a frame | no host code; needs its own login and an open port, and is another origin |

The operator chose A. The host keeps its login; the browser sees one origin.

**Dependencies**

| | | |
|---|---|---|
| A | `tiny_http` to take requests, the answers written here; `serde`, `serde_json` | chosen |
| B | `hyper` and `tokio` | maintained; several dozen crates |
| C | All of HTTP written here on the standard library | no HTTP dependency, and the server could close a connection itself; about 250 lines of protocol to get right |

The operator chose A. `tiny_http` 0.12.0 has four small dependencies and has
had no release since October 2022. Two things it does not do shape the design:

- Its own way of answering holds an answer back until it is complete. A
  `waiting` line must leave at once, so `server/http.rs` writes every answer
  itself through the request's raw writer: the status line, the headers, and
  for an answer in lines the chunk framing, flushed after each line.
- It gives no way to close a connection. See "Bytes that stop coming".

All use of it stays in `server/http.rs`, so it can be replaced there.

## The component

```
source/commander/
  README.md              what it is, how to run it, how a host plugs it in
  DESIGN.md              how it works (moved from notes/commander-design.md, brought up to date)
  Cargo.toml             one package; dependencies pinned with "=x.y.z"
  Cargo.lock             committed; every build uses --locked
  src/
    main.rs              the command line: `serve`, and `worker` for the server's own use
    protocol.rs          every message between page, server and worker
    path.rs              AbsolutePath
    content_type.rs      a file's type by its extension
    base64.rs            bytes as base64 text
    server/
      mod.rs             accepts requests, one thread each, and routes them
      http.rs            the only module that names tiny_http: takes requests from it, writes the answers itself
      options.rs         the command line of `serve`, as a type
      access.rs          who may ask
      operation.rs       starts a worker, relays its lines, sends "waiting", kills it
      byte_stream.rs     a worker's bytes as an HTTP answer, with ranges
      files_route.rs     /files/<path>: a file for the inspector
      run_host.rs        run-<token>.localhost: a page with its scripts on
      static_files.rs    the page, its scripts and styles, from inside the program
    worker/
      mod.rs             reads one Operation, runs it, writes lines
      list.rs            a directory's entries
      read_part.rs       part of a file
      send_file.rs       a file's bytes, whole or a range
      resolve_page.rs    whether a file is a page that may be run, and its folder
      measure.rs         what a directory takes up on the disk (today's native/dirsize)
  web/
    commander.js  commander-treemap.js  commander.css
    vendor/              marked, DOMPurify, highlight.js and its style; VERSIONS lists each with its SHA-256
  tests/
    http.rs              starts the built program and talks HTTP to it
    web.rs               runs the page's logic that needs no page, through node
```

`native/dirsize`, `services/dirsize.py`, `webapp/commander_api.py`,
`static/commander.js` and `static/commander-treemap.js` are removed from
Rainbox in the same change. There is no switch back to the Python backend.

### The command line

```
commander serve --listen 127.0.0.1:7878
commander serve --socket /run/commander.sock --base-path /commander \
                --allowed-host router.example --exit-with-parent
```

| Option | Meaning |
|---|---|
| `--listen ADDRESS` | Alone on a loopback port. Refused for an address that is not loopback. |
| `--socket PATH` | Behind a host, on a Unix socket made with mode 0600. Exactly one of `--listen` and `--socket`. |
| `--base-path PREFIX` | The prefix the host forwards. Default: none (the page is at `/`). |
| `--allowed-host NAME` | A name the browser may address it by; may be repeated. Default: `localhost`, `127.0.0.1`, `[::1]`. |
| `--exit-with-parent` | End, and kill every worker, when standard input closes. A host holds the other end and need not clean up. |
| `--web-directory PATH` | Serve `web/` from the disk, for work on the page without rebuilding. |

`commander worker` takes no options. It reads one `Operation` as a line of JSON
from standard input.

### Dependencies

```toml
[dependencies]
serde = { version = "=1.0.230", features = ["derive"] }
serde_json = "=1.0.157"
tiny_http = { version = "=0.12.0", default-features = false }
```

About fifteen crates in `Cargo.lock`, a third of them used only while
building. `Cargo.lock` holds a checksum for each. A newer version is a commit
of its own that changes the pin and the lock together. `#![forbid(unsafe_code)]`
in the crate.

## Operations

An operation is one thing asked of the disk. The server starts
`commander worker` (its own program file), writes the operation to its
standard input, and reads its standard output. The server itself only handles
paths as text: it makes them absolute and finds a parent by the text alone.

```rust
/// One thing asked of the disk. Each runs as a process of its own.
#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Operation {
    /// Everything in a directory.
    List { directory: AbsolutePath },
    /// Up to MAX_PART bytes of a regular file.
    ReadPart { file: AbsolutePath, offset: u64 },
    /// What a directory takes up on the disk.
    Measure { directory: AbsolutePath },
    /// Whether `file` is a page that may be run, and the folder it gets.
    ResolvePage { file: AbsolutePath, home: AbsolutePath },
    /// The bytes of a regular file, for the browser to read itself.
    SendFile { file: AbsolutePath, range: Option<RequestedRange> },
    /// The same for a running page: only inside `folder`, also after
    /// following links, and nothing hidden.
    SendRunFile { folder: AbsolutePath, url_path: String, range: Option<RequestedRange> },
}

/// The part of a file a browser asked for, before the file's size is known.
pub enum RequestedRange {
    FromTo { first: u64, last: u64 },   // bytes=100-199
    From { first: u64 },                // bytes=100-
    Last { count: u64 },                // bytes=-100
}
```

`AbsolutePath` is a type of its own. It can only be made from text by
`AbsolutePath::from_request(text, home)`: empty is home, `~` is expanded, `.`
and `..` are resolved by the text alone, links are kept as they are, and a
zero byte is refused. No function that opens a file takes a `&str`.

### What an operation answers

`List`, `ReadPart`, `Measure` and `ResolvePage` answer with lines of JSON
(`application/x-ndjson`). The last line is the result or an error.

```rust
/// One line on the way to the page.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Line {
    /// From the server, while the worker has said nothing.
    Waiting { seconds: f64 },
    /// From Measure, several times a second.
    Progress { items: u64, bytes: u64 },
    Listing { path: AbsolutePath, parent: Option<AbsolutePath>, entries: Vec<Entry> },
    FilePart { path: AbsolutePath, size: u64, offset: u64, length: u64, data: Base64Text },
    Tree { items: u64, bytes: u64, unreadable: u64, root: TreeNode },
    /// From ResolvePage; the server answers the page with RunAddress instead.
    Page { folder: AbsolutePath, name: String },
    RunAddress { url: String },
    Error { kind: FailureKind, error: String },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    NotFound, PermissionDenied, NotADirectory, NotARegularFile,
    NotRunnable, RangeNotSatisfiable, Stuck, Busy, WorkerEnded, Other,
}

pub struct Entry {
    pub name: String,
    pub kind: EntryKind,          // "dir" | "file" | "other"
    pub size: Option<u64>,        // of a regular file
    pub mtime: Option<f64>,       // seconds since 1970
    pub link: Option<String>,     // where a link points
    pub broken: bool,             // a link that points at nothing
}
```

`Entry` and the tree (`n`, `s`, `c`, `k`, `rest`) keep the field names the
page reads today. The rules of each operation are today's:

- **List**: hidden files included; directories first, then the rest, each by
  name without regard to case. A link reports what it points at. `parent` is
  `null` at the root, which is what the page tests for.
- **ReadPart**: at most 256 KiB (a multiple of 16, so each part begins a hex
  row). Only a regular file; the worker looks before it opens, so a named pipe
  is refused and not waited on.
- **Measure**: as `native/dirsize` does now (four threads, size as `du`
  counts, a file with several names once, other disks and cloud-only
  directories left out, small items gathered). The server starts this one
  through `nice -n 10`.
- **ResolvePage**: the name ends in `.html` or `.htm`, the file exists inside
  its own folder after following links, and that folder is not the home
  directory or one above it.

`SendFile` and `SendRunFile` answer with one line, `{"type":"file_header",
"size":N,"range":{"first":A,"last":B},"file_name":"…"}` (`range` is `null` for
the whole file; `file_name` is the file that is sent, which for a directory
of a running page is its `index.html`) or an `Error`, and then the bytes. The worker, which knows the file's size,
turns what was asked for into `first` and `last`; a range that the file does
not have is an `Error` of kind `range_not_satisfiable`, a 416. The server
turns the header into an HTTP answer: 200, or 206 with `Content-Range`, with
`Content-Length`, `Accept-Ranges: bytes` and the type by the file's extension (`content_type.rs`; the table has the types a browser shows
or plays, so it does not depend on the system's).

### Waiting, stopping, killing

- While a worker has written nothing for 250 ms, the server writes
  `{"type":"waiting","seconds":S}` and again every 250 ms, each one sent at
  once. The line is how the server finds out that the page has left: the page
  shows that it waits by its own clock (see "The page").
- A write that fails means the page has left. The worker is killed. This is
  the only way to stop: the page closes the request. There is no call to
  cancel.
- Killing does not wait. A thread of the server collects exits as they come.
- **A process the kernel will not let go** (a dead network volume can hold one
  past its kill) is *stuck* from half a second after its kill until it exits.
  While a stuck worker exists for a
  directory (for a file, the directory it is in), an operation on that same
  directory is refused at once with an `Error` of kind `stuck`: "an earlier
  read of DIRECTORY has not let go yet". Directories above and below it are
  not refused: the operation that hangs is usually on the parent of what is
  dead (a listing stats every entry, a treemap walks a whole tree), so
  refusing everything below it would refuse the whole disk after one treemap
  of `/`. So a dead volume gathers one process for each directory the reader
  tries, not one for each key press, up to the cap on stuck workers, and
  everything elsewhere is answered as usual. The refusal ends by itself when
  the process exits.
- An operation that answers in lines has no time limit of its own. The reader
  decides how long a slow disk is worth.
- **Bytes that stop coming.** Bytes have no room for a `waiting` line, and a
  browser's own readers (an image, a video) cannot show one. There: no header
  from the worker within 10 s is a 504, and 30 s without a byte kills the
  worker and writes no more. The server cannot close the connection, so the
  answer is ended by the other side: a host's forwarder asks for
  `Connection: close` on each request it passes on, which makes `tiny_http`
  close when the writing stops; a browser that reads from `--listen` directly
  keeps the connection until the reader moves to another item, which removes
  the image or the player.
- At most 64 operations at a time, counting those whose request is still
  open. One more is answered with an `Error` of kind `busy` that says
  operations are still waiting. Stuck workers are counted apart, and 32 of
  them give the same answer; 64 open operations and 32 stuck workers fit in
  the 256 open files that macOS gives a process started by launchd.
- A worker that ends without a last line gives `worker_ended`.

Refusals that need no disk (who is asking, a missing parameter) are ordinary
HTTP answers with a status, 403 or 400, and one `Error` line as the body.

## HTTP

Under the base path:

| Request | Answer |
|---|---|
| `GET /` | The page by itself: the styles, an empty element, the script. Takes `?left=…&right=…`. |
| `GET /static/<name>` | A file of `web/`, with an `ETag` and `Cache-Control: no-cache`. |
| `GET /api/list?path=` | lines: `listing` |
| `GET /api/file?path=&offset=` | lines: `file_part` |
| `GET /api/treemap?path=` | lines: `progress`…, `tree` |
| `POST /api/run` with `{"path"}` | lines: `run_address` |
| `GET /files/<absolute path>` | the file's bytes; `?page=1` serves it as `text/html` whatever its name |

Everything under `/api/` and `/files/` carries `Cache-Control: no-store`.
`/files/` carries today's `Content-Security-Policy` (scripts off, no source
but `/files/` itself, built from the scheme, the `Host` and the base path) and
`X-Content-Type-Options: nosniff`.

The routes are a Rust enum that holds each one's method. Only `/api/run` is a
POST, and nothing writes to the disk; a test says so by walking the enum.

**The run host.** A request whose `Host` is `run-<token>.localhost` is
answered before any route, with `SendRunFile` and today's rules (GET and HEAD
only, `Referrer-Policy: no-referrer`, 404 for an unknown token). A folder
keeps its token while the server runs. Run needs a browser on the server's
own machine: `/api/run` answers `not_runnable` when the request's own `Host`
is not a loopback name.

### Who may ask

A request to a `*.localhost` name is the run host's and is settled there
first, by its own rules: with `--listen` it must come from loopback, and an
unknown name or token is a 404. A running page is another site by design, so
the two checks below do not apply to it.

Every other request is refused, with 403,

- when its `Host` name is not one of the allowed hosts (a page whose domain
  was pointed at this machine), or
- when the browser marks it as made by another site (`Sec-Fetch-Site` other
  than `same-origin` or `none`), or
- with `--listen`, when it does not come from loopback.

With `--socket`, whoever can open the socket file is the host, and the host
has already decided who its reader is. The socket's file is set to mode 0600
right after it is made; a host puts it in a directory that only it can enter,
which is what keeps others out in the moment between.

### What a host does

1. Starts `commander serve --socket … --base-path …`, or has it started.
2. Forwards every request under the prefix to the socket: method, path, query,
   headers (`Host` unchanged, `Connection: close` added) and body, and the
   answer back without holding it (no buffering), closing its side when the
   browser closes.
3. For run mode, forwards requests to `*.localhost` names the same way.
4. Puts three lines in a page of its own:

```html
<link rel="stylesheet" href="/commander/static/commander.css">
<div id="commander"></div>
<script src="/commander/static/commander.js"></script>
```

## The page

`commander.js` builds the two panels inside `#commander`, so the markup and
its styles live in the component and a host's page holds none of them. It
finds its base path from its own address and loads `commander-treemap.js`
and the files in `vendor/` from there. Nothing is fetched from a CDN.

Changes to how it behaves:

- **Waiting.** A request that has no answer after 300 ms, by the page's own
  clock, turns the panel's foot into a waiting line; the listing above it
  stays as it was. The page's clock, because a browser keeps about six
  requests open to one origin and holds the next one back: a request that has
  not left the browser yet must show as waiting, and be stoppable, too.

  ```
  ┌ /Volumes/archive ────────────────────┐┌ /Users/you/Documents ──────────────┐
  │ ..                                   ││ ..                                 │
  │ 1998                                 ││ letters                            │
  │ 1999                                 ││ notes.md                           │
  ├──────────────────────────────────────┤├────────────────────────────────────┤
  │ Waiting for 1999 … 12 s       [Stop] ││ 1 directory, 1 file                │
  └──────────────────────────────────────┘└────────────────────────────────────┘
  ```

  Stop, or Esc in that panel, closes the request; the panel stays where it
  was and says "Stopped." Asking the panel for something else closes the
  request before it, so a panel never holds more than one. The inspector waits
  the same way, in its own body, and holds one request as well.
- **A panel with nothing listed yet** (the page opened on a directory that
  does not answer) shows the same waiting line over an empty list. Stop there
  opens home and keeps saying what was stopped, as a directory that is gone
  does today, and the address is replaced, so a reload does not wait again.
- **Keys** are the Commander's unless the keyboard is in a link, a button or
  a field outside `#commander`. (Today the rule names Rainbox's sidebar.)
- **The address** is replaced on the page's own path, whatever the host calls
  it.
- Styles apply inside `.cmd-root` and no longer to `body`; the host gives the
  element its height.

The functions that need no page (`selectRange`, `hexRows`, `formatSize`,
`mediaKind`, `defaultMode`, `squarify`, `kindOf`) stay as they are, and
`tests/web.rs` runs today's cases for them through node, skipping when node is
not installed.

## Rainbox as the host

- `webapp/commander_views.py` keeps the route `/commander` (so the navigation
  and the "Open in Commander" link from `/git` are unchanged) and renders the
  navigation plus the three lines above.
- `services/commander_host.py` builds the program with
  `cargo build --release --locked` when it is missing or older than its
  source (the first build fetches the pinned crates from crates.io, so it
  needs the network once), starts it with `--socket` in a private temporary directory,
  `--base-path /commander` and `--exit-with-parent`, and restarts it if it has
  ended. One server per web app process.
- While it builds, `/commander` shows "Building the Commander. This happens
  once, and again when its source changes." and reloads until it is ready. A
  build that fails shows the end of cargo's output.
- A forwarding route answers `/commander/<anything>`, and a `before_request`
  hook answers every `*.localhost` name, both by passing the request to the
  socket as described under "What a host does". Rainbox has no login, so the
  forwarder refuses a browser that is not on loopback before it forwards.
- `webapp/test_commander.py` shrinks to the hosting: the page is in the
  navigation, `/git` links to it, a request is forwarded with its headers and
  its answer streamed back, a remote browser is refused, a `*.localhost`
  request reaches no route of the app. These run against a stand-in on a Unix
  socket made by the test, so they need neither cargo nor the program.

## Tests of the component

`cargo test` in `source/commander/` is the whole suite. Each case of today's
`webapp/test_commander.py` has a counterpart there, and that file is the list
to check against before it is cut down. New cases, for what is new:

- A worker that never answers: `waiting` lines arrive; closing the request
  ends the worker's process; a second request is answered meanwhile.
- A worker that ends early gives `worker_ended`.
- The sixty-fifth simultaneous operation is `busy`.
- A byte answer whose worker is silent ends in a 504.
- A byte answer whose worker stops halfway: the worker is killed after the
  time limit, and a request that asked for `Connection: close` sees the
  connection closed.
- A second read of a directory with a stuck worker is `stuck`, a read of a
  directory above or below it is not, and the directory is answered again once
  that worker has exited. No test can make a process
  survive its kill, so this one is of the list of stuck workers by itself.
- A request to a `run-<token>.localhost` name is answered although the browser
  marks it as cross-site.
- The server ends, with its workers, when standard input closes.
- Each `Operation` and `Line` survives a round trip through JSON.

`tests/http.rs` uses a stand-in worker for the hanging cases: the server takes
the worker's program from the environment variable `COMMANDER_WORKER` when it
is set, and the two time limits for bytes from `COMMANDER_HEADER_LIMIT_MS` and
`COMMANDER_BYTES_LIMIT_MS`. The three exist for these tests.

## Left to the builder

- The Rust edition, and the layout of modules below what is drawn here.
- How the server reads a worker's output with a time limit (a reading thread
  and a channel is enough).
- The full table of content types beyond the ones today's tests name.
- The exact words of error messages, kept in the plain voice of today's.
- How `commander.js` is divided, as long as the page-free functions stay
  loadable from node.
