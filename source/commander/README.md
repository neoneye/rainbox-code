# Commander

The Commander is a file manager for the browser, with two panels, tabs in each, and the keyboard to drive them. It lists directories, shows files (text with the colors of its language, hex, markdown, images, sound, video, web pages), shows a directory's images as thumbnails and each on the full screen, follows a file as it is written to, as `tail -f` does, reads a file through for its checksums, what it really is and what it is made of, and measures a directory: what takes up the space on the disk, how old and how large its files are, and on which days they were last modified. It tells how the directories of the two panels differ, and can show behind each row of a list how much of the directory the item takes up. It changes the disk in twelve ways only. Delete moves items to the Trash, after counting what would go and checking what stands in the way; nothing is erased. Rename gives one item another name in the directory it is in, and never takes the place of an item that is there. Duplicate makes a copy of one item beside it, under a name that is free. New directory and New file make an empty directory or file in the directory a panel lists, under a name that is free. Create symlink makes a link that leads to an item, in the directory of the other panel or beside the item, by its full path or a relative one. Edit, key E in the inspector, edits a file as it is shown and saves with Cmd + S or Ctrl + S. In raw it shows a text file of up to 2 MiB in a text field, and saves it by putting a new file in the place of the old one where that keeps everything about the file, and by writing into the file itself where it does not. In hex it writes over the bytes of a file of any size, with a cursor among the digits or in the text beside them, and saves only the changed bytes, where they are; the file keeps its length. A file that another program changed meanwhile is not written over without asking. Copy and Move take items to the directory of the other panel. They look at everything that would go first, and do not start while something stands in the way: an item that cannot be copied whole, a disk with too little room, a name that is taken. While they run, a bar shows how much is done, how much is to go, and about how long that takes. Upload writes files that are chosen in the browser's own window for that into the directory a panel lists, with the same bar, and never takes the place of an item that is there. Download is the other way and changes nothing: the browser saves files of a panel where it keeps its downloads. Extract unpacks a zip, tar, tgz or gz file beside it, under a name that is free, and Compress packs the selected items into a new archive of one of these kinds in their directory; both have the system's own programs do the work and show the same bar while they run, and neither takes the place of an item that is there. Reveal shows an item in the file manager of the machine it runs on (Finder on macOS, File Explorer on Windows, and whatever `xdg-open` opens a directory with elsewhere). Open opens one item with the app that machine has for it, or with one chosen among the apps it offers. Search looks through everything under the directory of a panel, for a text in the names of the items or inside the files, read as the very characters or as a regular expression, and lists each find with the text around it. A panel can also be taken to a path that is typed or pasted, or to one of the favorites its host keeps, put in another order, and filtered down to some of its items. All of these are reached from one box, the Action wizard, which Shift + Space opens. It is one program, `commander serve`, with its own page inside it. A web application can host it by forwarding one path prefix to the program's Unix socket, and the program can also run alone on a loopback port. How it works, and why, is in [DESIGN.md](DESIGN.md).

It runs on macOS and Linux.

## Build and test

You need Rust with `cargo`. Run these in this directory:

```
cargo build --release --locked
cargo test --locked
```

The program is `target/release/commander`. Keep it where it was built: the server starts a copy of itself, `commander worker`, for everything it does on the disk.

Some tests use tools outside Rust: one checks the page's libraries with `shasum`, and those of the page's logic run it with `node`. A test whose tool is not installed says so and is skipped. The tests of Search run the matching programs this machine has: the system's `grep`, and `rg` when ripgrep is installed, in which case they also check that the two find the same.

## Run it alone

```
target/release/commander serve --listen 127.0.0.1:7878
```

Then open `http://127.0.0.1:7878/`. The program says where it listens on its standard error. It starts in the home directory when the page names no directory. The home directory is read from `HOME`, which must be set to an absolute path; otherwise the program says "cannot start" and exits with status 1.

`sample/` holds files to try the page on by hand: text, markdown, a picture, a sound, a page with a script, files of several sizes for the treemap, a log, a file of several kinds of bytes, two directories to compare, and a stand-in worker that makes one directory hang. `sample/README.md` says what each is for.

Give the server at least 1024 open files. It holds a few for each connection, each read in progress and each worker that has not let go, and a process started by macOS's launchd may have only 256; a server that runs out stops taking requests, kills its workers and exits. In the shell that starts it:

```
ulimit -n 1024
```

## Options

Exactly one of `--listen` and `--socket` is needed. An unknown option, or a value that is wrong, stops the program with a sentence that names it and exit status 2. There is no `--help`.

| Option | Meaning |
|---|---|
| `--listen ADDRESS` | Listen on a loopback address and port, such as `127.0.0.1:7878` or `[::1]:7878`. An address that is not loopback is refused. |
| `--socket PATH` | Listen on a Unix socket, for a program that hosts the Commander. The socket file is made with mode 0600. A file left by a server that has ended is replaced; one that is in use is refused. |
| `--base-path PREFIX` | The prefix the host forwards, such as `/commander`. It begins with `/` and holds only letters, digits and `-._~/`. Default: none, so the page is at `/`. |
| `--allowed-host NAME` | A name a browser may address the server by, without a port. May be repeated. Default: `localhost`, `127.0.0.1` and `[::1]`. A name ending in `.localhost` is refused here; those belong to run mode, below. |
| `--exit-with-parent` | End, and end every worker, when standard input closes. Standard input must be a pipe the host holds open: a closed input, or `/dev/null`, which a service manager often gives a program, ends the server at once. |
| `--web-directory PATH` | Read the page's files from this directory instead of from inside the program, so the page can be worked on without a rebuild. |

`commander worker` is for the server's own use. It takes no options.

### For tests

Seven environment variables exist so that the tests can stand in a slow or silent disk, and programs for the file manager, the apps and the Trash. A real setup does not set them. `COMMANDER_WORKER` is the program the server starts as a worker, instead of itself. `COMMANDER_HEADER_LIMIT_MS` (default 10000) is how long a worker may take to begin answering a file request, and `COMMANDER_BYTES_LIMIT_MS` (default 30000) is how long it may then go without sending anything; both are in milliseconds. `COMMANDER_REVEAL_PROGRAM` is a program a worker runs to reveal an item, with the item's path as its one argument, instead of the desktop's own; with it no window opens while the tests run. `COMMANDER_OPENERS_PROGRAM` is a program a worker asks which apps open an item, with the item's path as its one argument, instead of the desktop; it writes one JSON object, `{"default": APP, "others": [APP, ...]}`, where an APP is `{"id": ..., "name": ...}` and `default` may be null. `COMMANDER_OPEN_PROGRAM` is a program a worker runs to open an item, instead of the desktop's own: it gets the item's path, and after it the id of the app when one was chosen, or the word `chooser`; with the two no app starts while the tests run, and they do not depend on what is installed. `COMMANDER_TRASH_PROGRAM` is a program a worker runs to move an item to the Trash, with the item's path as its one argument, instead of the desktop's Trash; with it nothing of the tests reaches the real Trash.

### Stopping the server

A host starts the server with `--exit-with-parent` and keeps the server's standard input open, as a pipe that it never writes to. When that closes, because the host has ended or has closed it on purpose, the server ends every worker, removes its socket and exits. A plain termination signal ends the server but can leave a worker that is in the middle of a long read until that worker's next write.

## Hosting it

A host is a web application, or a proxy such as nginx, that lets browsers reach the Commander at a path prefix of its own site, for example `https://files.example/commander/`. The host starts the server on a Unix socket:

```
commander serve --socket /path/to/private/commander.sock --base-path /commander --exit-with-parent
```

Add `--allowed-host files.example` for the name browsers use for the host, unless it is `localhost`, `127.0.0.1` or `[::1]`. The prefix in `--base-path` is the one the host forwards. The host starts the server with at least 1024 open files, as under "Run it alone".

A host that browsers reach by a name that is not a loopback name, such as `files.example`, must be served over HTTPS. Browsers send `Sec-Fetch-Site` only to HTTPS addresses and to loopback names, and without it the server cannot tell a page elsewhere that embeds the host's files (an image, a script) from the Commander's own page.

What the host does:

1. **Forwards the prefix as it came.** Every request under the prefix goes to the socket with its path and query unchanged and its `Host` header unchanged. The server tells its own address from a running page's by `Host`, and builds addresses from it. When the browser reaches the host over HTTPS, the host also sets `X-Forwarded-Proto: https`: html mode's Content-Security-Policy names the address of the files beside a page, and with this header that address begins with `https://`.
2. **Does not buffer answers.** While the disk is slow the server sends a short "waiting" line four times a second, and the page's Stop button depends on seeing it. A host that holds an answer back until it is complete shows nothing and cannot stop anything.
3. **Passes a request's body on as it comes, whatever its size.** An uploaded file is the body of a request, and can be as large as a file can. A host that reads the whole body first holds the file in its memory, and one that caps the size of a body refuses large files.
4. **Closes its connection to the server when the browser closes its own.** That is the only way an operation on the disk ends: the server notices that the connection is gone and kills the worker doing the read. A host that keeps the connection open lets a read run on after the reader has left.
5. **Decides which browsers may ask.** Over a Unix socket the server cannot see where a browser is, so it cannot tell a browser on this machine from one on the other side of the world. The Commander can read and change whatever the server's user can. The host must refuse browsers that are not on this machine, or put a login in front. The server still checks the `Host` header and the browser's `Sec-Fetch-Site` header, but that does not replace this.
6. **Also forwards names that end in `.localhost`.** A web page started with Run (a page with its scripts on) is served from `run-<token>.localhost`, a name of its own so that the page cannot reach the Commander. Browsers send these names to the machine they run on, at the same port as the host. The host must pass them to the server like the prefix, whatever their path, again with `Host` unchanged.

The socket belongs in a directory that only the host's user can enter, such as one made with `mkdir -m 700`. The server also makes the file itself private (mode 0600), but the directory is what keeps other users out.

### The host's page

The host can show the Commander inside its own page with three lines, with the prefix of `--base-path` in place of `/commander`:

```html
<link rel="stylesheet" href="/commander/static/commander.css">
<div id="commander"></div>
<script src="/commander/static/commander.js"></script>
```

The element with the id `commander` is filled with the two panels, and takes the full height of its parent, so the parent needs a height. The script finds the prefix from its own address. Without a page of its own the host can send browsers straight to the prefix, where the server serves a page that holds just these lines.

A host can give the Commander favorites: directories that its Action wizard lists under Favorites and goes to. The Commander stores none. The host names an address on the element, and the page reads the favorites there each time the wizard shows them:

```html
<div id="commander" data-favorites="/my/favorites"></div>
```

A GET to that address answers with JSON, the favorites in the order they are shown, and optionally the path on the host where they are edited, which the wizard links to:

```json
{"favorites": [{"name": "Documents", "path": "/Users/you/Documents"}], "settings": "/my/settings"}
```

Without `data-favorites` the action is listed as off.

A host can also choose which languages the inspector colors, where it wants something else than `web/languages.json` has, by the ids in that file:

```html
<div id="commander" data-languages='{"swift": true, "less": false}'></div>
```

### nginx

```nginx
location ~ ^/commander(/|$) {
    # Only browsers on this machine; a login may take the place of these lines.
    allow 127.0.0.1;
    allow ::1;
    deny all;
    proxy_pass http://unix:/path/to/private/commander.sock;
    proxy_http_version 1.1;
    proxy_buffering off;
    proxy_request_buffering off;
    client_max_body_size 0;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header Connection close;
}
```

By default nginx forwards HTTP/1.0, which works; `proxy_http_version 1.1` is recommended. `proxy_buffering off`, `proxy_set_header Host $host` and `proxy_set_header Connection close` are required: the first for the waiting lines, the second for the `Host` check, and the third so that the connection closes when the browser's does. `proxy_request_buffering off` and `client_max_body_size 0` are for Upload: without the first nginx writes a whole uploaded file to a temporary file of its own before the server sees a byte, and without the second it refuses a file larger than 1 MB. For Run, when the host listens on a port other than 80, use `proxy_set_header Host $http_host;` instead of `$host`, in both blocks: `$host` drops the port, and the address of a running page is built from the `Host` header including its port. The pattern matches `/commander` and everything under `/commander/`, and not `/commanderx`. `proxy_pass` has no path after the socket, so the path reaches the server unchanged. The `allow` and `deny` lines let only browsers on this machine reach the location; without them, anyone who can reach nginx can read every file the server's user can, and delete, rename, copy and move wherever that user may, since a client that is not a browser sends whatever `Host` it likes and no `Sec-Fetch-Site`. A login may take their place.

For run mode add a `server` block on the same port that forwards every path with the same lines:

```nginx
server {
    listen 80;
    server_name *.localhost;
    location / {
        # Only browsers on this machine; a login may take the place of these lines.
        allow 127.0.0.1;
        allow ::1;
        deny all;
        proxy_pass http://unix:/path/to/private/commander.sock;
        proxy_http_version 1.1;
        proxy_buffering off;
        proxy_set_header Host $host;
        proxy_set_header Connection close;
    }
}
```

The address of a running page always begins with `http://`, so the host answers these names over plain HTTP. Run works only when the browser reaches the host as `localhost`, `127.0.0.1` or `[::1]`: for any other name, such as `files.example`, the server refuses to start a page, with "a page runs only in a browser on the machine the Commander runs on".

An example host in Python is in the Rainbox repository: `source/services/commander_host.py` starts the server and forwards requests, and `source/webapp/commander_views.py` serves the page and applies the rules above.

## Dependencies

The program uses four crates, each pinned to one exact version in `Cargo.toml`:

| Crate | Version | Used for |
|---|---|---|
| `serde` (with `derive`) | 1.0.230 | Describing the messages between the page, the server and the workers. |
| `serde_json` | 1.0.157 | Reading and writing those messages as JSON. |
| `tiny_http` (default features off) | 0.12.0 | Reading HTTP requests. Only `src/server/http.rs` uses it; the server writes every answer itself. |
| `trash` | 5.4.2 | Moving an item to the desktop's Trash: Finder's on macOS, the Recycle Bin on Windows, the freedesktop.org Trash elsewhere. Only `src/worker/trash.rs` uses it. |

The `trash` crate says of itself that it is unmaintained and that 5.4.2 is its last release: no fixes will come. It is used because it is the one crate that knows all three desktops' Trash, and it is called in one function, `move_to_trash`, so that it can be replaced there. It brings crates of its own, which `Cargo.lock` pins as well: `objc2` and `objc2-foundation` on macOS, `libc`, `jiff` and `urlencoding` on Linux, `windows` on Windows, and `log` everywhere.

`Cargo.lock` is committed, and every build and test uses `--locked`, so a build never takes a version nobody has looked at.

Search uses a program that is not a crate. Its matching is done by [ripgrep](https://github.com/BurntSushi/ripgrep) (`rg`) when that is installed, in a directory of `PATH`, in `/opt/homebrew/bin`, `/usr/local/bin` or `/usr/bin`, or in `~/.cargo/bin`; otherwise by the system's `grep`, so nothing needs installing. The two find the same, with one difference a user meets: a regular expression is read by ripgrep in the syntax of Rust's `regex`, and by grep as an extended expression (`grep -E`). The page says which of them ran.

Extract and Compress use programs that are not crates either: `unzip` and `zip` for zip files, `tar` for tar and tgz files, and `gzip` for gz files and, with `tar`, for packing a tgz. macOS has all four; on Linux `zip` and `unzip` may need installing, and until then the page says which program is missing when a zip file is asked for. The worker tests of zip files are left out where the two are not installed.

The page uses three libraries, copied into `web/vendor/` and built into the program: marked (markdown to HTML), DOMPurify (makes that HTML safe) and highlight.js (finds the colors of code; the colors themselves are in `commander.css`). `web/vendor/VERSIONS` lists each file with its version, the address it came from and its SHA-256 checksum, and the test `vendored_files_match_their_checksums` in `tests/web.rs` checks every file against it.

### Updating a crate

1. Change the version in `Cargo.toml`, keeping the `=`.
2. Run `cargo update -p NAME` (without `--locked`, since this is what changes `Cargo.lock`).
3. Run `cargo build --release --locked` and `cargo test --locked`.
4. Commit `Cargo.toml` and `Cargo.lock` together.

### Updating a page library

1. Download the new file from its address in `VERSIONS` with the new version in the address, and put it in `web/vendor/` under the same name.
2. Run `shasum -a 256 web/vendor/NAME`.
3. In `VERSIONS`, replace the version, the address and the checksum on the file's line.
4. Run `cargo test --locked`, then open the page and look at a markdown file and a source file, which are what the libraries draw.
5. Commit the file and `VERSIONS` together.
