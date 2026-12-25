# Sample folder

Files to try the Commander on by hand, one for each thing the page does.
Nothing reads this folder but a person in a browser: the tests make their own
files.

| Path | What it is for |
|---|---|
| `texts/notes.txt` | a short text: raw and hex |
| `texts/page.md` | markdown with code, a table, and a script tag that must not run |
| `texts/long.txt` | 286 kB of lines, more than one part: scrolling to the end reads the next part |
| `texts/nested/` | a directory to enter with Enter and leave with Shift + Backspace |
| `media/red.png` | a 16 × 16 picture: image mode |
| `media/tone.wav` | one second of a soft tone: audio mode, P, auto-play |
| `site/index.html` | a page with a script: html mode leaves its heading, run mode changes it |
| `sizes/` | files of 8 to 64 KiB, two of them one level down: the treemap, and zooming in it |
| `texts/server.log` | a log of a morning in 1999 with errors at one time: the timeline of insight (9) |
| `media/mixed.bin` | text, zeros, and noise after each other: the strip "What is where" of insight, and hex at a place that is clicked |
| `compare/left/`, `compare/right/` | two directories that differ in every way: Compare |
| `hangs/` | never answers when `slow-worker.sh` is the worker |

## Use it

From `source/commander/`, with the program built (`cargo build`):

```
target/debug/commander serve --listen 127.0.0.1:7878 --web-directory web
```

Then open `http://127.0.0.1:7878/` and go to this folder, or name the two
panels in the address: `?left=/…/sample/texts&right=/…/sample/site`, each with
the folder's whole path.

## Search

With a panel in this folder, Shift + Space, `se`, Enter opens the page of
Search. Inside files, `script` is on lines of `site/index.html`,
`site/app.js` and `texts/page.md`, and of this file. In names, `txt` as exact
text finds the text files on every level, and the regular expression
`\.(png|wav)$` the two files of `media/`.

## Compare

Open `compare/left` and `compare/right` in the two panels; Shift + Space,
`comp`, Enter compares them. Git keeps no times, so give the files theirs
first, from this folder:

```
touch -t 199905060700 compare/*/same.txt compare/*/sub/also-same.txt compare/right/newer-left.txt compare/left/newer-right.txt compare/*/sneaky.txt
touch -t 199905070700 compare/left/newer-left.txt compare/right/newer-right.txt
```

`sneaky.txt` has one length and one date on both sides and other text: by size
and date it is the same, and by contents (Tab) it is different.

## A disk that does not answer

```
COMMANDER_WORKER="$PWD/sample/slow-worker.sh" target/debug/commander serve --listen 127.0.0.1:7878 --web-directory web
```

Open `hangs/`, inspect it, or ask for its treemap. The panel says what it
waits for and offers Stop; the other panel keeps working; Esc or Stop ends the
wait, and `pgrep -fl "sleep 600"` then finds nothing.

## A file that cannot be read

Git does not keep a file nobody may read, so make one when it is needed, and
remove it afterwards:

```
cp sample/media/red.png sample/media/locked.png && chmod 000 sample/media/locked.png
```
