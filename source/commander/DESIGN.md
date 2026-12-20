# Commander — design

The Commander is a file browser with two panels, driven by the keyboard. It is
**read-only**: nothing it offers writes to the disk. One action, Reveal, starts
another program: the desktop's file manager. It is a component of its
own: a Rust program, `commander serve`, that has its page inside it and answers
HTTP on a loopback port or a Unix socket. A web application hosts it by passing
a path prefix on to that socket (see `README.md`). Rainbox hosts it at
`/commander`, and its `/git` page links to it ("Open in Commander") with a
repository in both panels; the reader can go anywhere on the disk from there.

| Piece | File |
|-------|------|
| The command line: `serve`, and `worker` for the server's own use | `src/main.rs` |
| Every message between page, server and worker | `src/protocol.rs` |
| An absolute path, checked | `src/path.rs` |
| A file's type by its extension | `src/content_type.rs` |
| Bytes as base64 text | `src/base64.rs` |
| Accepting requests, one thread each, and routing them | `src/server/mod.rs`, `src/server/route.rs` |
| The only use of the HTTP library; the answers are written there | `src/server/http.rs` |
| Percent-coding, the query and the `Host` header, taken apart without the library | `src/server/address.rs` |
| The date of the `Date` header | `src/server/http_date.rs` |
| The options of `serve` | `src/server/options.rs` |
| Who may ask | `src/server/access.rs` |
| Starting a worker, relaying its lines, the waiting line, stopping | `src/server/operation.rs`, `src/server/stuck.rs` |
| Taking a lock that a panicking thread left behind | `src/locking.rs` |
| A worker's bytes as an HTTP answer, with ranges | `src/server/byte_stream.rs` |
| `/files/<path>`: a file for the inspector | `src/server/files_route.rs` |
| Run mode, at `run-<token>.localhost` | `src/server/run_host.rs` |
| What a POST carries, and from whom it is taken | `src/server/posted_path.rs` |
| `/api/reveal`: an item shown in the file manager | `src/server/reveal.rs` |
| The page and its libraries, from inside the program | `src/server/static_files.rs` |
| The worker: reads one operation, runs it, writes lines | `src/worker/mod.rs` and one file per operation: `list.rs`, `read_part.rs`, `measure.rs`, `send_file.rs`, `resolve_page.rs`, `reveal.rs` |
| Page shell, logic, treemap and styles | `web/index.html`, `web/commander.js`, `web/commander-treemap.js`, `web/commander.css` |
| Markdown, sanitizing and highlighting libraries | `web/vendor/` |
| Tests | `src/` (beside the code), `tests/http.rs`, `tests/worker.rs`, `tests/web.rs` |

The page learns its prefix from its own script's address (everything before
`/static/`), so it works under any prefix a host gives it.

## Server and workers

The server never reads the browsed disk. Every read is an *operation*, and each
operation is a process of its own: the server starts `commander worker`, writes
the operation to its standard input as one line of JSON, and relays what the
worker writes. There are seven operations: list a directory, read part of a
file, measure a directory, check whether a file is a page that may run, send a
file's bytes, send a file for a running page, and reveal an item in the file
manager. The worker answers in lines of JSON
(a listing, an error, progress, a tree), or with a header line followed by raw
bytes.

The reason is that a disk read can hang for good: a network volume that has
gone away, a cloud folder that is not there, a damaged disk. A thread cannot be
stopped while it waits for the disk; a process can be killed. So the server
stays free of the disk, and a hung read costs one worker, never the server.

**Waiting.** While a worker is silent the server writes a `waiting` line every
250 ms with the seconds so far, so the page can say that the disk is slow and
offer Stop, instead of showing nothing. A write that fails means the request
has closed, and the worker is killed.

**Stopping.** Closing the request is the only way to stop. The page closes it
(Stop, another item, a closed tab), the host closes its connection to the
server when the browser closes its own, and the server kills the worker. For a
byte answer, a worker that has not said anything within a limit (10 seconds by
default) is a 504 "the disk did not answer", and one that sends nothing for
another (30 seconds) is killed and the answer ends where it is.

**Stuck workers.** A killed worker that is in a read the disk does not answer
does not exit; it stays until the read returns. The server cannot make it
exit, but it can avoid piling more on it. A worker that has not exited 500 ms
after it was killed is *stuck*, and the server remembers the directory it was
about. Until the worker exits, an operation about that same directory is
refused at once with "an earlier read of PATH has not let go yet", so pressing
a key on a dead mount does not start a new hung process each time. Directories
above and below it are not refused: the read that hangs is usually on the
parent of what is dead (a listing looks at every entry, a treemap walks the
whole tree), so refusing everything below it would refuse the whole disk after
one treemap of `/`. Each further directory tried on a dead volume costs one
more process instead, up to the limit below. A worker that wrote its last line
is given the same 500 ms to exit before it is killed, and counts the same way
if it will not. A separate thread collects the exits, so no request waits for
one.

**Limits.** At most 64 operations are open at a time, counting those whose
request is still open, and at most 32 workers may be stuck; past either, the
server refuses with "too many operations are still waiting; stop one and try
again". Both fit in the 256 open files that macOS gives a process started by
launchd. When the system makes no more threads, a request or an operation is
refused as busy too, with "the server cannot start another thread; try
again". A worker's output is read in pieces of up to 64 KiB and four pieces at
most are kept ahead of the reader, so a browser that reads slowly holds the
worker back instead of filling the server's memory. A treemap worker runs at a
low priority (`nice -n 10`).

**Ending.** With `--exit-with-parent` the server watches its standard input;
when that closes, it removes its socket, kills every worker and exits. A server
that can take no more requests, because it has run out of open files, kills
every worker and exits with status 1, and so does a server that panics, in any
of its threads, the HTTP library's included (a library can panic when it runs
out of open files). A plain
termination signal ends the server but leaves a worker that is in the middle
of a long read until that worker's next write.

## Keys

| Key | In a file panel | In the inspector |
|---|---|---|
| Tab | switch to the other panel | the same |
| ↑ ↓ PageUp PageDown Home End | move the cursor | scroll |
| ← → | — | scroll sideways |
| Shift + those | select from where Shift went down to the cursor | scroll |
| Enter | open the directory | — |
| Backspace | parent directory, cursor on the one just left | zoom out of the treemap |
| Space | inspect the item in the opposite panel | hide the inspector |
| Shift + Space | open the Action wizard on what is selected | open it on the inspected item |
| 1 2 3 4 5 | raw, hex, markdown, html, run (while inspecting) | the same |
| 1 2 | info, treemap (while inspecting a directory) | the same |
| 6 | image, audio or video, for a file that is one | the same |
| P | play or pause a sound or a video that is inspected | the same |
| Esc | stop a wait, else clear the selection | stop a wait, else hide the inspector |

The page tells each key where it acts: the panels' keys on a line under the
panels, a mode's key on its button in the inspector's head, and P under a
player.

**The Action wizard.** Shift + Space opens a box in the middle of the page. It
acts on the selected items, or on the item under the cursor when nothing is
selected; opened in the inspector it acts on the inspected item. It has up to
three pages, and its title says where in them the reader is:

1. **Action** lists Delete (to the Trash), Copy, Move and Reveal, each with
   its key, and greys out what cannot be done with a line that says why. Copy
   and Move need a directory to transfer to, which is the one the other panel
   lists, so they are off while the other panel shows the inspector, while
   both panels list the same directory, and in the inspector. Reveal shows one
   item, so it is off when several are selected.
2. **Action → Copy** says what the chosen action would do, and names the
   items when there are several.
3. **Action → Copy → Confirm** is the page where an action that changes the
   disk is started.

Nothing on the first two pages changes the disk, so Enter can be pressed
through them without care; the button that starts Delete, Copy or Move is on
the third page only, and it has no key. The last row of each page has the way
back at its left and the way on at its right, each button with its key: Esc
goes to the page before, and out of the wizard from the first page; Enter goes
to the next page. On the first page ↑ ↓ or 1 2 3 4 choose. Shift + Space closes
the wizard from any page, and while it is open every key is its own.

For Delete, Copy and Move the wizard is the choosing only: the button on their
third page is off, because the Commander has nothing that changes the disk.

**Reveal** is the action that runs. It changes nothing on the disk, so it has
no third page: Enter on **Action → Reveal** starts it, and the wizard closes
when the file manager has been asked, because the window that opens is the
answer. A failure stays on the page, in the worker's words, and Enter tries
again. While the file manager takes its time the page says that it waits, and
Esc stops the waiting instead of going back.

What Reveal does depends on the desktop the Commander runs on:

| Desktop | Command | What opens |
|---------|---------|------------|
| macOS | `/usr/bin/open -R PATH` | Finder, at the item's folder, with the item selected |
| Windows | `explorer.exe /select,PATH` | File Explorer, the same way |
| any other | `xdg-open FOLDER` | the item's folder; nothing is selected, because no command selects an item in every file manager |

It is an operation like the others: the page POSTs `{"path": P}` to
`/api/reveal`, and a worker checks that the item is there (a link is shown
itself, not what it leads to) and runs the command. The program's output goes
nowhere; what it writes about a failure becomes the error line. File Explorer
ends with code 1 also after it opened its window, so its exit code is not
read. A reveal that is stopped kills the worker and leaves the program it
started to end by itself. The window opens on the machine the Commander runs
on, so the page offers Reveal, and the server takes the POST, only when the
browser addresses the Commander as `localhost`, `127.0.0.1` or `[::1]`. The
page names the file manager by the browser's own platform, which is then that
machine's.

Keys with Cmd, Ctrl or Alt are left to the browser. With the mouse: click moves
the cursor, Shift-click selects a range, Cmd/Ctrl-click selects one item, and a
double click opens a directory or inspects a file.

**Selection.** Moving without Shift keeps what is selected, so several separate
ranges can be selected. While Shift is held the range shrinks again when the
cursor goes back. A range that starts on a selected item deselects instead.
Opening another directory clears the selection. `..` cannot be selected.

## Inspector

It covers the opposite panel and follows the cursor. An image is shown, and
a sound or a video gets a player, by the file's extension. A sound or a video
starts when it is inspected, unless **auto-play** under the player is turned off
(remembered in the browser), and ends when the cursor moves on or the inspector
is hidden. Any other file
opens as hex when its first 8 KiB hold a zero byte, as markdown or html by its extension, and as raw
text (UTF-8) otherwise. Raw, hex and markdown show the same bytes, read 256 KiB
at a time as the reader scrolls to the end. A directory shows what it contains.

Markdown can come from anyone's repository, so showing it reaches nothing
outside: images on this disk are shown, remote ones are named and not fetched,
and only web links can be followed.

Html shows the file as a web page in a frame, with the styles, images and fonts
beside it, which `/files/<path>` below the prefix serves. The same rule holds: that
route's Content-Security-Policy turns scripts off and allows no source but the
route itself. The frame is `allow-same-origin`, which gives a page without
scripts no power, so that the Commander's keys work while the page has focus.
A page that draws itself with scripts shows only what is in its markup.

Run, for `.html` and `.htm` files, shows the page with its scripts on. It is
never chosen by itself, and the next file opens in its usual mode again.

The scripts may be anyone's, so the page runs at
`http://run-<token>.localhost:<port>/`, which is this same server and another
site to the browser: the app and the Commander are out of its reach. The server
answers every request to a name ending in `.localhost` before it looks at any
route, with the files of the page's folder and the folders under it, found by
the worker after it has followed links, and nothing hidden, so a `.env` beside
the page stays private. A page directly in the home directory is refused, as
its folder is everything. Whatever the worker refuses is a plain 404, and the
server's own failures there (busy, stuck, a disk that does not answer) keep
their status with a plain sentence, so a running page is never told a path.
The one other answer there is the server's 503 for a request it has no thread
for, the same `busy` line on every host, which names no path either. What is
left to the page: the web, and those files.
The token is 32 hex digits from `/dev/urandom`; a folder keeps its token until
the server restarts, and with it the page's storage and permissions. A page
is only run for a browser whose own `Host` is `localhost`, `127.0.0.1` or
`[::1]`, that is, one on the same machine. A host must therefore pass names
ending in `.localhost` on to the component too, at the same port as the
Commander (browsers resolve `.localhost` names to the machine itself).

Keys do not leave a running page that has been clicked; a click on the files
takes them back. The frame is not given the camera or the microphone, because
the browser would go by what the host's own page was allowed. "Open in a tab" is for
a page that needs them: there it asks for itself.

## Treemap

A directory opens as `info`, a few facts. `treemap` measures everything under
it and shows what takes up the space on the disk; a click zooms into a
directory. It is never started by itself, since a large tree takes a minute.

The measuring is a worker like the others, so that it can be killed, and it
runs at a low priority with four threads. Its life is tied to the request:
`GET /api/treemap` streams the worker's lines, which say five times a second how
far it is. When the page closes the request (the Stop button, another item,
another mode, a closed tab) the server kills the worker. A newer scan ends the
one before it.

Four threads read a tree of 2.7 million items in 30 seconds at normal priority,
where one thread took 103; that is why the measuring runs in parallel.

Sizes are what is used on the disk, as `du` counts: a file with several names
counts once. Other disks, network volumes and directories that are still in the
cloud are left out. What is under 1/4000 of the whole is gathered as "smaller
items". Of each directory only the 200 largest files are kept by name.

## State

Both directories are in the URL (`?left=…&right=…`), replaced as the reader
moves, so Back leaves the page in one step. Without them the page opens the
directories last shown in this browser, or home.

## Who may read

The server can read whatever its user can, so it answers only a browser that
the host allows. Three checks, for every request:

1. **Where it came from.** On a loopback port, a request from beyond loopback is
   refused. On a Unix socket the server cannot see the browser's address, so
   this check is the host's: it refuses browsers that are not on this machine
   (or puts a login in front), and keeps the socket in a directory only its user
   can enter. The socket file itself has mode 0600.
2. **The `Host` header.** Its name, with any port taken off, must be one from
   `--allowed-host` (default `localhost`, `127.0.0.1`, `[::1]`); the allowed
   names are given without a port. This stops a web page
   whose domain has been pointed at 127.0.0.1 (DNS rebinding). A name ending in
   `.localhost` can never be an allowed host; it belongs to run mode.
3. **The site.** A request that the browser marks as made by another site
   (`Sec-Fetch-Site` other than `same-origin` or `none`) is refused, so no page
   elsewhere can probe for files by embedding them. Browsers send that header
   only to HTTPS addresses and to loopback names, so a host reached by any
   other name is not protected by it from pages elsewhere embedding its files;
   such a host must be served over HTTPS.

The two POSTs, `/api/run` and `/api/reveal`, start something on the machine
the Commander runs on, so they pass two checks more: the `Host` name must be
one of that machine's own (`localhost`, `127.0.0.1`, `[::1]`), whatever
`--allowed-host` adds, and the body must be `application/json`, which no page
elsewhere can send without asking first, a question this server never answers.
Neither writes to the disk.

A refusal is `403`, in one line saying that files are shown only to a browser
the Commander's host allows. A name ending in `.localhost` is judged by run
mode alone, which serves only files of one folder; from beyond loopback it is
refused.

## The host's side

A host forwards a prefix to the socket with the path and query unchanged and
`Host` unchanged (the server tells the Commander's address from a running
page's by it), does not buffer answers (the waiting lines and Stop depend on
it), and closes its connection to the server when the browser closes its own,
which is what ends a disk operation. It sends `Connection: close`, because an
answer in lines needs HTTP/1.1, or a connection that closes after the answer;
HTTP/1.0 with keep-alive is refused with a 505. The README shows nginx. Rainbox
does it in `services/commander_host.py` (one server per web app process, built
with cargo when missing or older than its source, rebuilt while serving when a
source changes) and `webapp/commander_views.py` (the prefix, and the names
ending in `.localhost`).

## Dependencies

Three crates, pinned exactly: `serde` and `serde_json` for the messages, and
`tiny_http` for reading requests, with its defaults off. Only
`src/server/http.rs` names `tiny_http`; it reads requests with it and writes
every answer itself, so an answer can be flushed line by line and the library
can be replaced in one file. `Cargo.lock` is committed and builds use
`--locked`. The page's three libraries are copied into `web/vendor/`, so the
page needs no network; `VERSIONS` records where each came from and its SHA-256,
and a test checks them.
