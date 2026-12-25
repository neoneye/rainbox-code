# Commander visualizations

Six drawings that answer what the treemap does not. The treemap says what is
big; these say what is old, when something was worked on, how two directories
differ, what is where in a file, and when a log was busy.

| View | Where | Question |
|---|---|---|
| Byte strip | insight of a file | What is where in this file? |
| Log timeline | insight of a text with times in its lines | When was it busy, and when did errors come? |
| Age | mode 3 of a directory | What is both old and large? |
| Calendar | mode 4 of a directory | On which days were files last modified? |
| Size bars | the file list, action *Size bars* | What takes up the space here, while browsing? |
| Compare | action *Compare* | How do the two panels' directories differ? |

None of them changes the disk. All reading is done by a worker, as everything
on the disk is, at a low priority, with progress and Stop.

## Byte strip

The file is divided into at most 512 parts of equal length, none under 256
bytes. Each part is counted by itself while insight reads the file, so the file
is still read once. A part is one of:

- **filler**: at least 95 % of it is one and the same byte (zeros, usually)
- **text**: printable characters, with next to no control characters
- **dense**: near as many bits to a byte as its length allows; compressed or encrypted
- **other**: anything else, such as a program or a table of numbers

A click on the strip reads a few rows of hex at that place, under the strip,
with `/api/file`, which already takes an offset. The hex mode itself reads a
file from its top, so the strip does not jump into it.

## Log timeline

A line is *dated* when a date with a time stands near its start:
`1999-12-31 23:59:58` (also with `/` or `T`), `31/Dec/1999:23:59:58` as web
servers write it, or `Dec 31 23:59:58` as syslog does. Times are taken as they
are written; zones are not converted. Syslog leaves the year out: a month that
goes back by more than half a year begins the next year, and the page shows no
year. A line speaks of an error when it holds a word such as `error`, `fatal`
or `panic`; for a web server's line its status (5xx) decides instead.

The timeline is there when at least 8 lines and at least a tenth of all lines
are dated, over more than one second. The bars are at most 240, each a round
step wide: a second, 10 seconds, a minute, and so on up to about a year.

## Age and calendar

Both are made by the scan of the treemap, which looks at every file's metadata
anyway: `Measure` also answers with the largest files (path, bytes, time) and
with a count for each day. So one scan serves three modes, and going between
them does not scan again. The page keeps the last scan for five minutes, since
a click on a dot goes to the file and the reader comes back.

- **Age**: a dot for each of the 1,000 largest files, the time since it was last
  modified across (a logarithmic scale, the oldest at the left) and its size up
  (logarithmic). Old and large is the upper left corner.
- **Calendar**: a year to a block, a week to a column, a day to a square, darker
  with more files. A click lists the largest files of the day.

A day is a day where the reader is. The program has no time zone database, so
the page sends what its clock is ahead of UTC, and since when, with the request.

## Size bars

*Size bars* turns them on or off for a panel, and the browser keeps that. A
bar behind each row is the row's share of the directory. Directories must be
measured for that (`/api/sizes`), so the bars are off until they are asked for;
their sizes then also stand in the size column. Measuring is given up when the
panel lists another directory.

## Compare

`/api/compare` walks both trees together. An item is only on the left, only on
the right, newer on the left, newer on the right, different, or the same. A
directory that is on one side only is one difference, with the number of items
in it. Links are compared by where they point and not followed.

By size and date, two files are the same when their sizes are equal and their
times are within two seconds, which is as exact as FAT keeps a time. By
contents, files of equal size are read and compared byte by byte, and their
dates only say which is newer when they differ.

The page shows a bar with a segment for each group, and the list of
differences. Enter shows the chosen one in both panels.
