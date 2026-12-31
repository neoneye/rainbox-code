# Commander — design

The Commander is a file manager with two panels, driven by the keyboard. It
lists directories, shows files, searches them and measures what takes up
space, and it changes the disk in twelve ways: **Delete** moves
items to the Trash, where they can be taken back from, **Rename** gives
one item another name where it is, **Duplicate** makes a copy of one item
beside it, **New directory** and **New file** make an empty item in the
directory a panel lists, **Create symlink** makes a link that leads to one
item, **Copy** and **Move** take items to the
directory of the other panel, **Upload** writes files that are chosen in the
browser into the directory a panel lists, **Extract** unpacks an archive
beside it, **Compress** packs items into a new archive in their directory, and **Edit**, in the inspector, saves
the text or the bytes of a file that were changed there. Nothing else it offers writes to the disk. **Download** goes the other way: the browser saves files of a panel where it keeps its downloads. Five actions start another
program: Reveal the desktop's file manager, Open an app that opens an
item, Search the program that does its matching, ripgrep or grep, and Extract
and Compress the programs that unpack and pack, `unzip`, `zip`, `tar` and `gzip`. It is a component of its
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
| `/files/<path>`: a file for the inspector, and for a download | `src/server/files_route.rs` |
| Run mode, at `run-<token>.localhost` | `src/server/run_host.rs` |
| What a POST carries, and from whom it is taken | `src/server/posted_path.rs` |
| `/api/reveal`: an item shown in the file manager | `src/server/reveal.rs` |
| `/api/openers` and `/api/open`: the apps that open an item, and the item opened with one | `src/server/open.rs` |
| `/api/assess` and `/api/trash`: the two requests of Delete | `src/server/delete.rs` |
| `/api/rename`: an item given another name | `src/server/rename.rs` |
| `/api/save` and `/api/patch`: a text written as the content of a file, and bytes written over bytes of one | `src/server/save.rs` |
| `/api/duplicate`: a copy of an item, made beside it | `src/server/duplicate.rs` |
| `/api/create`: a new, empty directory or file | `src/server/create.rs` |
| `/api/symlink`: a new symlink to an item | `src/server/symlink.rs` |
| `/api/survey` and `/api/transfer`: the two requests of Copy and Move | `src/server/transfer.rs` |
| `/api/upload`: a file the browser sends, handed to a worker piece by piece | `src/server/upload.rs` |
| `/api/downloads`: how far the downloads are that the page follows, and the count of what was sent of each | `src/server/downloads.rs` |
| `/api/extract` and `/api/compress`: an archive unpacked beside it, and items packed into a new archive | `src/server/archive.rs` |
| The page and its libraries, from inside the program | `src/server/static_files.rs` |
| The worker: reads one operation, runs it, writes lines | `src/worker/mod.rs` and one file per operation: `list.rs`, `read_part.rs`, `measure.rs`, `send_file.rs`, `compare.rs`, `resolve_page.rs`, `permissions.rs`, `symlink.rs`, `reveal.rs`, `open.rs` (both of Open's), `assess.rs`, `trash.rs`, `rename.rs`, `duplicate.rs`, `create.rs`, `survey.rs`, `transfer.rs`, `search.rs`, `follow.rs`, `read_text.rs`, `save.rs`, `patch.rs`, `receive.rs`, `extract.rs`, `compress.rs`; `archive.rs` for what the last two share: the kinds of archive, and how a program that unpacks or packs is started and listened to; `items.rs` for what is never moved to the Trash or renamed, `copy_tree.rs` for the copying that Duplicate, Copy and Move share, `volume.rs` for what a disk is asked before it is written to, `access.rs` for what the user may do with an item, `hidden_data.rs` for which extended attributes are suspicious, `ages.rs` for the times of the files a measuring sees, `strip.rs` and `timeline.rs` for the two drawings of Insight, `progress.rs` for the lines that say how far an operation is, `desktop.rs` for starting a program of the desktop |
| Page shell, logic, treemap, the other drawings and styles | `web/index.html`, `web/commander.js`, `web/commander-treemap.js`, `web/commander-charts.js`, `web/commander.css` |
| Languages that are colored, and the worker that finds their colors | `web/languages.json`, `web/commander-colors.js` |
| Markdown, sanitizing and highlighting libraries | `web/vendor/` |
| Tests | `src/` (beside the code), `tests/http.rs`, `tests/worker.rs`, `tests/web.rs` |

The page learns its prefix from its own script's address (everything before
`/static/`), so it works under any prefix a host gives it.

## Server and workers

The server never touches the disk it shows. Whatever is done there, a read or
a change, is an *operation*, and each
operation is a process of its own: the server starts `commander worker`, writes
the operation to its standard input as one line of JSON, and relays what the
worker writes. There are twenty-eight operations: list a directory, read part of a
file, read a file whole as text to be edited, follow what is added to a file, measure a directory, tell what each item of a directory takes up, compare two directories, search below a directory for a text, tell an item's permissions and who owns it, read a file through for its checksums and what it is made of, check whether a file is a page that may run, send a
file's bytes, send a file for a running page, reveal an item in the file
manager, ask which apps open an item, open an item with one, assess what a
delete would take, survey what a copy or a move would
meet, move items to the Trash, rename an item, duplicate an item, make a new
directory or file, copy or move items, save a text as the content of a file, write bytes over bytes of a file, receive a file that is uploaded, whose bytes follow the operation's line on the worker's standard input, unpack an archive, and pack items into an archive. Only the last ten change the disk. The worker answers in lines of JSON
(a listing, an error, progress, a find, a step of a following, a text, a tree, sizes, a comparison, an insight), or with a header line followed by raw
bytes.

The reason is that work on a disk can hang for good: a network volume that has
gone away, a cloud folder that is not there, a damaged disk. A thread cannot be
stopped while it waits for the disk; a process can be killed. So the server
stays free of the disk, and what hangs costs one worker, never the server.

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
worker back instead of filling the server's memory. A worker that measures a
directory, compares two, or searches one, runs at a low priority
(`nice -n 10`), and so does the matching program a search starts.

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
| Shift + Tab | the next tab of the panel, and after the last the first | the next tab of the list beside it |
| ↑ ↓ PageUp PageDown Home End | move the cursor | scroll |
| Option + ↑ and Option + ↓ on a Mac, Alt + ↑ and Alt + ↓ on Windows and Linux | the cursor a page up or down, as PageUp and PageDown do; for a keyboard without those keys | scroll a page |
| Cmd + ↑ and Cmd + ↓ on a Mac, Ctrl + ↑ and Ctrl + ↓ on Windows and Linux, Ctrl + Home and Ctrl + End | the cursor to the first or the last row, as Home and End do; the first two pairs are for a keyboard without those keys | scroll to the top or the end |
| ← → | among thumbnails, the tile before or after | scroll sideways |
| Shift + those | select the rows the cursor leaves, one at a press of ↑ or ↓ | scroll |
| Enter | open the directory, or show the image on the full screen | show the image on the full screen |
| Shift + Enter | list the directory in the other panel; the keyboard and the cursor stay, and an inspector there is hidden | — |
| Shift + Backspace | parent directory, cursor on the one just left | — |
| Backspace | take back the last letter typed in the list (see the filter picker, under Filter); with nothing typed, nothing | zoom out of the treemap |
| a letter or a digit, of any alphabet, or a sign that is usual in names: `. _ - + , @ # % & = ~ ! ( ) '` | filter the list by a typed name, while the panel's filter is on auto | — (a digit: see below) |
| Space | inspect the item in the opposite panel | hide the inspector |
| Shift + Space | open the Action wizard on what is selected | open it on the inspected item |
| 1 2 3 4 5 6 | a digit of a typed name | info, raw, hex, markdown, html, run (while inspecting a file) |
| 7 | a digit of a typed name | image, audio or video, for a file that is one |
| 0 | a digit of a typed name | auto: a file as what it is, the way it opens by itself |
| 8 | a digit of a typed name | follow: the end of a file, and what is added to it as it is written |
| 9 | a digit of a typed name | insight: a file read through, for its checksums, what it really is, and what it is made of |
| E | edit what is shown: the text of a file in `raw`, its bytes in `hex`; in a list whose filter is on auto it is a letter of a name | edit what is shown |
| Cmd + S or Ctrl + S | save, while a file is edited | the same |
| 1 2 3 4 | a digit of a typed name | info, treemap, age, calendar (while inspecting a directory) |
| P | play or pause a sound or a video that is inspected; in a list whose filter is on auto it is a letter of a name | play or pause |
| Esc | stop a wait, else show every item again in a list that typed letters filter, else clear the selection | stop a wait; it does not hide the inspector, which Space does |
| ? | show the help sheet of the keys | the same |

**The help sheet.** The button *keybindings*, which is all that stands on
the line under the panels, and the key ? show a sheet over both panels that explains
every key, in four tabs: **1 basic** has the keys that are enough to get
around (Tab, Shift + Tab, ↑ ↓, Enter, Shift + Backspace, the letters, digits and signs that filter a list, Space), **2 medium** has selecting and
Shift + Space with the keys of the Action wizard, **3 advanced** has all
the others: the faster ways to move, what Esc does where, the keys of the
inspector and of an edit, and **4 unavailable** has the keys the Commander
cannot use, each with who takes it. In the sheet 1, 2, 3 and 4, keys that
lie beside one another, or ← → choose a tab, ↑ ↓
PageUp PageDown Home End and Option or Alt with ↑ ↓ scroll it, and Esc, ?, the Close button, which
has Esc on it, or a click beside the sheet close it. While it is shown it takes every key, so nothing
happens behind it, and its clicks do not move the keyboard: a file that is
edited is as it was when the sheet closes. The text of the rows can be
selected with the mouse and copied with the browser's own key; a field that
had the keyboard gets it back when the sheet closes. What the sheet says is one table
in the page's script (`KEY_HELP`), so a key that is added is explained there.

**Keys that are not given a meaning.** A page in a browser does not get
every key, and a keyboard does not have every key, so a new key of the
Commander is chosen outside of these:

| Keys | Why not |
|---|---|
| Cmd + ← and Cmd + → on a Mac, Alt + ← and Alt + → on Windows and Linux | the browser goes back and forward in its history |
| Cmd + a digit on a Mac, Ctrl or Alt + a digit on Windows and Linux | the browser jumps to the tab with that number |
| Ctrl + Tab | the browser goes to its next tab |
| Cmd or Ctrl + T, and Cmd or Ctrl + W | the browser opens and closes a tab |
| Ctrl + ← and Ctrl + → | macOS changes desktop |
| Cmd + Space | macOS opens Spotlight |
| the Windows key with anything | Windows and the Linux desktops keep it for themselves; with an arrow it moves the window |
| Ctrl + Alt + ← and → | many Linux desktops change workspace |
| F1 to F12 | the browser has several (F5 reloads, F11 is the full screen, F12 the developer tools, and in Firefox F3 finds and F7 is caret browsing), and on many laptops an F-key needs Fn held down |
| PageUp, PageDown, Home, End, by themselves | many laptop keyboards have none of their own, only Fn with an arrow. They do what they say where they are, and nothing can be done with them only |
| `[`, `]`, `{`, `}`, `\` and other punctuation | where it is depends on the layout of the keyboard. On many European layouts it needs Option or AltGr, and some of it a third key as well: the backslash is Shift + Option + 7 on several Mac layouts |

The arrows up and down make a ladder with what is held: by themselves a
row, with Option (Alt outside of a Mac) a page, with Cmd (Ctrl outside of a
Mac) the top or the bottom. Safari scrolls a page with Option and an arrow,
and no browser takes Alt + ↑ or Alt + ↓ from a page, as they take Alt + ←
and Alt + →. In a field these keys stay the browser's: there they move the
caret by a paragraph.

Ctrl + ↑ and Ctrl + ↓ are macOS's too, for Mission Control and the windows
of the app, and free on Windows and Linux: there they go to the top and the
bottom, as Cmd + ↑ and Cmd + ↓ do on a Mac, where the Windows key cannot.
A key is explained for every system it is on: the users of the Commander
are not all on a Mac.

The help sheet has these on its last tab.

The page tells a key where it acts: a mode's key on its button in the
inspector's head or on its row in the picker there, the key of a button in a
wizard on that button, and P under a player. The keys of the panels are not
written out on the page: the help sheet has them, on its first tab.

**Where a list is scrolled.** A panel notes how far the list of a directory
is scrolled when it leaves it, and shows the list there again when it comes
back within fifteen minutes, so the way into a directory and out of it leaves
the rows where the eye left them. This holds while the row of the cursor is in
sight there. After a longer time the place is likely no longer of use, and it
is forgotten: the row of the cursor is then in the middle of the list, as it
is whenever a directory is shown with the cursor on an item that the kept
place does not show. Each panel keeps this for itself, on the page only.

**The Action wizard.** Shift + Space opens a box in the middle of the page. It
acts on the selected items, or on the item under the cursor when nothing is
selected; opened in the inspector it acts on the inspected item. It has up to
three pages, and its title says where in them the reader is:

1. **Action** lists Delete (to the Trash), Copy, Move, Reveal, Rename, Swap,
   Copy path, Duplicate, Sort, Reload, Open, New directory, New file, Go to, Search, Download, Upload, Extract, Compress, Favorites, Size bars, Compare, New tab, Close tab, Create symlink and Thumbnails, the
   first ten each with a digit as its key, and greys out
   what cannot be done with a line that says why. Copy and Move need a directory to transfer to, which is the one the
   other panel lists, so they are off while the other panel shows the
   inspector, while both panels list the same directory, and in the inspector.
   Reveal shows one item, Rename names one, Duplicate copies one, Open
   opens one, Extract unpacks one and Create symlink links to one, so they are off when several are selected. A listing says
   whether the Commander may change its directory (the worker asks the system
   with `test -w`, which counts the permission letters, the access control
   list and a disk that takes no writing), and in a directory that may not be
   changed Delete, Move, Rename, Duplicate, New directory, New file, Upload, Extract and Compress are
   off, as Copy and Move are when the other panel lists such a directory. A
   directory where only the owner of an item may remove it, as `/tmp`, counts
   as one that may be changed, and what the system refuses there is said
   when it is tried. Swap is about the panels, Sort and Reload about a
   panel's list, Go to about where a panel is, and Search about the directory a panel lists, so they are never off. New directory, New file and Upload are about
   the directory a panel lists and need no item. Download needs a file among the items, and Extract a file whose name says an archive.
   Favorites is about where a panel is, as Go to is, and is off only on a page whose host keeps no favorites.
   Size bars and Thumbnails are about a panel's list, and Compare about the directories of both panels, so it is off while one of them lists none or both list the same.
   New tab and Close tab are about the tabs of a panel, and Close tab is off while there is one.
   Create symlink is off only when neither the directory of the item nor the one of the other panel can take the link.
2. **Action → Delete** says what the chosen action would do, and names the
   items when there are several. For Delete it also counts what would go, and
   for Copy and Move it looks at everything that would.
3. **Action → Delete → Confirm** is the page where Delete is started. Copy
   and Move have such a page too. The button that starts the action is red
   on all three, because it changes the disk; no other button in the wizard
   is. Reveal, Rename, Duplicate, Sort, New directory, New file, Go to, Search, Extract, Compress, Favorites, Compare and Create symlink are
   started from their second page, and Swap, Copy path, Reload, Download, Upload, Size bars, Thumbnails, New tab and Close tab from the list. Open's third page is
   not a Confirm page: it is **Action → Open → Open With…**, the list of
   apps.

On the first two pages of Delete, Copy and Move nothing changes the disk, so
Enter can be pressed through them without care. The last row of each page has the way back at its
left and the way on at its right, each button with its key: Esc goes to the
page before, and out of the wizard from the first page; Enter goes to the next
page, and on an action's last page starts it. On the first page ↑ ↓ or
1 2 3 4 5 6 7 8 9 0 choose, 0 being the tenth. Only a digit is such a key.
Letters narrow the list instead: it shows the actions whose name has the typed
letters in their order, with whatever else between them, in either case. So
`eee` leaves Delete alone, as the pattern `e.*e.*e` would, and `op` leaves
Copy, Copy path and Open. A row keeps its digit while the list is narrowed, and
the choice goes to the first row whose name begins with the letters, so `do`
is Download though New directory has the letters too; when no name begins with them
it goes to the first row that is left and can be chosen, unless the chosen one
is still there. Under the list a line shows the letters; Backspace
takes the last one back, and Esc all of them, before the next Esc closes the
wizard. When no name has the letters the page says so, and Enter does nothing.
Shift + Space closes the wizard from any page, and while it
is open every key is its own. A key that is held down does not repeat Enter.

**Copy** and **Move** take the items to the directory the other panel lists.
Their second page starts looking as soon as it opens, at the items and at
everything under them, and a line says how far it is. When the looking is done
the page says how much there is (directories, files, links, bytes), about how
much room that takes and how much the destination's disk has free. Under that,
in amber, is what is worth knowing before it starts: links, aliases, locked
items, a disk that keeps no permissions. And in red what stands in the way,
each kind once with the first few items it is about; while there is any, Next
stays off, so a copy that would break off halfway is not started. The section
*Copy and Move* below lists both. A move within one disk is a renaming, and
the page says so in place of the totals: nothing is copied, and nothing under
the items needs looking at.

On the third page Enter starts. A bar fills as it goes, and the line under it
says how much is done and how much is to go, in bytes and in items, and about
how long that takes: "Copied 12.0 MB of 52.4 MB, 40.4 MB to go · 3 of 6 items
· about 20 s left". The time is judged by the speed of the last ten seconds,
so it follows a disk that gets slower, and it is left out until there is a
speed to judge by. A renaming is counted in items alone. Esc stops: the items
done by then are in the destination, the one in work may be left there as an
unfinished copy, under its name with `.partial` added, and the rest are
untouched. Once it is over the page stays and can only be closed: with any
key when everything went, with Esc when the page has something to tell that
went wrong (see *Closing a page that is over*, below). It says
what went, how long that took and how fast it was ("Copied 3 items, 52.4 MB.
It took 12 s, 4.4 MB per second."; a renaming is told without a size or a
speed), and when some items stayed, or it was stopped or failed, which and
why. Either way the panels that list either directory list it again.

**Delete** moves the items to the Trash. Its second page starts counting as
soon as it opens: every item under the selected ones, by kind (directories,
files, and what is neither), and the bytes in the files, counted as the foot
of a panel counts them, so the two figures agree. A file that is kept in the
cloud has its size and takes no room on this disk; when there are such files,
a second line says how many, and what the items take here. While it
counts, a line says how far it is, and Next is off. When the counting is done
the page says the totals, and Next lights up, unless something stands in the
way; then the page says what, in red, and Next stays off:

- an item that would stay, each with its reason: it is locked, it is a
  directory the user may not change, it is someone else's in a directory that
  lets only owners remove, it is not there any more, or it is one of the items
  that are never moved (below);
- or, for all of them at once, that nothing can be taken out of the directory:
  no permission to change it, or a disk that is read-only.

A counting that fails or is stopped leaves the page with the reason, and Enter
counts again. Esc leaves the page and gives the counting up.

On the third page Enter deletes. A line says how many items have been moved,
and Esc stops: the items moved by then are in the Trash, and the rest stay.
When every item went, the wizard closes. When some stayed, or the moving was
stopped or failed, the page says which and why, and can only be closed,
because what it lists is no longer what is there. Either way every panel that
lists the directory lists it again, with the cursor on the row where it was.

**Closing a page that is over.** Esc is the key that stops: a copy that takes
five minutes, an unpacking, a delete. It would be the wrong key for a page
that only says "Moved Archive.zip", where there is nothing to stop. So once an
action is over and did all it was asked to, any key closes its page, and the
button says so: **Any key** Close. The key does nothing else. A key that is
held down does not count, or the Enter that started an action which was over
at once would close its page before it is read; neither does a key that only
goes with another, such as Shift. A page that says what went wrong, that the
action was stopped, or which items stayed behind is closed with Esc alone, so
that a key pressed in passing does not take it away unread.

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

**Open** opens one item with an app, as a double click in the file manager
does. It is the last choice of the list and has no key of its own, since the
ten digits are taken: ↑ and ↓ reach it, and so does typing letters of its
name. **Action → Open** has two rows, chosen with ↑
and ↓ or 1 and 2:

- **Open**, with the name of the app the desktop has for the item. Enter
  opens the item with it and closes the wizard.
- **Open With…**, with how many apps there are to choose among. Enter goes on
  to **Action → Open → Open With…**, which lists every app the desktop offers
  for the item, the usual one first and marked, each with where it is,
  because two apps can have one name. ↑ and ↓ choose, Page Up, Page Down,
  Home and End move faster, and Enter opens the item with the chosen app.

The page asks for the apps when it opens, and both rows are off until the
answer is there. An item that no app is set for has only the second row; one
that no app is offered for has neither. When the asking fails, the first row
stays, without a name, and the second says what went wrong: the item can
still be opened, since that needs no list. Nothing here is red, because
nothing on the disk changes. What the item does then is the app's business: an
item that is itself a program is started.

What is asked of the desktop depends on which it is:

| Desktop | Which apps | Open | Open with a chosen app |
|---------|-----------|------|------------------------|
| macOS | `osascript` runs a script of a few lines that asks the workspace which apps open the item, and which one is usual | `/usr/bin/open PATH` | `/usr/bin/open -a APP PATH` |
| Windows | not asked: Windows has a window of its own to choose an app in | `explorer.exe PATH` | `rundll32.exe shell32.dll,OpenAs_RunDLL PATH`, which shows that window |
| any other | `gio info` tells the item's type, `gio mime` the apps of that type, and each app's desktop file its name | `xdg-open PATH` | `gio launch DESKTOP_FILE PATH` |

So on Windows the first row names no app, the second says that the system
asks which app, and Enter on it opens Windows's window instead of a third
page. An app is known by an id: its path on macOS, the path of its desktop
file elsewhere. Desktop files are looked for in `applications` under the
user's data directory and then the system's (`XDG_DATA_HOME`,
`XDG_DATA_DIRS`), and an app whose file is not found is left out, because it
could not be started.

These are two operations: the page POSTs `{"path": P}` to `/api/openers`,
and `{"path": P}`, `{"path": P, "app": ID}` or `{"path": P, "chooser": true}`
to `/api/open`. The worker that opens with a chosen app asks the desktop for
the item's apps again and starts the app only when it is one of them, so a
request cannot make the Commander start a program of its own choosing. Like
Reveal, both are for a browser on the machine the Commander runs on, the
program's output goes nowhere, and what it writes about a failure becomes the
error line.

**Rename** gives the one item another name in the directory it is in. Its
second page, **Action → Rename**, is a field with the item's name in it and the
keyboard in the field. A file's name is selected up to its last dot, so that
typing keeps the ending; a directory's name is selected whole. The field takes
what is typed, Shift + Space included, which is a space there; the wizard reads
only Enter and Esc from it.

Enter renames, and there is no page after it to confirm on: the name that was
typed is what is confirmed, a renaming never replaces anything, and it is
undone by renaming back. The Rename button is off while the field is empty or
holds the name the item has, and while the name cannot be used: it contains a
slash, it is `.` or `..`, or the panel lists an item of that name. A line under
the field says which. Esc goes back to the list of actions, and what was typed
is given up with it.

When the item is renamed the wizard closes, and every panel that lists the
directory lists it again, with the cursor on the item under its new name; the
inspector shows it under that name. When the Commander refuses, the page stays
with the name still in the field and the refusal under it, in the worker's
words, and the directory is listed again as well, since a refusal often means
that the panel was out of date.

**Duplicate** makes a copy of the one item in the directory it is in. Its
second page, **Action → Duplicate**, is the page of Rename with another
question: the field asks for the name of the copy, and opens with one that is
free: `notes copy.txt` for `notes.txt`, then `notes copy 2.txt`, and
`project copy` for a directory. The part before the ending is selected, so
typing gives the copy a name of the reader's own. The button is off for the
same names as Rename's, and for the name of the item itself.

Enter copies, with no page after it: a copy never replaces anything, and it
is undone by deleting it. A large directory takes a while, and the page then
says how many items and how much were copied so far, with Stop beside it; Esc
stops as well. When the copy is made the wizard closes and the cursor is on
the copy. A copy that was stopped is not finished, and the page says under
which name what was copied by then may be found.

**New directory** and **New file** make an empty directory, or a file of no
bytes, in the directory the panel lists: the panel the wizard was opened on,
or from the inspector the one that lists the inspected item's directory. They
are about that directory and not about the selected items, so they are there
also when nothing is selected, and their page names the directory under its
title. The page is a field for the name, like Rename's, that opens empty. The
same things are said under it while the name is typed: that a name cannot
contain a slash, and that an item of that name is there. Enter makes the item
and closes the wizard; every panel that lists the directory lists it again,
and the cursor of the panel the wizard was opened on goes to the new item. A
refusal stays on the page, in the worker's words, with the name still in the
field.

It is one operation, `Create`, with the kind of item beside the name: the
page POSTs `{"directory": D, "name": N, "kind": "directory"}` or `"file"` to
`/api/create`. The worker makes the item with the one call of the system that
makes it only when its name is free (`mkdir`, or opening a file that must be
new), so a new item never takes the place of one that is there, also not of
one that appears in the same moment, and not of a link that leads nowhere. On
a disk that does not tell capitals apart, a name that differs from an item's
only in its capitals is taken.

**Create symlink** makes a symlink that leads to the one item. Its page is the
field for the name of the link, with two choices under it. *Put it* says where:
in the directory the other panel lists, which the page opens with when that can
take it, or beside the item. *Target* says how the link tells where the item
is: by its full path, or by a relative one from the directory of the link. A
line under them says what that means when one of the two is moved. Tab goes to
the other place and Shift + Tab to the other target, as they do on the page of
Search, and a place that cannot take the link is off. The target that was used
last is the one the next link starts with, until the page is loaded again.

The name offered is the item's own where it is free, as it mostly is in the
other panel, and `notes link.txt` for `notes.txt` beside it. It follows the
place while it has not been changed. Enter makes the link and closes the
wizard, and the cursor of the panel that lists it goes to it; the keyboard
stays where it is.

It is one operation, `Symlink` (`POST /api/symlink` with `{"directory": D,
"name": N, "in": I, "to": M, "target": "full"}` or `"relative"`). The worker
makes the link with the call of the system that makes it only when its name is
free, so it never takes the place of an item. The item is not touched and is
not followed: a link to a link leads to that link. The system reads `..` from
where a link really is, so for a relative target the worker follows the links
on the way to both directories first; a panel may list one under another path.

**Go to** takes a panel to a path that is typed or pasted: the panel the
wizard was opened on, or from the inspector the one beside it. Its page,
**Action → Go to**, is a field that opens with the path of the panel's
directory, all of it selected, so that a paste takes its place and typing can
start from it. Enter lists the directory the path leads to and closes the
wizard. A path that leads to a file, or to anything else that is no
directory, has its directory listed with the cursor on the item. A path that
cannot be opened stays in the field, with what the worker said about it, and
the panel stays where it was.

A path comes from many places, so the field takes a few ways of writing one.
Space around it is left out, and so are quotes around it.

| Typed | Read as |
|---|---|
| `/Users/you/notes` | that path |
| `~`, `~/notes` | a path from the home directory, which the Commander is asked for |
| `notes/today`, `../other` | a path from the directory the panel lists |
| `file:///Users/you/a%20b` | the path in the address a browser has for a file |

The names `.` and `..` in a path are followed on the page, and doubled
slashes and one at the end are left out, since the Commander takes a path
without them. Go to has no digit as its key: it is reached with ↑ ↓, or by
typing `g`.

**Where the cursor is in a list.** At the right of the line under a list, drawn
as rows or as thumbnails, stands how far down it the cursor is: 0% on the first
row, 100% on the last and nowhere else. It goes by the rows that are shown, so
a filter counts what it lets through. A wait or an error has the whole line.

**Size bars** puts a bar behind each row of the panel's list, as long as the
item's share of what the directory takes up, and gives the directories their
size in the column of sizes. The action does it at once, and once more takes
the bars away; the browser keeps it for each panel, and Swap takes it along.
What a directory takes up has to be measured, so there are no bars until they
are asked for. Each directory that is listed is then measured (`GET
/api/sizes?path=P`) while the list can be used: the line under it says how far
the measuring is, Esc stops it, and listing another directory gives it up. The
sizes of files in that column stay what they are, their length; the bars go by
what is used on the disk, as the treemap does.

**Thumbnails** draws the panel's list as tiles: a small picture of each image
over its name, and the drawing of every other item. The button with four
squares in the panel's head does the same as the action, and once more brings
the rows back. A tile is the same element as a row, at the same place in the
list, so the cursor, the selection, the filter and every action are what they
are with rows. ← and → go by one tile, ↑ and ↓ by a line of them, and a page is
the lines that are seen, less one. Size bars are drawn in rows only. The
browser keeps it with the tab.

The page makes the small pictures, since the program has no library for
images: the browser loads the file (`/files`), and it is drawn at 256 pixels
and kept, up to 2,000 of them, under its path, date and size, so an image that
was changed gets a new one. Only tiles in sight are made, three at a time. An
image that the browser cannot show, that does not come within 20 seconds, or
whose file is over 64 MiB keeps its drawing. Reading an image whose content is
in the cloud makes the system fetch it, as inspecting it does.

**The viewer** shows one image on the full screen. Enter or a double click on
an image in a list opens it, with rows and with tiles, and Enter or a click on
the image does in the inspector. ← and → show the image before and after it in
the panel's order and through its filter, and stop at the ends; the keys that
go to the top and the bottom show the first and the last. Esc, Enter, Space
and the button × close it, and so does leaving the full screen with a key of
the browser's; the cursor is then on the image that was seen last. The images
beside the one that is seen are loaded ahead, and no others are held. Where the
browser refuses the full screen the viewer fills the window. The name, the
place among the images, the measures and the size stand under the image, with
buttons at its sides; they fade, with the pointer, when nothing is touched for
2.5 seconds. While it is open it takes every key, and no thumbnails are made.

**Compare** tells how the directories of the two panels differ, with
everything below them. The page **Action → Compare** compares as it opens,
since that only reads (`GET /api/compare?left=P&right=P&by=HOW`). Items are
matched by name on every level, and each is in one of six groups: only in the
left panel, only in the right one, newer in the left, newer in the right,
different with neither newer, or the same. A bar has a segment for each group,
as long as it has items; under it are the groups with their counts and sizes,
and then the differences, the first 2,000 of them.

- By *size and date* two files are the same when their sizes are equal and
  their times are no more than two seconds apart, which is as exactly as a
  disk formatted as FAT keeps a time. By *contents* files of equal size are
  read side by side until they differ, and a date only says which one is newer.
  Tab goes from one to the other and compares again; R compares again as it is.
- A directory that only one side has is one difference, which says how many
  items are in it. Links are compared by where they point and are not followed.
- ← → choose which group the list shows, ↑ ↓ choose a difference, and Enter
  shows it in both panels: each lists the directory it is in, with the cursor
  on it where that side has it. The page opens with the same comparison again
  after that, so that the reader can go through the differences one by one.
- What cannot be read is counted and said. A directory on another disk, or
  still in the cloud, is left out. A file whose content is in the cloud is not
  read, since that would fetch it, and is judged by its size and date.

Compare changes nothing; Copy is what takes an item to the other side. It is
off when a panel lists no directory, or both list the same one.

**Favorites** takes a panel to a directory that is kept at hand: the panel the
wizard was opened on, or from the inspector the one beside it. The Commander
keeps no favorites itself. The page it is on names an address where they are
read (see [The host's side](#the-hosts-side)), and the wizard reads them each
time its page **Action → Favorites** opens, so the list is the one the host has
now. A row is a favorite's name and the path it leads to, in the host's order,
and the first ten have a digit as their key, as the actions have. ↑ ↓ move the
choice, a digit chooses the favorite it stands before, and letters narrow the
list to the names that have them in their order, as on the first page; a row
keeps its key while the list is narrowed. Enter lists the chosen directory and
closes the wizard. A favorite that cannot be listed, because it is gone, is no
directory or is on a disk that is away, stays chosen with what the worker said
about its path, and the panel stays where it was. Keys that are pressed while
the favorites are still read are done once they are there, so `fav`, Enter, a
digit and Enter typed in one go lead where they lead when typed slowly. When
the host says where its favorites are edited, the page links there. Favorites
is the last action and has no digit as its key: it is reached with ↑ ↓, or by
typing `fa`.

**Filter** shows only some of the items of one panel. It is no action of the
wizard: the picker in the panel's head, described below, says when the panel
filters its list, and the **filter bar** over the list says how. The bar has a
picker of what to show of the files, a field for a name, and four ways to look
for what is typed there.

The picker of the bar is a button that names what is shown and, under it, a
menu with a row for each choice. It works as the rows of the inspector's
picker do: a click, or ↑ ↓ and Enter while the menu is open, and Esc or a
press beside it closes it. The keyboard stays where it was, in the field or
in the list.

| Choice | Shows |
|---|---|
| All files | every file |
| Images | the files the inspector shows as an image, by the end of their name |
| Text | the typical files of text: `txt`, `md`, `json`, `csv`, source code and the like, and names such as `README` and `Makefile` |

Directories stay in the list whatever is chosen, so the way on stays open, and
an item that is neither a file nor a directory is shown only among all files.
A bar starts with all files, and the choice lasts as long as the bar does: the
bar of a filter on auto goes when the typed name is taken back, and the next
one shows all files again.

The name in the field is looked for in one of four ways, in either case:

| Way | A name is shown when |
|---|---|
| Fuzzy | it has the typed letters in their order, with anything between them: `abc` as the pattern `a.*b.*c` |
| Prefix | it begins with what is typed |
| Infix | it has what is typed somewhere in it |
| Suffix | it ends with what is typed |

The typed name is looked for in the names of directories as well, and never in
the row of the directory above. The list follows each letter, with the cursor
on the item it was on while that is shown, and else on the first item. The
foot counts what the filter hides. What is selected stays selected only while
it is shown, so an action never takes an item that cannot be seen. The field
is the row over the list: ↓ or Enter gives the keyboard to the list, and ↑ on
the first row of the list gives it back. Shift + Enter lists the directory
under the cursor in the other panel from the field too. In the field Esc hides the filter, as
the button Hide filter does, Tab goes to the other panel, and Shift + Space
opens the wizard; Space is a space of a name there. The filter is the panel's
and not the directory's: in every directory the panel goes to the bar stays as
it is, with the typed name, until it is hidden, so the way back shows the list
as it was left. What a filter shows and the name typed into it are on the
page only: they are not kept over a reload, and the Commander lists the whole
directory as before.

**The filter picker.** At the right of a panel's head stands a picker for
filtering by name and size. The first three rows control the name filter.
Choose a row with a click or with ↑ ↓ and Enter while the menu is open.
Esc or a press beside the menu closes it.

| Choice | The button | What it does |
|---|---|---|
| auto | Filter auto | A letter, a digit or a sign of names typed in the list filters it. The bar comes when the first is typed and goes when the last is taken back. |
| off | Filter, struck out | Typing a name does nothing. |
| on | Filter, lit | The bar stays over the list, with nothing typed into it too, and typing is done in its field. |

A panel starts on **auto**. There the keyboard stays in the list while a name
is typed, so the arrows and Enter go on from what the name left: `no`,
Enter opens a directory named notes. A letter or a digit of any alphabet is
added to the name, and so is a sign that is usual in the names of files:
`. _ - + , @ # % & = ~ ! ( ) '`. Backspace takes the last one back, and Esc
takes them all back. The bar
that comes is the one described above, and all of it works: the ways of
looking for the name, the field, which ↑ on the first row reaches, and Hide
filter. Space is not typed from the list, since it opens the inspector, nor
is ?, the key of the help sheet, nor a sign that takes Option or AltGr on the
keyboard in use, since a key with such a modifier is left to the browser; the
field of the bar takes them all. With Fuzzy what is typed finds a name without
what stands between. A name typed
in the list is for the directory it was typed in: it is dropped when the panel
lists another one, which is where auto differs from on. The way of looking
that was chosen last is the panel's, and the next typed name is looked for in
that way.

The digits choose how the inspected item is shown, and they do so only while
the inspector has the keyboard, which Tab gives it: in a list a digit is of a
name, whether the inspector is shown beside it or not, and does nothing there
while the filter is off or on. The letters E and P are keys of the inspector
too. In a list whose filter is on auto they are letters of a name like any
other, so that a name is typed the same whether the inspector is shown or
not, and so that no typed name starts an edit; they reach the inspector while
it has the keyboard, and from the list while the filter is off or on.

Putting the filter on with the picker gives the field the
keyboard. Hiding the bar of a filter that is on, with Esc in the field or with
Hide filter, puts the picker back where it was before: on auto or off. Going
from on to auto keeps a bar that has a name typed into it. The browser keeps
the choice of each panel (`commander.filterUse` in its local storage), and a
panel whose filter was on starts with the bar over its list.

**Filter by size** opens a second bar, below the name bar when both are
shown. It starts on **All**. **Smallest**, **Medium** and **Biggest** each
show only files in that group and the way up (`..`). Each button gives the
file count for the directory, and pointing at it shows the range of sizes.
All clears the size choice. Hide filter or choosing Filter by size again
closes the bar and clears that choice. The name filter works independently.

The bar uses the byte sizes in the listing. It divides the files as close
to thirds by count as it can while keeping equal sizes together and filling
all three groups when possible. Two distinct sizes give Smallest and Biggest,
one gives Smallest. Empty groups are disabled. The groups are calculated
again when the directory is listed, and stay the same while a name is typed.

**Search** looks through everything under the directory of one panel: the
panel with the keyboard, or the one beside the inspector when the wizard is
opened there. Its page has a field for what to search for and two choices,
each a row of buttons:

| Choice | Key | Either |
|---|---|---|
| Look in | Tab | **Inside files**: the lines of the files that hold text. **Names**: the names of the items, directories and everything else among them |
| Read as | Shift + Tab | **Exact text**: the very characters. **Regular expression**: a pattern, matched against a line, or against a name alone and not the path before it |

Capital and small letters are different letters in both readings. Enter
searches, and the finds are listed on the page as they come, the page staying
open on them; nothing is done with a find yet. A name that was found is a row
with its path from the searched directory on, a directory with a slash at its
end. A line that was found is a row with its number and the text around the
find, the find marked, under a row that names its file once; a file with the
text on several lines has a row for each, and a line with the text several
times has one row, marked at the first. Around a find up to 40 characters
before it and 120 after it are shown, cut with an ellipsis, a tab shown as a
space. ↑ ↓ Page Up Page Down scroll the list, also while the search runs. A
line under the list says how far the search is, with Stop, and Esc stops too;
what was found by then stays. At its end the line says how much was found, how
much was gone through, with which program, and how many directories were not
read. A search gives 1,000 finds and then stops, saying that there are more.
The page opens with the text and the choices of the search before it.

The search is one operation, a worker of its own
(`GET /api/search?path=P&text=T&in=names|content&as=exact|regex`), which only
reads. It writes a `hit` line for each find, a `progress` line every 200 ms,
and a `searched` line at the end. The worker goes through the directories
itself, level by level, the nearest first and each in the order of its names,
so the finds near the top come first. Hidden items are searched like the
others, and nothing is left out because a `.gitignore` names it. No link is
followed. A directory whose content is still in the cloud is not read, and
counts as not read with those that cannot be read; a file whose content is in
the cloud is passed over, since reading would fetch it. Inside files a search
reads the files that are text, which is every file without a zero byte among
its first 8 KiB.

The matching is done by another program: **ripgrep** (`rg`) when it is
installed, found in `PATH` or where a package manager puts it, and the
system's **grep** otherwise. The page names the one that was used, because
the two read a regular expression differently: ripgrep in the syntax of
Rust's `regex`, grep as an extended expression (`grep -E`). That program
opens no file. The worker starts it once, as a filter: it writes the program
the names of the items, or the lines of the files, one directory or file after
another, and the program writes back which lines have the text
(`LINE:NAME`, and inside files `LINE:BYTE:FOUND`). The worker notes at which
line each directory or file began, so it knows where a find belongs, and reads
the text around a find from the file. What is searched is therefore the same
with either program, and a search that is stopped leaves nothing running: the
matching program ends when its lines stop coming. An expression the program
does not take is refused before the search starts, in the program's own
words. A name with a line break in it is not searched. Search has no digit as
its key: typing `se` chooses it.

**Sort** puts the list of one panel in another order: the panel with the
keyboard, or the one beside the inspector when the wizard is opened there. Its
second page, **Action → Sort**, lists the four orders with the one the panel
is in chosen; ↑ ↓ or 1 2 3 4 choose, and Enter sorts. Under the title the page
names the directory the panel lists, since the order is about the list and not
about the selected items.

| Order | What comes first |
|---|---|
| Name | a to z, without regard to capitals |
| Date | the newest; an item whose date is not known comes last |
| Size | the largest file |
| Extension | files without one, then a to z without regard to capitals |

Directories come before files in every order. Items that an order does not
tell apart are in name order: two files of one size, two of one date, all
files ending in `.txt`. Directories have no size and no extension here (a dot
in a directory's name is part of the name), so by size and by extension they
stay in name order; by date they are sorted like the files. An extension is
what follows the last dot of a file's name, and a name whose only dot is its
first, like `.gitignore`, has none.

The cursor stays on the item it is on and the selection is kept. Each panel
has its own order, keeps it from directory to directory, and takes it along
through a Swap. The foot of a panel names an order other than by name
("sorted by date"). The orders are kept in this browser's storage, so they are
there again when the page is opened. Sorting is done in the page, on the
listing it has: the Commander lists by name, and nothing is asked of it.

**Reload** lists a panel's directory again, for what another program has
added, removed or changed there since the panel listed it: the panel with the
keyboard, or the one beside the inspector when the wizard is opened there. It
changes nothing on the disk and is done from the list of actions, with Enter.
The cursor stays on the item it was on, and that item stays where it was on
the screen, so the list does not jump when rows above it came or went. When
the item is gone, the cursor is on the row where it was, and the list stays
scrolled as far as it was. What was selected stays selected, except the items
that are gone. The
inspector shows its item again, since that may have changed too. When the
directory cannot be listed any more, the panel stays as it is and its foot
says why.

**Swap** exchanges the two panels: what the left one showed is on the right,
and what the right one showed is on the left. It has no page of its own. With
Swap chosen in the list the button at the right reads Swap instead of Next, and
Enter does it, because nothing on the disk changes and doing it again undoes
it. Each panel keeps its cursor, its selection and how far it is scrolled. The
inspector goes along with the side it is on, with what it shows: a sound keeps
playing and a running page keeps running. The keyboard goes along with the
panel that has it, and the tabs go along with theirs. The address of the page then names the two directories the
other way round. Nothing is asked of the Commander for it.

**Copy path** puts the full paths of the items on the clipboard, as text: one
path, or several with one to a line, when it is named Copy paths. A link's
path is its own, not that of what it leads to. Like Swap it has no page: Enter
in the list does it. The wizard then closes, and the foot of the panel that
lists the items says so until the cursor moves.

The copy is made through a selection (`document.execCommand('copy')`), and it
counts as made only when the browser's own `copy` event was seen. That the
call says it copied is no proof: an extension that guards the clipboard answers
the same and copies nothing. Then the wizard stays open and says that the
browser did not copy; the Commander does not try another way round a guard.
The clipboard's own call (`navigator.clipboard.writeText`) is used only where
the first way cannot be gone at all. Nothing is asked of the Commander's
server for it.

Keys with Cmd, Ctrl or Alt are left to the browser. With the mouse: click moves
the cursor, Shift-click selects a range, Cmd/Ctrl-click selects one item, and a
double click opens a directory or inspects a file.

**Selection.** Shift with ↑ or ↓ selects the row the cursor leaves, not the
one it comes to: one press, one item, and the cursor is on the next. At an end
of the list, where the cursor cannot leave its row, that row is taken, so the
last item can be selected too. PageUp and PageDown, and the arrows with
Option or Alt that do the same, take the rows they pass the same way. Home, End, the keys that do the same (Cmd or Ctrl with ↑ or ↓,
Ctrl + Home, Ctrl + End) and a Shift-click take the row they come to as well.
Moving without Shift keeps what is selected, so several separate
ranges can be selected. While Shift is held the range shrinks again when the
cursor goes back. A range that starts on a selected item deselects instead.
Opening another directory clears the selection. `..` cannot be selected.

## Tabs

Over each panel is a strip of tabs, and each tab lists a directory. The strip
is there with one tab too, so that nothing moves when a second is opened. A tab
is called after its directory; where two directories have one name, as much of
the path as tells them apart stands in front (`left/docs`, `right/docs`). The
whole path shows when the pointer rests on a tab. When there are many the tabs
get narrower, and then the strip scrolls.

Shift + Tab shows the next tab of the panel, and after the last the first,
since Ctrl + Tab is the browser's. While the inspector has the keyboard it is a
tab of the list beside it, and the inspector shows what is under the cursor
there. In the text of a file that is edited the key is the browser's.

`+` at the end of the strip, and *New tab* in the Action wizard, open a tab
beside the shown one with the same directory. `×` on a tab, the middle button
of the mouse, and *Close tab* close one: the tab after it is shown, or the one
before when it was the last. The only tab cannot be closed. While the
inspector covers a panel the strip of that panel is hidden, and the file has
its room.

A click on the shown tab opens a menu under it, and the right button of the
mouse opens the menu of any tab. *Duplicate tab* is `+` for that tab, *Move
left* and *Move right* move it one place along the strip, and *Close* closes
it. *Move side* moves it to the other panel, beside the tab shown there. It is
shown there as it was left, with its cursor and its selection, and the keyboard
goes along. An inspector over that panel is hidden first, and while it has an
edit that is not saved the tab stays where it is. What cannot be done is off:
the only tab of a panel can be neither moved nor closed. The arrows, Enter and
Esc work in the menu as in that of a picker, and a second click on the tab
closes it.

A tab keeps its directory, its cursor, its selection, how far its lists were
scrolled, its name and size filters, its order and its size bars. *When* a list is
filtered, the picker in the head, is the panel's. A tab that is shown again is
there at once as it was left, and its directory is then read again, as Reload
does it, since other programs may have changed it meanwhile. When it cannot be
read any more the old list stays, and the foot says why. What a tab was waiting
for is stopped when another is shown.

## Delete

Delete is two operations, each a worker of its own like every other, on the
items of **one directory**: a request names the directory and the names in it,
never paths, and a name that is not one name of an item (`a/b`, `..`, an empty
one) is refused by the server and again by the worker. So nothing outside the
directory can be reached.

**Assess** (`POST /api/assess`) only reads. It counts the items and everything
under them: directories, files, and what is neither (links, sockets, devices).
Sizes are as `du` counts them, and a file with several names is counted once.
A link is not followed: it is one item, and what it leads to is not counted. A
directory that cannot be read, is on another disk, or has its content still in
the cloud is counted itself but not read, and the answer says how many such
there were. It writes a `progress` line every 200 ms and one `assessment` line
at the end.

What stands in the way is a **forecast**, made from what moving an item to the
Trash takes: leave to change the directory the item is in, and for a directory
also leave to change the directory itself. Whether the user has that leave is
asked of the system through the shell (`[ -w ]`, `[ -x ]`), so that access
lists and read-only disks count as well as the mode. On macOS an item with a
flag that keeps it in place (locked in Finder, or guarded by the system) is
named too. The forecast is not the last word: the system has it when the items
are moved, and an item the forecast missed stays then, with the system's
reason.

**Trash** (`POST /api/trash`) moves the items, one after the other, with a
`progress` line after each and a `trashed` line at the end that says how many
went and names each that stayed with its reason. One item that cannot be moved
does not stop the others. The moving is done by the `trash` crate: Finder's
Trash on macOS, the Recycle Bin on Windows, the freedesktop.org Trash
elsewhere. A link is moved itself, and what it leads to stays. Nothing is
erased, so a delete can be taken back from the Trash.

On macOS the item is handed to the system's file manager library, not to
Finder. Asking Finder would need the user's leave to control Finder, and would
wait for Finder to answer. The price is that Finder does not offer "Put Back"
for such an item on every version of macOS; it is taken out of the Trash by
dragging.

There is one case where Finder is asked all the same. An item that a cloud
file provider keeps (a file in iCloud Drive, or in a Desktop or Documents
folder that iCloud keeps) goes to the provider's own Trash,
`~/Library/Mobile Documents/.Trash` for iCloud, and the system lets only some
programs put it there. A Commander started from Terminal is refused, with a
sentence about permission, although the directory can be written and the item
is not locked; `/usr/bin/trash` is refused the same way, and a Commander
started from another program is not. Nothing that only reads tells the two
apart, so the forecast cannot say it, and the page before would show nothing in
the way. So when the system refuses an item, and one of the directories it is
in has the provider's mark (the attribute `com.apple.file-provider-domain-id`,
read with `xattr`), the worker has Finder move it: `osascript` with a script of
four lines, and the path as the script's argument. Only a file or a directory
is Finder's; a link is not, because Finder would take what it leads to. If
Finder refuses too, the item stays and its reason has both answers; when the
program that started the Commander may not control Finder, the reason says
where that leave is given. The first time, macOS asks the user for that leave,
and the delete waits for the answer; Stop ends the waiting, but an answer given
after that still lets Finder move the item.

**Never moved**, whoever asks, in the forecast and in the move alike: an item
that holds the home directory, an item that holds the Trash, a disk (a
directory on another device than the one it is listed in), and anything that
is in the Trash already.

**Stopping.** A delete is stopped like any operation, by closing its request,
which kills the worker. Each item is moved whole or not at all, so a stopped
delete leaves some items in the Trash and the rest in place, and none half
moved. Closing the page while a delete runs stops it the same way.

## Rename

Rename is one operation, a worker of its own (`POST /api/rename`), on one item
of **one directory**: a request names the directory, the item's name and the
name it is to have, never paths. A name that is not one name of an item (`a/b`,
`..`, an empty one) is refused by the server and again by the worker, so an
item can neither be reached outside the directory nor moved out of it.

**It never replaces.** The system's own renaming puts the item in the place of
whatever has the new name. So the worker looks first, and refuses when the
name is taken, also by a link that leads nowhere. Looking and renaming are two
steps: an item that appears under the name in the moment between them would
be replaced. The system's call that does both in one step is not among those
the standard library offers, and calling it directly takes code that the
compiler cannot check, which this program forbids itself
(`#![forbid(unsafe_code)]`). The moment is a few microseconds.

On a disk that does not tell capitals apart, `notes.txt` and `Notes.txt` are
one item, and the new name finds the item itself. That is no other item, so
changing only the capitals of a name works.

A link is renamed itself, and what it leads to keeps its name. An item that
holds the home directory or the Trash, and a disk, keep their names, by the
same rule that keeps them out of the Trash. Whether the user may change the
directory is not asked beforehand: the system says so when it is tried, and
its refusal is the answer.

A renaming that is stopped has either happened or not, never half; the page
lists the directory again to show which.

## Duplicate

Duplicate is one operation, a worker of its own (`POST /api/duplicate`), on
one item of **one directory**, asked for the way a renaming is: the directory,
the item's name and the name of the copy, never paths, with the same refusal
of what is not one name.

**A copy is whole or it is not there.** It is made under the name it is to
have with `.partial` added, and gets its name when everything is copied. When
something cannot be copied (a file that may not be read, a disk that is full)
the worker removes what it made and answers with what it was, so a copy that
is there has everything the original had. Only a worker that is killed, which
is what Stop and a closed page do, leaves the unfinished copy behind, under
the name that says so. It is an item like any other and goes to the Trash
through Delete. A name whose unfinished copy is there is refused until then,
and the page does not offer it.

**What is copied.** A file, with its content and its permissions, by the
system's own call for it; on a disk that can (APFS), the copy shares its bytes
with the original until one of them changes, so it takes no time and no room.
A directory, with everything under it and each directory's permissions, which
are given last, so that a directory nobody may write to can still be filled.
A link, as a link to wherever it led: it is not followed, so a copy never
grows by what a link points at. A file and a directory keep the date they
were last changed; a link's date is that of the copying. On macOS a file's
extended attributes go along; a directory's do not, and on Linux a file's do
not either. The copy belongs to the user who made it.

**What is not.** A socket, a device and a pipe are none of these, and a
directory with one in it is not copied at all, since the copy would look whole
and not be. The same holds for a directory on another disk (something mounted
inside the tree) and for one whose content is still in the cloud, which
reading would have fetched.

**It never replaces.** The worker looks for the name before it copies and
again before the copy gets it. As for Rename those are two steps, and an item
that appears under the name in the moment after the second look would be
replaced.

## Copy and Move

Copy and Move are two operations. **Survey** (`POST /api/survey`) only reads:
it says what copying or moving the items would meet. **Transfer**
(`POST /api/transfer`) does it. Both are asked the same way, with the
directory the items are in, their names, the directory they go to (`to`), and
whether they are moved (`move`), and the names are held to what Delete holds
them to: one name each, of an item in that directory.

**Whatever can be known beforehand is looked for beforehand.** A copy that
breaks off halfway leaves the user with two half trees to compare, so the
survey goes through the items and everything under them and sorts what it
finds into what there is, what the user should know, and what stands in the
way. Transfer makes the same survey again before it touches anything, and
starts nothing while something stands in the way: what was true when the user
looked may not be true a minute later, and a request that never looked gets
the same care.

**What stands in the way.** Each kind is said once, with how many items it is
about and the first five of them.

- An item that is not there any more.
- A name that is taken in the destination, also by a link that leads nowhere,
  and a name whose unfinished copy (`NAME.partial`) is there.
- A destination that is the directory the items are in, that is inside one of
  the items, or that nothing can be added to (no permission, a lock, a disk
  that is read-only).
- A character device, a block device, a named pipe, a socket, and anything
  else that is neither a directory, a file nor a link. They cannot be copied.
- A file with more than one name (a hard link). A copy would be a file of its
  own, no longer one with the others, and the tree would not be what it was.
- A file or a directory that cannot be read. Every file is opened to find
  out, since permissions alone do not tell.
- A directory that is a disk of its own (something mounted inside the tree),
  and an item whose content is still in the cloud, which reading would fetch.
- A file larger than the destination's disk can hold: FAT, the usual format
  of a flash drive, holds no file of 4 GB or more.
- A link, where the destination's disk has none. On macOS a FAT disk takes
  links; on other systems it does not.
- More bytes than the destination's disk has room for.
- For a move, what keeps an original where it is: a directory the user may
  not change (nothing can be taken out of it), a locked item, someone else's
  item in a directory that lets only owners remove, and an item that must
  stay where it is: a disk of its own, and what holds the home directory or
  the Trash.

**What the user is told.** These do not stop anything.

- Links go as links. Each leads where it led before, which from the new
  place may be somewhere else, or nowhere.
- Aliases of the macOS desktop, known by the sixteen bytes such a file begins
  with, are copied as the files they are, and keep pointing at the original.
- A locked item's copy is locked too.
- A disk of the FAT family keeps no permissions: the copies are open to
  everyone who uses the disk.
- On the items' own disk, when it has less room than the items take and is
  not APFS: the copy fits only if the disk can share a copy's bytes with the
  original, which cannot be told beforehand.

**Room.** The disk is asked through the system's own programs, as the worker
asks the shell about access: `df` for the room, `mount` for the kind of file
system, and `diskutil info` (macOS) or `stat -f` (elsewhere) for the size of
the pieces the disk gives its room out in. A file takes whole pieces, and on
a large flash drive a piece can be 128 kB, so the bytes of the files alone
would say far too little for many small files. On macOS a file of 4096 bytes
(`._NAME`, for the extended attributes) comes beside each item on a FAT disk,
and is counted for every item. The figure is still an estimate: it leaves out
what the disk needs for its own lists of names. When it is wrong, the next
rule holds.

**Each item goes whole or not at all.** The items go one after the other. A
copy is made in the destination as `NAME.partial` and gets its name when
everything under it is copied, by the copying that Duplicate does (the
section above says what is copied and what is kept). When something fails
after all (a disk that fills up, a file that changed while it was copied),
what was made of that item is removed, the item is named in the answer with
the reason, and the others still go. Nothing in the destination is ever
replaced: the name is looked for before the copying and again before the copy
gets it.

**A move on one disk is a renaming.** Nothing is copied and nothing under the
items is touched, so it is done at once, however much there is, and
everything goes along, also what a copy would refuse. Whether the two
directories are on one disk is told by the device the system reports for
each.

**A move to another disk is a copy, and then the original is removed.** The
original is erased there, not moved to the Trash, so two things are made sure
of first. The system is asked to write out what it still holds back (`sync`),
so that a flash drive pulled out right afterwards has all of it. And the
original is counted again: when it is no longer what was copied, because
something was added or changed meanwhile, it stays, and the answer says that
both are there.

**How far it is.** Transfer first writes how many items and bytes there are in
all, then lines with how many are done. A file of 8 MB or more is watched
while it is copied, by the size of the growing copy, so the figure moves
during a large file and not only between files.

**Stop.** Closing the request kills the worker, as for every operation. The
items done by then are done, the one in work is left as `NAME.partial` in the
destination, its original is whole, and the rest are untouched. The
unfinished copy goes to the Trash through Delete, and its name is refused
until then.

## Download and Upload

The two actions take files between the directory a panel lists and the
browser. They are the last two of the Action wizard, and neither has a page to
confirm on: Enter in the list starts them. Each then has a page of its own,
**Action → Download** or **Action → Upload**, with a bar and a line that say
how far it is and about how long it still takes. As the page of a copy or a
move does, the page stays when the action is over, until a key closes it, and
then says what went, how long that took and how fast it was: "Uploaded 2 files, 335.5 MB. It took 1 min 12 s,
4.7 MB per second." Under ten seconds the tenths are told ("0.6 s"), and
under a tenth of a second neither a time nor a speed. Files that did not go
are named above that line, each with the reason.

**Download** hands the files among the items to the browser, which saves
them. The browser decides where: a page can neither choose that folder nor
learn which it is, so the Commander has no setting for it. On macOS a browser
that was not told otherwise saves to Downloads. Each file is one download: a
link to `/files/<path>?download` is clicked for it, and with `?download` the
server adds `Content-Disposition: attachment` with the file's name, in the form
that takes every character (`filename*=UTF-8''…`), so the browser saves the
answer instead of showing it. Several files are handed over 300 ms apart, and
a browser may first ask whether the page may download more than one. Only
files are downloaded, a link to a file among them: a directory has no bytes of
its own to send, and the Commander packs nothing. When the items hold
directories too, the files go and the page says how many items
were left out; with no file among them, Download is off.

**How far a download is.** A browser saves a download itself and tells the
page nothing about it. So the page gives each download a token of its own
making, 32 random hex digits (`/files/<path>?download=<token>`), the server
counts under that token what it has sent of the file, and the page asks
`GET /api/downloads?tokens=<token>,<token>` four times a second. The answer
is one line with a state for each download the browser has asked for:
the bytes sent, the file's size, and whether it is still being sent, went
whole, or broke, with the reason (the browser stopped taking it, the file is
not there, the disk stopped answering). What was sent is what the server has
written to its connection, which on one machine is what the browser has, give
or take what is on the way. A download whose token the server has not seen
is one the browser has not asked for; after three seconds the line says so,
since a browser may be asking the user whether the page may download several
files. A download that broke is counted in neither the bar nor the line. The
server remembers the newest 256 downloads and nothing else about them; a
token that comes again, as when a browser takes a download up again, is about
the newer request.

**Closing the page stops nothing.** The download is the browser's: it goes on
when the page is closed, and it is stopped in the browser's own list of
downloads. So Esc closes the page of a download at any time, and the page
says so while it runs. A download the browser gives up is told as one that
broke.

**Upload** opens the browser's own window for choosing files, which on macOS
is the system's file picker, and writes the chosen files into the directory
the wizard was opened on: the one the panel lists, and from the inspector the
one the inspected item is in. The wizard stays on its list while that window
is open, and closing the window without a choice changes nothing. With files
chosen, the page **Action → Upload** shows a bar and a line that say how far
it is ("Uploaded 12.0 MB of 52.4 MB, 40.4 MB to go · 1 of 3 files · about 20 s
left"), and Esc stops it. The files go one after another. When it is over,
the panels that list the directory list it again with the cursor on the last
file that went.

**Files dropped on a panel are uploaded too.** Files dragged from the desktop
or a file manager and dropped on a panel that lists a directory go into that
directory: the panel gets the keyboard and the wizard opens on the page
**Action → Upload**, which is the same page with the same rules. While the
files are over the panel, a frame over its list says "Drop to upload into this
directory", or in grey why a drop does nothing: the Commander may not write
there. A directory among what is dropped is not sent, and the page says so;
the files beside it go. The panel the inspector covers takes no drop, and
neither does anything while a wizard or the help is open. Anywhere in the
Commander a drop of files that is not taken does nothing, so that a drop that
misses does not make the browser show the file in place of the page; outside
the Commander, on a page it is part of, a drop is that page's.

**It never replaces an item.** A file whose name an item of the directory has
is not sent: the page knows the names, and says so before a byte goes. The
worker holds to the same, for a request that never looked and for an item
that appears meanwhile. As a copy does, it writes to `NAME.partial` beside
where the file will be, made by the one call of the system that makes a file
only when its name is free, and gives the file its name when every byte has
come and is on the disk. So a file that is there under its name is whole, and
an unfinished upload of that name, or an unfinished copy, stands in the way
until it is deleted.

**One request for each file.** `POST /api/upload?directory=D&name=N` has the
file's content as its body, sent as `application/octet-stream` with its length
(`Content-Length`); the name must be one name of an item. The body is never
held whole anywhere. The browser reads the file from the disk while it sends
it. The server reads the body in pieces of 256 KiB and hands each to the
worker, which is the `Receive` operation: the operation's line on its standard
input, and after it the bytes. At most four pieces wait between the two; past
them the server reads no further, so a slow disk slows the browser down and
fills no memory. The answer, the worker's lines, comes when the whole body
has been read, because a browser reads no answer while it still sends. That
is why the page is told how far the upload is by the browser, which counts the
bytes it has sent, and not by lines from the worker.

**Stop.** Closing the request ends the upload. The server then closes the
worker's input instead of killing it, the worker sees that the content broke
off, takes `NAME.partial` away and says so; it is given two seconds for that.
The files that went before are there.

**A disk that hangs.** The server never waits on the disk. A worker that takes
no piece for as long as a worker may be silent while it sends a file (30 s,
`COMMANDER_BYTES_LIMIT_MS`) is killed, and the upload is answered as given
up. A worker that was killed cannot tidy, so `NAME.partial` may be left then.
A refusal that is known before the body is read to its end (a name that is
taken, too many operations) is answered after the rest of the body was read
and let go, for the same reason as above.

Directories are not uploaded: the browser's window gives files.

## Extract and Compress

**Extract** unpacks one archive beside it, and **Compress** packs the items
into a new archive in the directory they are in. Both are actions of the
wizard, and both know four kinds of archive by the ending of the name, in
capitals or not: `.zip`, `.tgz` or `.tar.gz`, `.tar`, and `.gz`, which is one
file made smaller. The Commander unpacks and packs nothing itself: a worker
starts the programs a system has for it, `unzip` and `zip`, `tar`, and `gzip`.
macOS has all four. Where one is not installed, the action says which, in its
page.

**A page with a field for a name.** Extract asks what the archive is to be
unpacked as, and offers its name without the ending: `photos` for
`photos.zip`, and `photos 2` when that is taken. Compress asks for the name of
the archive and offers a zip file: `notes.txt.zip` for one item, `Archive.zip`
for several. The ending that is typed picks the kind, and the field says so
when a name has none of the endings, and when a `.gz` file is asked to hold
more than one file. Enter starts, Esc stops. The page stays when it is done,
until a key closes it,
as the pages of Copy and Upload do, and says how long it took and how fast it
was: "Unpacked photos.zip, 52.4 MB. It took 12 s, 4.4 MB per second. What was
in it is in photos." The panels that list the directory list it again, and
the cursor is on what was made.

**Nothing is replaced, and what is made is whole or not there.** The worker
unpacks into the new name with `.partial` added, a directory made for it a
moment before, so nothing of an archive can land on an item that is there; a
`.gz` file is unpacked into a file of that name, made only if the name is
free. A new archive is written under its name with `.partial` added. When the
program has ended well, what was made gets its name, unless an item took the
name meanwhile. When the program fails, what it made is removed and the page
says what the program said: its first line, which most often names what went
wrong, and its last. A worker that is killed, as Esc does, leaves what was
made by then under the `.partial` name, to be deleted. A name that is taken,
and an unfinished item in the way, are refused before a program is started.

**One directory is unpacked as itself.** An archive made of one directory
holds that directory and nothing beside it. Unpacked into a new directory it
would be found one level further down. So when what was unpacked is one
directory, that directory gets the new name, and the directory it was
unpacked into is removed, empty. An archive that holds several items, or one
file, is unpacked into a directory of the new name.

**Nothing lands outside.** `tar` and `unzip` do not follow a path in an
archive that begins at the root or goes up with `..`, and the worker never
gives them the option that would let them. For a zip file it also reads the
names first (`unzip -Z1`), and unpacks nothing when one of them leads outside.
Items are unpacked as the user the Commander runs as (`--no-same-owner`), and
`unzip` is told never to write over a file (`-n`) and is given an empty
password (`-P ""`), so that it never waits for an answer: an archive that
needs a password fails, and says so.

**Links are packed as links**, never followed (`zip -y`, and `tar` as it does
by itself), so an archive holds what is selected and nothing a link leads to.
Items are packed under their names alone: the program is started in their
directory. A name that begins with a dash is given after `--`, so that it is
not read as an option. On macOS `tar` is told not to add a `._` file beside
each item for what only macOS keeps about it (`COPYFILE_DISABLE`).

**The programs end with the worker.** The server ends an operation by killing
its worker, and a worker that is killed cannot end the program it started. So
each program is joined to the worker by a pipe its work goes through, and it
ends when it next writes to it or reads from it:

| | How the program is joined | What the page is told |
|---|---|---|
| Unpack `.tar`, `.tgz`, `.gz` | the worker reads the archive and writes it to `tar -x -f -` or `gzip -d -c` | the bytes of the archive read, of its size: a bar, and about how long is left |
| Unpack `.zip` | `unzip` opens the file itself, since a zip file is read from its end, and prints a line for each item to the worker | the bytes unpacked, of those the archive lists for its items: a bar, and about how long is left |
| Pack `.tar`, `.tgz` | `tar -c -f -` writes the items as one stream to the worker, which writes the file; for a `.tgz` the worker writes the stream to `gzip -c` and writes the file from what `gzip` gives back | the bytes of the files read, of those counted first: a bar, and about how long is left |
| Pack `.gz` | the worker reads the file and writes it to `gzip -c`, and writes the new file from what `gzip` gives back | the same |
| Pack `.zip` | `zip` writes its file itself, in a directory named `NAME.partial`, and prints a dot for each megabyte read to the worker | the same, a megabyte at a time |

`unzip` ends at its next item, so one very large file in a zip archive is
unpacked to its end after a stop; the others end within a megabyte. `zip`
cannot write a link to a pipe, which is why it writes its own file; its
temporary file is in the same `NAME.partial` directory, so what a stop leaves
is under that one name. A `.tgz` is made by two programs because a `tar` that
makes the archive smaller itself fills what it writes to a pipe up with
zeros, to a length that tapes want, and `gzip -t` calls such a file damaged.

**Every page has a bar.** A worker says first how much there is (`total`) and
then, five times a second, how far it is (`progress`), in the same bytes, and
the page draws the bar and judges the time left from them as it does for a
copy.

- *Packing.* The worker counts the items with everything under them and the
  bytes of the files among them before it starts a program, which for a large
  tree takes a moment; the page says that it counts. `tar` says nothing about
  how far it is, but its stream has a known length: a block of 512 bytes for
  each item and each file's bytes filled up to whole blocks. So the share of
  the stream that has gone through the worker is the share of the files that
  is read. `gzip` is fed by the worker, which knows what it has taken. `zip`
  is asked for a dot per megabyte read and nothing else (`-q -dg -ds 1m`).
- *Unpacking a tar, tgz or gz file.* The worker feeds the archive to the
  program, so the bar is the share of the archive that has been read.
- *Unpacking a zip file.* `unzip` reads the file itself. Its list of the
  archive (`unzip -lqq`) says how many bytes each item has, and while it
  unpacks it writes a line for each item: the name when it starts on the
  item, the end of the line when the item is whole. The worker adds up the
  items that are whole, and for the item `unzip` is at it looks at how many
  bytes of it are on the disk, so the bar also moves inside one large file.
  `unzip` runs in a locale in which it writes a name as it is (`C.UTF-8`);
  without that locale a name with letters beyond ASCII cannot be found on the
  disk, and such an item is counted when it is whole. When the list cannot be
  read, the items are counted and not their bytes.

A `.gz` file made here does not hold the name and the date of the file in it,
since `gzip` is given the bytes and not the file; unpacking takes the name
from the archive's own.

**Two requests.** `POST /api/extract` with `{"directory": D, "name": N,
"to": M}` and `POST /api/compress` with `{"directory": D, "names": [N],
"to": M}`, both as `application/json` and answered in lines: one `total`,
then `progress` lines, then `extracted` with the path of what was unpacked, or
`compressed` with the path of the archive and its size. Every name must be
one name of an item, so that none reaches outside the directory.

## The look

The page is drawn with a few colors and shapes that are named once, as
variables on its root element in `web/commander.css`: the accent, two tints
of it, the three greys of text, two of lines, the grounds of the lists, of
the bars around them and of what the pointer is over, one radius and three
shadows. A rule that needs one of them names
the variable, so the look is changed in one place.

- **The panel with the keyboard** has a head that is tinted with the accent
  and stands on a line of it; the head of the other panel is grey. Its cursor
  is a row filled with a tint of the accent, where the other panel's cursor
  is only framed.
- **A path in a head** has its last name, which is what the view shows, in
  full weight, and the directories before it in grey. A path too long for
  the head is cut at its start.
- **A row of a list** goes from one edge of the list to the other and has
  square corners, so the cursor and the selected rows are bands across the
  whole panel. The date ends where the row does, with as much room after it
  as a name has before it, and there is room between the size and the date.
  The drawing before its name tells what it is: a directory in the accent
  and filled, an image, a sound, a video and an archive each in a color and
  shape of its own, told by the name as the inspector tells them, and any
  other file in grey.
- **The text** is as large as the text of the page the Commander is on: the
  names in a list, the lines of the info, the rows of the wizard and of the
  help sheet are at the size the browser gives a page (16 pixels unless the
  reader has set another), and nothing a reader has to read is under 0.8 of
  it. The sizes are in `rem`, so they follow the reader's setting. A row of
  a list is 30 pixels tall, which `ROW_HEIGHT` in `web/commander.js` says
  again for the keys that go a page up or down. The text is drawn as the
  browser draws it: the page does not ask for thinner letters than the
  system gives. The labels in a treemap are smaller, since the boxes they
  stand in are.
- **A box over the panels** (the Action wizard, the help sheet) has round
  corners and a soft shadow, and what is behind it is dimmed. The Action
  wizard is never taller than the page: its head and its buttons stay, and
  its rows scroll between them, to the chosen one as the arrows move.

## What a listing leaves out

A listing shows everything in a directory, hidden files included, with one
exception: what is there only because the directory is being read. `/dev/fd`
holds no items of a disk. It shows the files that the program looking at it
has open, each under its number. To read it the worker opens it, the open
directory is then one of the worker's open files, and so it appears in its own
listing as a directory named with the next free number. When the listing is
done it is closed, and the next worker, asked about the item, gets "Bad file
descriptor" from the system. The worker leaves that entry out. It tells it by
what it is, not by where: an item that is no link and is the very directory
being listed, the same file on the same device, which no directory of a disk
holds under a name.

The other names in `/dev/fd` are the worker's own three channels, the same in
every worker. A name there stands for one file to the worker and for another
to a program the worker asks, so what `stat` and `ls` write about such a name
is about their own files. The worker takes the names of the owner and the
group from `stat` only when it wrote the numbers the worker read from the
item, and the access control list and the extended attributes from `ls` only
when it wrote about the file with the same number; what is not taken is left
out of the info. So is the time an item was made where the disk keeps none
and answers with the start of 1970, as `/dev` does. Where the system does say "Bad file descriptor" about a path,
the worker adds what it means: the name stands for a file that a program has
open, and means something only to that program.

"Operation not permitted" about looking at an item gets its meaning added on
macOS in the same way. It is not about the permissions of the item, which may
allow everyone to read it: the privacy protection of macOS keeps places such
as `~/Library/Mail` and `~/Library/DoNotDisturb` to the programs it was told
to let in. The line says so, and where the way in is: Full Disk Access for the
program the Commander was started from, under System Settings, Privacy &
Security. It says "usually", since a few places stay closed even then. A
change that is refused in the same words gets nothing added, because there the
reason may be another: a flag on the item, or a directory where only the owner
of an item may remove it.

## Inspector

It covers the opposite panel, its tabs too, and follows the cursor. An image is shown, and
a sound or a video gets a player, by the file's extension. A sound or a video
starts when it is inspected, unless **auto-play** under the player is turned off
(remembered in the browser), and ends when the cursor moves on or the inspector
is hidden. Any other file
opens as hex when its first 8 KiB hold a zero byte, as markdown or html by its extension, and as raw
text (UTF-8) otherwise. Raw, hex and markdown show the same bytes, read 256 KiB
at a time as the reader scrolls to the end. A directory shows what it contains.

**Where a file ends, in raw, hex and markdown.** A short file and the top of a
long one look the same: text, and then room under it. So raw, hex and
markdown mark the end of a file once
all of it is shown: a line under its last line, and grey from there to the
bottom of the view, a strip of it when the text is longer than the view. The
empty lines a file ends with are above the line, and are the file's. The view
does not spring past its end as a trackpad makes a view do
(`overscroll-behavior: none`), which would show a band of white under the
grey. While
more of the file is to come there is no mark, since what is shown does not
end there. The foot of raw says how many lines the file has ("11,000 lines";
"10,083 lines so far" while more is to come), counted as the parts are shown:
a line for each line break, and one for text that no line break ends. The
foot of hex says how many rows there are, of 16 bytes each, and the foot of
markdown how many lines the file has, not how many are drawn of it. At its right
it says how far the view is scrolled: 0% at the top of the file and 100% at
its end. A file that fits in the view cannot be scrolled and is at 100%, since
its end is in sight. With more to come, the share is of the whole file, by
the bytes that are shown. A hex view that is edited has a foot of its own,
with the byte under the cursor; the mark of the end stays under its rows.

**The colors of a language.** Raw colors a text whose language it knows.
`web/languages.json` lists the languages, each with the endings and whole
names of its files, the grammar it is read with, and whether it is on by
itself. A file is told by its whole name (`Cargo.lock` is TOML), then by its
ending, then by a name with something after it (`Dockerfile.dev`,
`.env.local`), and when its name says nothing by its first line (`#!`,
`diff --git`, `<?xml`). The ending of a copy or an example is passed over
(`config.yaml.example`).

The text is shown at once, plain, and the colors are put in when a worker,
`web/commander-colors.js`, has found them, so the page never waits. The worker
reads most languages with highlight.js. It reads four by itself: a table
(csv), whose columns take turns with six colors; JSON Lines, a line at a time,
so that a line that is cut short does not color the next; a diff, by the
number of lines each hunk says it has; and a Dockerfile, which the library
does not know. A part is read together with the parts before it, since a
comment may have begun there. The first 1 MiB of a file is colored, and a file
that keeps the worker longer than three seconds stays plain; the foot says so.
The colors are nothing but colors, no bold and no italics, so a line stands
where it stands in the edit view. The same colors, light and dark, are those of
the code in formatted markdown, where the writer names the language. Edit,
follow and hex are plain.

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

## Inspection modes

The modes of an inspected item are of two sorts, and a line stands between
them in the inspector's head. `info`, the first, tells about the item: its
name, what it is, its times and who may do what with it. The modes after it
show what is in the item: the content of a file, and for a directory three
drawings of what a measuring finds in it: `treemap`, `age` and `calendar`. `insight`, the last of them, shows no content but what reading all of
it tells. What stands in the head goes on in a second row where the inspector
is too narrow for it all.

The modes of a file after `info` (the image, sound or video, `raw`, `hex`,
markdown, html, `run`, `follow` and `insight`) have no buttons of their own:
they are the rows of one picker, which stands between the buttons of `info`
and edit. Its button says what is chosen, and is lit while one of them is
what is shown. A click on it opens a
menu under it, with a row for every way the inspected file can be shown: the
key of the mode, its name, and a few words on what it shows. The first row is
`auto`, key 0, which shows the file as what it is, the mode it opens in by
itself; the button then says so and names that mode (`auto · image`), and
says the name alone (`hex`) for a mode that was chosen against what the file
is. `follow` and `insight` are the last rows, and are never what auto shows:
no file is followed or read through by itself. A mark stands before the row
that is chosen. While `info` is shown, the picker is not lit and says what
the file would be shown as.

A row is chosen with a click, or with ↑ and ↓ and Enter while the menu is
open. Esc closes the menu with nothing chosen, and so does a press of the
mouse beside it. Any other key closes it and does what it does without the
menu, so the key of a mode chooses that mode whether the menu is open or not.
The menu goes to the right from the left edge of its button, and to the left
from its right edge where the inspector has no room for that.

The browser keeps the reader's last choice, one for files and one for
directories (`commander.fileInspectionMode` and `commander.dirInspectionMode`
in its local storage), and the next item opens in it, so that the reader can
move down a listing looking at the same thing in every item.

- For a directory the kept mode is `info`, `treemap`, `age` or `calendar`. With one of the last three kept, a
  directory under the cursor is measured without being asked for, and moving
  on stops the measuring. The row of the directory above always opens as
  `info`: the cursor is on it whenever a directory is entered, and it holds
  far more than the reader is looking at.
- For a file the kept mode is `info`, `insight`, `raw`, `hex` or `preview`.
  `insight` is described under its own heading. `raw` and
  `hex` show every file as its bytes. `preview`, which the picker calls auto,
  shows each file as what it is, the mode it opens in by itself: an image as an image, a sound or a video
  with its player, a page as html with its scripts off, markdown formatted,
  text as raw, and bytes that are no text as hex. Choosing markdown, html, run
  or the image, sound or video keeps `preview`, and so does choosing the mode
  a file opens in anyway, as choosing auto does; `raw` and `hex` are kept as
  themselves when they are chosen for a file that would open as something else. `run` is never the
  mode a file opens in, so no script of a page runs without being asked for.
  Choosing `follow` keeps nothing: it is chosen for one file, and the files
  after it open as they did before. Edit is no mode, and keeps nothing either.
- A choice the item does not have keeps nothing, and a kept mode the item
  does not have (`hex` for a file that cannot be read) opens it as it would
  open by itself.

With nothing kept, a file opens as `preview` and a directory as `info`.

## Info

A file has the same facts as a directory, as the view `info` beside those that
show its content, with the key the view has for a directory, 1. Its size
stands in place of what a directory contains: the short form and, from a
thousand bytes on, the exact count (`245.5 kB (245 512 bytes)`).
The view is not made of the file's content, so a file that cannot be read has
it too.

A file that cannot be read keeps two views, `info` and `raw`, and opens as
`raw` unless `info` is the kept mode. `raw` says why there is no content to
show. When the system refused the
reading, the view says that there is no permission to read the file, and under
it which permissions stand in the way: the answer about a file's permissions
also says who the Commander runs as, the user (from `id`) and the numbers of
that user's groups, and of the nine permission letters only three count for
one reader. The view says which three those are for the Commander (the
owner's, the group's, or everyone else's) and that they have no `r`. When they
do allow reading, something else refuses, and the view names the entries of
the access control list that deny, or says that it is not the letters. Under
that is what the Commander said about the reading. Any other failure shows
that sentence alone, and a reading that was stopped can be started again.

An item that is neither a file nor a directory has the same two views. The
listing says which special kind it is (a character device, a block device, a
pipe or a socket), `info` names the kind, and `raw` says that the content
cannot be shown and why: what such an item is, and what reading it would mean.
A pipe would be waited for and emptied, a device may never end. That is told
from what the item is, not found out by trying, because the Commander reads
the content of regular files only. A symlink that points at nothing says where
it points and that nothing is there, and the absolute path its target would
be at. So every item has `info` under the key 1,
whatever it is.

## Insight

`insight`, key 9, reads a file through and says what that tells about it. It
is the one mode that is made of all of a file's content: `info` tells what the
disk knows about the file without reading it, and the other modes show the
content. The view has these sections:

- **Checksums**: CRC-32, MD5, SHA-1, SHA-256 and SHA-512, in hexadecimal, each
  with a button that copies it. They are for setting a file against the
  checksum its publisher gives, and for telling whether two files are the same.
  The button says for a moment whether the copy is on the clipboard.
- **What it is**: what the file begins like, by its first 512 bytes (a PNG
  image, a zip archive, a Mach-O program), whatever it is called. Beside it,
  whether the name ends as the names of such files usually do; a name that says
  another kind is drawn as something to look at ("ends in .jpg; such files
  usually end in .png, .apng"). A kind whose files are named any way (a
  program, a script, an SQLite database) is not held against the name. Two
  letters at the start that are the mark of a kind (`BM`, `MZ`) say nothing
  about a file that reads as text. Then how the bytes read as text: ASCII,
  UTF-8 with or without a byte-order mark, UTF-16 or UTF-32 by their mark, an
  encoding older than UTF-8 (bytes that are no UTF-8 and hold none of the
  control characters that text does not have), or no text. For a text, how its
  lines end (LF, CRLF, CR, or how many of each when they are mixed) and
  whether it ends with a line break.
- **Text**, for ASCII and UTF-8: lines, words, characters, the longest line,
  blank lines, lines with a space or a tab at their end, what the lines are
  indented with, characters beyond ASCII, and control characters other than
  tab and the line breaks. A line is counted as the other views count it: a
  text has one line more than it has line feeds, unless it ends with one. The
  carriage return of a CRLF is no part of its line, and a byte-order mark no
  character of the text.
- **When its lines were written**, for a text whose lines begin with a time, as
  those of a log do: a bar for each stretch of time, as high as it has lines,
  the lines that speak of an error in red at its foot. A line is dated when a
  date with a time stands near its start: `1999-12-31 23:59:58` (also with `/`
  or `T`), `31/Dec/1999:23:59:58` as web servers write it, or
  `Dec 31 23:59:58` as syslog does. Times are taken as they are written.
  Syslog leaves out the year: a month that goes back by more than half a year
  begins the next one, and the page shows none. A line speaks of an error when
  it holds a word such as `error`, `fatal` or `panic`; for a line of a web
  server its status decides, one of 500 and up. The section is there when at
  least 8 lines and a tenth of all of them are dated, over more than a second.
  The bars are 240 at most, each a round step wide, from a second up.
- **What is where**: a band from the first byte of the file to its last, in
  the colors of what is there: text, compressed or encrypted bytes, one byte
  repeated (zeros, usually), or other bytes. The file is divided into at most
  512 parts of one length, none under 256 bytes, and each is told by its own
  counts. Pointing at the band says what is there and from where to where. A
  click shows twelve rows of hex from that place, under the band. The hex
  mode reads a file from its top, so the band does not lead into it.
- **Bytes**: the entropy in bits per byte, with what bytes that hold so much
  usually are (near 8, compressed or encrypted; around 4 to 5, text); how many
  of the 256 values occur; how many bytes are zero and how many printable; and
  a drawing of how often each value occurs, 256 bars from 00 to ff, their
  heights by the square root of the counts so that rare values show.
- **Strings**, for bytes that are no text: how many runs of 6 or more
  printable characters of ASCII there are, and the first 40 of them, each cut
  at 120 characters.

An empty file has its checksums, those of no bytes, and nothing else.

A file under 1 MB (1,000,000 bytes, where the listing begins to say "1.0 MB")
is read as soon as the mode shows it. A larger one is read when the reader
asks: the view says that insight reads the whole file and how large the file
is, with the button "Analyze this file"; Enter is that button while the
inspector has the keyboard. While the file is read the view says how far the
reading is and about how long is left ("Reading big.iso … 120.0 MB of 2.1 GB ·
about 12 s left"), with a Stop button; Esc stops too, and the worker is killed.
What was found is kept with the inspected item, so going to another mode and
back does not read the file again; inspecting the file anew reads it anew.
`insight` is a mode that is kept for the files that follow, as `info` is: a
small file under the cursor is read without being asked for, and a large one
shows its button.

`GET /api/insight?path=P` runs the operation `Insight`, at a lower priority as
a measuring is. The worker refuses what is no regular file before it opens it,
so a named pipe cannot make it wait. It reads the file once, 1 MiB at a time,
and counts everything as the pieces come; nothing of the file is held but the
piece at hand, its first 512 bytes and the first strings. For each piece the
five checksums are worked out beside each other and beside the counting, each
on a thread of its own, since they are most of the work. A character of UTF-8
that the end of a piece cuts is ended with the next piece. Five times a second
a `progress` line says how many bytes are read, and writing it is how the
worker finds out that nobody reads any more. The last line, `insight`, holds
everything; the words are made in the page (`insightSections`).

The checksums are written out in the Commander (`src/checksum.rs`), after
their standards: RFC 1321 for MD5, FIPS 180-4 for SHA-1, SHA-256 and SHA-512,
and the CRC-32 that zip, gzip and PNG use. Tests set them against the
published values, and against `shasum` and `md5sum` where the machine has
them. The kinds of file are a table of first bytes in
`src/worker/file_kind.rs`; the containers RIFF and IFF and the files of the
MPEG-4 family say what they hold a little further in, and are read there.

## Follow

`follow`, key 8, shows the end of a file and then what is added to it, as it
is written: a log that is watched (`tail -f`). The view stays at its end
while it is scrolled to its end, so new lines come into sight. Scrolled up it
stays where the reader is, and the foot counts the lines that came meanwhile
("12 new lines below, End shows them"); End, or scrolling down to the end,
follows again. The text is shown as `raw` shows it. The view keeps the last
5,000 lines and lets go of what came before them, in the pieces it arrived
in, so a file that is written to all day does not fill the page; `raw` shows
the file from its start.

It is one operation that does not end, `GET /api/follow?path=P`, and its
request stays open. The worker looks at the file five times a second and
writes at least one line for every look, a *step*: the bytes that came since
the look before (at most 256 KiB in a line), where in the file they start,
and how large the file is now. A step with no bytes says that nothing was
written. Because a step comes for every look, the page can tell a file that
is quiet from a disk that does not answer: after two seconds without a step
the foot says for how long the file has not answered. The server's own
`waiting` lines count the seconds since the operation started, which says
nothing here, so the page goes by its own clock. Choosing another mode,
moving to another item or closing the inspector closes the request, and that
ends the worker, as for every operation.

A file is *begun* with its last 64 KiB, from the first whole line in them; a
shorter file is sent whole. When the beginning is not the start of the file,
the view says how much stands before it.

The worker goes by the name and not only by the file it opened, since a log
is rotated. A step says what happened, and the view shows it as a line of
its own between dashes:

| What happened | How the worker tells | What it does |
|---|---|---|
| emptied | the file is shorter than what was read of it | begins the file again |
| replaced | the name belongs to another file (another device or inode number) | sends what was still written to the old file, then begins the new one |
| gone | nothing has the name | keeps the old file open and reads on, since the program that writes it may go on writing |
| back | the name belongs to the file again, after it was gone | reads on from where it stood |

A file that was emptied and has grown past where the reading stood before
the next look is not told from one that grew.

Only a regular file is followed, and it is refused before it is opened, so
a named pipe cannot make the worker wait. The following has no result. It
ends when the request is closed, or with an error when the file cannot be
read any more or the name has become something that is no regular file; the
view then shows the error as its last line, and the foot has a button that
follows again.

## Edit

Edit is no mode of its own: it edits a file as it is shown. In `raw` it
edits the text, and in `hex` the bytes. Its button stands after the modes,
behind a line, and is lit beside `raw` or `hex` while the file is edited; in
every other mode (`info`, markdown, html, run, an image, a sound, a video,
`follow`) there is nothing to edit, and the button is grayed out. The key is
E; pressed before the file is shown it is remembered, as a mode key is.
Pressing the button while the file is edited leaves the edit, as Esc does.

### The text, in raw

The text of the file is shown in a text field that takes the place of `raw`,
where it can be changed, and saved. The field is the browser's own, in a
fixed-width font, so selecting, copying, pasting, undoing and searching are
the browser's. It takes the keyboard when the file is opened. Until the text
has come `raw` stays as it is, and a file that is not edited stays in `raw`
with the reason in the foot.

| Key in the field | What it does |
|---|---|
| Cmd + S or Ctrl + S | save; the Commander takes this one key from the browser, and it saves from the file panel too |
| Tab | types a tab, which the field's undo takes back |
| Esc | back to `raw`, with the keyboard still in the inspector; with changes that are not saved the first Esc only says so, and the second discards them |
| every other key | the field's |

The foot says where the text stands (unchanged, changed, being saved, saved
when and how) and has a Save button.

The field lays its text out as `raw` does: the same font and padding, and
lines broken at the same places. So a line stands as far down in the one as
in the other, and the place that was scrolled to goes along. Opened from
`raw`, the field shows what `raw` showed, with the caret in the first line
that is seen. Left for `raw`, by its key or its row in the picker, or by Esc when the file
opens as `raw`, the text is scrolled to where the field was; `raw` shows a
long file a part at a time, and reads on until the place is there. Any other
mode is laid out in another way and starts at its top.

**What is edited.** A regular file of at most 2 MiB (`MAX_EDITED`) that is
UTF-8 text with no zero byte in it, and that may be written to: the worker
opens it for writing before it answers, so a file that cannot be saved is
refused when it is opened and not when the work is done. Anything else is
refused in a sentence, which the foot shows. The text
is read whole in one answer (`GET /api/text?path=P`, the operation
`ReadText`), with the *version* the file is: its size and when it was last
modified, to the nanosecond.

**Line endings.** The field holds lines that end in a line feed. A file
whose lines all end in CRLF gets them back at the save, and the foot says
so; a file with mixed endings is saved with line feeds, and the foot says
that before anything is changed.

**Saving** is one operation (`POST /api/save`, `Save`) that carries the
whole text, and the version the file was opened as. The worker writes the
text in one of two ways and says which:

- *A new file in its place.* The old file is copied to a new one beside it
  (`.NAME.saving-…`), which the copy gives the old one's permissions and, on
  macOS, its extended attributes and flags; the text is written to it and
  forced to the disk, and the new file is renamed over the old one. The file
  is never half written: until the rename the name has the old text, and
  after it the new one. The new file must have the old one's owner, group,
  permissions and date of creation, or it is not used.
- *Into the file itself*, from its start, cut to the text's length and forced
  to the disk. This keeps the file the same file. It is what happens when a
  new file would not be the same thing: the path is a link (the link stays,
  and what it points at gets the text), the file has a second name (the
  other name would keep the old text), the file has an access control list
  or, off macOS, extended attributes, which a copy does not carry, or
  whether it has them cannot be told; and when a new file cannot be made or
  put in place, as in a directory that may not be changed.

**A file that changed meanwhile.** A save is refused, with the kind
`changed_meanwhile`, when the file is not the version that was opened:
another program wrote it, or it is gone. The foot then has two buttons.
*Load from the disk* reads the file again, over what was typed. *Save
anyway* saves without a version, which writes over whatever is there and
makes a file that is gone. The version is a size and a time, so a file that
was changed to the same length within the same tick of the disk's clock is
not told from the one that was opened. The check and the write are not one
step either: a program that writes between them is written over.

**Text that is not saved is not dropped.** While a file is edited the
inspector keeps it: moving the cursor in the file panel does not show
another item, and the list of the directory is read again after a save
without taking the view away. The view is left by Esc or the Edit button,
which go back to `raw`, by another mode, or by hiding the inspector. Leaving
reads the file again, so `raw` and every other mode show what is on the disk
after a save and not what the inspector had read before the edit. Leaving
does not move the keyboard: after Esc it is in the inspector still, where
the arrows scroll, and Space hides the inspector. With
changes that are not saved, another mode and hiding the inspector are
refused, the foot saying why, and closing or reloading the page asks first.
All of this holds for the bytes edited in `hex` too. The request of a save is not one of the inspector's own,
so nothing the inspector asks for closes it, and it has no Stop button: a
save that is cut off in the middle of a write into the file itself would
leave half a text.

### The bytes, in hex

The hex view stays as it is, and a cursor stands on one of its bytes: a box
over the byte's two digits and one over its character in the text beside
them. What is typed is written *over* bytes. Nothing is put in between and
nothing is taken out, so the file keeps its length. Any file that `hex`
shows can be edited, of any size and any content, in the parts of it that
are read; scrolling on reads more, as it does without the edit.

| Key | What it does |
|---|---|
| ← → ↑ ↓ PageUp PageDown Home End | move the cursor: a byte, a row, a page, the ends of the row |
| Option or Alt with ↑ or ↓ | the cursor a page up or down, as PageUp and PageDown do |
| Cmd or Ctrl with ↑ or ↓, Ctrl + Home, Ctrl + End | the cursor to the first byte, or to the last byte that is read; more of a long file is read when the cursor comes there, and the key is pressed again |
| Tab | goes between the digits and the text; the side that is typed into is framed |
| 0–9 a–f, among the digits | writes one digit of the byte, the first and then the second, and moves on; a line under the digit shows which is next |
| a character of ASCII, in the text | writes its byte and moves on |
| Backspace | steps back one byte and takes its change back; after half a byte was typed, takes that back |
| Cmd + Z or Ctrl + Z | takes the last change back |
| Cmd + S or Ctrl + S | save |
| Esc | back to the hex view, with the keyboard still in the inspector; with changes that are not saved the first Esc only says so, and the second discards them |

A click puts the cursor on a byte, among the digits or in the text. The keys
are the editor's while the keyboard is in the inspector. The foot tells the
place of the byte under the cursor and its value, how many bytes are
changed, and has a Save button.

The changed bytes are kept beside the view (place and value) and drawn over
it in a layer of their own, marked, each where the browser says its
characters stand. The view under the layer stays what is on the disk, so
discarding the changes is taking the layer away.

**Saving** is one operation (`POST /api/patch`, `Patch`) that carries only
the changed bytes, in runs of bytes that follow one another, each with its
place, and the version of the file. The worker writes each run over the
bytes at its place, in the file itself, and forces the file to the disk.
Nothing is put in the file's place, so its other names, its permissions and
whatever else the system keeps about it are untouched, and a file of any
size is saved by writing a few bytes. All runs are looked at before the
first is written: one that reaches past the end of the file refuses the
whole save, so the file is never made longer. The runs are written one
after the other, so a worker that is stopped in the middle leaves the first
of them written and the rest not; at most 2 MiB of changed bytes are saved
at once. After a save the changed bytes go into the view and out of the
layer.

**The version** of the file comes with every part that is read (`FilePart`).
A save is refused as for a text when the file is another version by then,
with the same two buttons; *Load from the disk* reads the file again and
shows it in hex where it was scrolled to. When the parts that are shown were
read from different versions, because the file was written to meanwhile, E
reads the file again and edits nothing, and is pressed once more. Whether
the file may be written to is found out at the save, which says so.

## Treemap

The `info` of a directory is a few facts: what it is, when it was made and
last modified, who may do what with it, and what it contains. The permissions
are written with the letters of `ls`, a space between the owner's three, the
group's and everyone else's, and the number beside (`rwx r-x r-x (755)`). A
time is followed by how long ago it was (`2026-12-20 06:45 (13 hours ago)`),
in the largest unit that has passed whole: minutes, hours, days, months or
years, "just now" within a minute, and "in 3 days" for a time still to come.
It is worked out when the info is put together, and not counted on while the
info is shown. The permissions, the times, and the flags, the entries of the
access control list and the extended attributes are in a font where every
character is as wide as the next, so that they stand under each other from
line to line and from item to item, and the system's own names read as such;
a list with nothing in it says "none" in the font of the words. A `-` among
the letters is faint, so that what is allowed stands out. Under
the permissions are the owner and the group by name, with their numbers
(`you (501)`). The permissions and the two holders are an operation of their
own, `GET /api/permissions?path=P`, asked when the
info is shown, because the names are the system's to tell: the worker reads
the bits and the numbers from the item and runs `stat` once for the two names,
which costs too much to do for every row of a listing. A number the system
has no name for is shown alone, and when the asking fails the lines are left
out.

Under them is what the system keeps beside the permission bits and that also
decides what may be done with an item: its flags (`hidden`, `uchg`,
`restricted`), the entries of its access control list
(`group:everyone deny delete`), and its extended attributes, each with its size
(`com.apple.quarantine (57 B)`). On macOS the flags are read from the item and named
as `ls -lO` and `chflags` name them, and one run of `ls -ldei@q` writes the list
and the attributes; elsewhere `lsattr`, `getfacl` and `getfattr` are asked,
and a flag is told as its letter with what it stands for (`i (immutable)`).
One of the three that has nothing in it says `none`; one whose tool is not
there, or fails, is left out. The list and the attributes have the short
labels `ACL` and `XAttr`, and the pointer resting on one shows what it stands
for. The labels have one width whatever they are, wide enough for the longest,
so that the values begin at the same place in every item and the eye does not
have to find them again from one item to the next. For a symlink the kind says what it
points at (`symlink to directory`), and two lines say where it leads. `Links
to` is the target as the link has it written, which is often a path from the
directory the link is in (`../../shared/notes`) and says little about where
that is. `Target path` is the absolute path of what it points at, with every
link on the way followed. The listing carries it beside each link: the worker
asks the system for it, since a `..` after a link goes up from where that
link leads, which the path as it is written does not tell. For a symlink that
points at nothing it is the path the target would be at, and the line says
that nothing is there: the part of the way that is there is followed as the
system would follow it, and the names from the first one that is missing are
added as they are written. The line is left out when the link has that very
path written. In a list, the pointer resting on the name of a link shows both.
The times are told apart: those of the symlink itself, which the listing carries beside
each link, and those of what it points at. Its permissions, owner and group
are told apart the same way. A symlink that points at nothing has
only its own. When an item was made is left out where the system or the disk
does not keep it. `treemap` measures everything under
it and shows what takes up the space on the disk; a click zooms into a
directory. A large tree takes a minute, so it is started only when it is asked
for, or when `treemap`, `age` or `calendar` is the kept mode for directories.

The measuring is a worker like the others, so that it can be killed, and it
runs at a low priority with four threads. Its life is tied to the request:
`GET /api/treemap` streams the worker's lines, which say five times a second how
far it is. When the page closes the request (the Stop button, another item,
another mode, a closed tab) the server kills the worker. A newer scan ends the
one before it.

Four threads read a tree of 2.7 million items in 30 seconds at normal priority,
where one thread took 103; that is why the measuring runs in parallel.

Sizes are what is used on the disk, as `du` counts: a file with several names
counts once. A file whose content is in the cloud takes no room on this disk.
It is in the map all the same, at its size and with stripes over its color, so
that a directory of such files is not shown as empty; the line above the map
and the one below it say how much of what they count is in the cloud. Other
disks and network volumes are left out. A directory that is itself still in
the cloud is not read, because reading it would fetch it; the line below the
map says how many there were. What is under 1/4000 of the whole is gathered as
"smaller items". Of each directory only the 200 largest files are kept by
name.

### Age and calendar

A measuring looks at the time of every file anyway, so its answer has two more
things in it, and `age` (key 3) and `calendar` (key 4) are drawn from them.
The page keeps the last measuring for five minutes: going from one of the
three drawings to another does not measure again, nor does coming back from a
file that a click led to. The line below then says when the directory was
measured, with a button that measures it anew. A list that is read again
forgets it.

`age` draws a dot for each of the 1,000 largest files: how long ago it was
last modified across, the oldest at the left, and what it takes up on the disk
up, both by the logarithm. What is both old and large is at the upper left,
which the treemap cannot say. Pointing near a dot names its file; a click
lists the file's directory in the other panel, with the cursor on the file.

`calendar` draws the days on which files were last modified: a year to a
block, the latest first, a week to a column, a day to a square, darker the
more files it has, by the logarithm. A click on a day lists its eight largest
files under the year, and each leads to the file. A file has only the time of
its last change, so a day says what was left as it is since then, not all that
was done on it.

A day is a day where the reader is. The program has no table of the world's
clocks, so the page sends with its request what its own clock is ahead of UTC,
and since when (`zone`), and the worker counts by that. Links, and what is no
regular file, are in neither drawing.

### Hidden data

An item can carry bytes beside its content: a resource fork, a named stream of a
Windows disk, or an extended attribute. No size counts them and no view of the
content shows them, so something can be hidden there. macOS shows a resource
fork and a named stream as extended attributes too, so one look at those finds
all three. When there is something suspicious among them, the `info` of the
item, a file or a directory, begins with a red box that says so, names each with
its size, and says that it can be harmless too. For a symlink the box covers
the link and what it points at, and says which of the two has it.

The worker decides what is suspicious (`src/worker/hidden_data.rs`):

- A resource fork always is.
- An attribute is not when its name begins as those of the system or of a few
  common programs do, and it is no larger than such notes are: 16 KiB for the
  system's, 1 KiB for a program's.
- Every other attribute is.

Most downloaded files have an attribute or two, so a warning about each would
soon be read by nobody. The price is that a small attribute given a name like
the system's raises no warning. It is still in the `XAttr` lines with its size,
as every attribute is. On Linux the sizes come from `getfattr`; when it cannot
read the values, only the names decide. A file that macOS keeps compressed has its
compressed content in a resource fork, which the system does not list, and
that raises no warning.

## State

Both directories are in the URL (`?left=…&right=…`), replaced as the reader
moves, so Back leaves the page in one step. Without them the page opens the
directories last shown in this browser, or home. The tabs of both panels, each
with its directory, its order and whether it has size bars, are kept in the
browser's storage, and with the page's entry in the browser's history, so that a
reload gives a window its own tabs when another window has others. A URL with a
directory that one of the tabs has shows that tab; any other directory takes
the place of the one in the shown tab. A tab other than the shown one is listed
when it is first shown. The order each panel lists in
is kept in the browser's storage too, and is not in the URL. So are when each
panel filters its list (auto, off or on), the mode the inspector last showed a
file in, the one it last showed a directory in, and whether a sound or a video
plays by itself. The rest is kept on the page only, and a reload forgets it:
what a panel's filter shows and the name typed into it, where its lists were
scrolled, the text and the choices of the last search, and the text of a
file that is edited, which is why a reload asks first while it is not saved.

## Who may use it

The server can read and change whatever its user can, so it answers only a browser that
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

Seventeen requests are POSTs. Sixteen of them must carry a body of type
`application/json`, and the seventeenth, `/api/upload`, a file as
`application/octet-stream`. No page elsewhere can send either type without
asking first, a question this server never answers; the types a form can send
are refused. Four of them, `/api/run`, `/api/reveal`,
`/api/openers` and `/api/open`, start something on the machine the Commander
runs on, or tell what is installed there, so they pass one check more: the `Host` name must be one of that machine's own (`localhost`,
`127.0.0.1`, `[::1]`), whatever `--allowed-host` adds. Two are Delete's:
`/api/assess` only reads, and `/api/trash` moves to the Trash. Two are Copy's
and Move's: `/api/survey` only reads, and `/api/transfer` copies or moves. The
other eight are `/api/rename`, `/api/duplicate`, `/api/create`,
`/api/symlink`, `/api/save`,
which carries the text of a file, `/api/patch`, which carries the bytes
that were changed in one, `/api/extract` and `/api/compress`. Eleven of the
seventeen change the disk: `/api/trash`, `/api/rename`, `/api/duplicate`,
`/api/create`, `/api/symlink`, `/api/transfer`, `/api/save`, `/api/patch`, `/api/upload`,
`/api/extract` and `/api/compress`.
Whoever is answered may read, delete, rename, duplicate, make new items and symlinks, copy,
move, upload, unpack, pack and edit through the Commander, wherever the user it runs as may.

A refusal is `403`, in one line saying that the Commander answers only a browser
that its host allows. A name ending in `.localhost` is judged by run
mode alone, which serves only files of one folder; from beyond loopback it is
refused.

## The host's side

A host forwards a prefix to the socket with the path and query unchanged and
`Host` unchanged (the server tells the Commander's address from a running
page's by it), does not buffer answers (the waiting lines and Stop depend on
it), passes the body of a request on as it comes, without holding it whole
and without a limit on its size (an upload is as large as its file), and
closes its connection to the server when the browser closes its own,
which is what ends a disk operation. It sends `Connection: close`, because an
answer in lines needs HTTP/1.1, or a connection that closes after the answer;
HTTP/1.0 with keep-alive is refused with a 505. The README shows nginx. The
server answers every request with `Connection: close` too, since `tiny_http`
gives an open connection a thread of its own and can leave one of several that
are opened together without, until another closes. Rainbox
does it in `services/commander_host.py` (one server per web app process, built
with cargo when missing or older than its source, rebuilt while serving when a
source changes) and `webapp/commander_views.py` (the prefix, and the names
ending in `.localhost`).

A host that keeps favorites puts the address they are read from on the
element the page is built in, as `data-favorites`. A GET there answers with
JSON: `favorites`, a list in the order they are shown, each with a `name` and
an absolute `path`, and optionally `settings`, a path on the host where they
are edited. Anything else an entry holds is passed over, and an entry without
a name or without an absolute path is left out. The page asks without keeping
the answer, and nothing about favorites reaches the server: going to one is a
listing like any other. Without the attribute the wizard's Favorites is off
and says that the page keeps none. Rainbox keeps them as a setting
(`webapp/commander_favorites_api.py`) and edits them at `/settings/commander`
(`webapp/commander_settings_views.py`), which can also take over the favorites
of the desktop's file manager (`system_favorites.py`).

A host can also say which languages are colored, as `data-languages` on that
element: a JSON object of ids of `web/languages.json`, each `true` or `false`.
A language it does not name is on or off as the list has it. Rainbox keeps the
choices as a setting (`webapp/commander_languages_api.py`) and shows a checkbox
for each language at `/settings/commander`.

## Dependencies

Four crates, pinned exactly: `serde` and `serde_json` for the messages,
`tiny_http` for reading requests, with its defaults off, and `trash` for
moving an item to the desktop's Trash. Only
`src/server/http.rs` names `tiny_http`; it reads requests with it and writes
every answer itself, so an answer can be flushed line by line and the library
can be replaced in one file. Only `src/worker/trash.rs` names `trash`, in one
function. `Cargo.lock` is committed and builds use
`--locked`. There is no crate for regular expressions: Search has its
matching done by ripgrep when it is installed, and by the system's grep
otherwise, so nothing needs installing for it. There is no crate for archives
either: Extract and Compress have `unzip`, `zip`, `tar` and `gzip` do the
work. And there is none for checksums: the five that Insight gives are written
out in `src/checksum.rs`, so they need no program of the system either, and
are the same on every machine. The page's three libraries are copied into `web/vendor/`, so the
page needs no network; `VERSIONS` records where each came from and its SHA-256,
and a test checks them.
