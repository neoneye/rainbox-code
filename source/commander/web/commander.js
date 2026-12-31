// The Commander's page: a file manager with two panels, built inside
// the element `#commander` of whatever page loads this script. Its styles are
// commander.css; its answers come from the Commander's server, in lines of JSON
// (src/protocol.rs).
(function () {
  'use strict';

  // ---- logic without a page (tested through node) -------------------------

  // The selection while Shift is held: the rows from the one where Shift went
  // down (`anchor`) towards the cursor are turned `on` or off, on top of what
  // was selected before (`base`). Going back towards the anchor undoes.
  // The row the cursor is on is not among them: an arrow key takes the row
  // the cursor leaves, so one press is one row. With `through` the cursor's
  // row is taken as well, as a Shift-click on a row takes that row.
  // `names` holds null for a row that cannot be selected ('..').
  function selectRange(base, names, anchor, cursor, on, through) {
    const selection = new Set(base);
    for (let index = Math.min(anchor, cursor); index <= Math.max(anchor, cursor); index++) {
      if (names[index] === null) continue;
      if (index === cursor && !through) continue;
      if (on) selection.add(names[index]); else selection.delete(names[index]);
    }
    return selection;
  }

  // Rows of 16 bytes: offset, hex in two groups of eight, printable ASCII.
  // How a byte shows in the text beside the hex digits: as its character when
  // it is a printable one of ASCII, and as a dot otherwise.
  function byteAsCharacter(byte) {
    return byte >= 0x20 && byte < 0x7f ? String.fromCharCode(byte) : '.';
  }

  // A row of the hex view is the place of its first byte in eight digits, two
  // spaces, sixteen bytes in two digits and a space each with one space more
  // after the eighth, a space, and the sixteen bytes as text. A whole row
  // with its line break is this many characters.
  const HEX_ROW_LENGTH = 77;

  // The column of a row where the two digits of its byte number `index`
  // (0 to 15) begin, and the one where its character stands in the text.
  function hexColumnOf(index) { return 10 + index * 3 + (index >= 8 ? 1 : 0); }
  function textColumnOf(index) { return 60 + index; }

  // Which byte of its row the character in `column` belongs to:
  // { index, side, nibble }, the byte's number in the row, whether the column
  // is among the digits ('hex') or in the text ('text'), and which of the two
  // digits it is. The space after a byte's digits counts as its second digit.
  // Null for a column of the row's place, or between the two sides.
  function byteAtHexColumn(column) {
    if (column >= 60) return column < 76 ? { index: column - 60, side: 'text', nibble: 0 } : null;
    for (let index = 0; index < 16; index++) {
      const begins = hexColumnOf(index);
      if (column >= begins && column <= begins + 2) return { index, side: 'hex', nibble: column === begins ? 0 : 1 };
    }
    return null;
  }

  // The byte `value` with one of its two hex digits written over: the first
  // digit when `nibble` is 0, the second when it is 1.
  function withNibble(value, digit, nibble) {
    return nibble === 0 ? (digit << 4) | (value & 0x0f) : (value & 0xf0) | digit;
  }

  // The changed bytes of a hex edit as a save sends them. `changes` is a Map
  // from the place of a byte to its new value; the answer is a list of
  // { offset, bytes }, in order, with bytes that follow one another in one
  // entry (BytesAt in src/protocol.rs).
  function runsOfBytes(changes) {
    const runs = [];
    [...changes.keys()].sort((a, b) => a - b).forEach(offset => {
      const last = runs[runs.length - 1];
      if (last && last.offset + last.bytes.length === offset) last.bytes.push(changes.get(offset));
      else runs.push({ offset, bytes: [changes.get(offset)] });
    });
    return runs;
  }

  // Whether two versions of a file (FileVersion in src/protocol.rs) are the
  // same one.
  function sameVersion(a, b) {
    return !!a && !!b && a.size === b.size && a.modified_seconds === b.modified_seconds &&
      a.modified_nanoseconds === b.modified_nanoseconds;
  }

  // The foot of a hex edit view.
  //   offset    the place of the byte under the cursor
  //   value     that byte, as it would be saved
  //   changed   how many bytes differ from what is on the disk
  //   saving    whether a save is on its way
  //   saved     after a save: { at: the time of day }; null before the first
  //   saveKey   what the key that saves is called
  function hexEditFoot(state) {
    if (state.saving) return 'Saving \u2026';
    const where = 'At ' + state.offset.toString(16).padStart(8, '0') + ': ' +
      state.value.toString(16).padStart(2, '0') + ' (' + state.value + ')';
    if (state.changed) {
      return where + ' \u2014 ' + state.changed + (state.changed === 1 ? ' byte' : ' bytes') + ' changed, ' +
        state.saveKey + ' saves, Esc leaves';
    }
    if (state.saved) return where + ' \u2014 saved ' + state.saved.at;
    return where + ' \u2014 type over the bytes; Tab goes between the digits and the text, Esc leaves';
  }

  // How many rows hex draws for `bytes` bytes: 16 bytes to a row.
  function rowsOfHex(bytes) {
    return Math.ceil(bytes / 16);
  }

  function hexRows(bytes, offset) {
    const rows = [];
    for (let i = 0; i < bytes.length; i += 16) {
      let hex = '', text = '';
      for (let j = 0; j < 16; j++) {
        if (j === 8) hex += ' ';
        if (i + j < bytes.length) {
          const b = bytes[i + j];
          hex += b.toString(16).padStart(2, '0') + ' ';
          text += byteAsCharacter(b);
        } else {
          hex += '   ';
        }
      }
      rows.push((offset + i).toString(16).padStart(8, '0') + '  ' + hex + ' ' + text);
    }
    return rows.join('\n') + (rows.length ? '\n' : '');
  }

  function formatSize(n) {
    if (n === null || n === undefined) return '';
    if (n < 1000) return n + ' B';
    const units = ['kB', 'MB', 'GB', 'TB'];
    let u = -1;
    do { n /= 1000; u++; } while (n >= 999.95 && u < units.length - 1);
    return n.toFixed(1) + ' ' + units[u];
  }

  // The size of a file for the inspector's info: the short form, and from a
  // thousand bytes on the exact count beside it, its digits in threes:
  // "245.5 kB (245 512 bytes)".
  function sizeInWords(bytes) {
    if (bytes < 1000) return formatSize(bytes);
    const digitsInThrees = String(bytes).replace(/\B(?=(\d{3})+$)/g, ' ');
    return formatSize(bytes) + ' (' + digitsInThrees + ' bytes)';
  }

  // 'image', 'audio' or 'video' by the file's name, or null.
  // Which drawing stands before the name of a row in a list: the one of the
  // directory above, of a directory, of an image, a sound, a video or an
  // archive, which are told by the name, and otherwise the one of a file.
  function iconOf(row) {
    if (row.kind === 'up' || row.kind === 'dir') return row.kind;
    if (row.kind !== 'file') return 'file';
    return mediaKind(row.name) || (archiveOf(row.name) ? 'archive' : 'file');
  }

  function mediaKind(name) {
    if (/\.(a?png|jpe?g|gif|webp|avif|svg|bmp|ico|tiff?|heic|jxl)$/i.test(name)) return 'image';
    if (/\.(mp3|wav|m4a|aac|og[ga]|opus|flac|aiff?|weba)$/i.test(name)) return 'audio';
    if (/\.(mp4|m4v|mov|webm|ogv|mkv)$/i.test(name)) return 'video';
    return null;
  }

  // The rows among `rows` that are images, which the viewer goes through.
  function imagesOf(rows) {
    return rows.filter(row => row.kind === 'file' && !row.broken && mediaKind(row.name) === 'image');
  }

  // Where an arrow key takes the cursor from the tile `at`, in a list drawn
  // as tiles with `columns` of them in a line; null for another key. Up from
  // the first line stays, where a line has several. The place may be beyond
  // either end of the list.
  function stepAmongTiles(key, at, columns) {
    switch (key) {
      case 'ArrowLeft': return at - 1;
      case 'ArrowRight': return at + 1;
      case 'ArrowUp': return at < columns && columns > 1 ? at : at - columns;
      case 'ArrowDown': return at + columns;
      default: return null;
    }
  }

  // The measures of an image of `width` by `height` pixels when it is made
  // small: no side longer than `longest`, and never larger than it is.
  function thumbnailSize(width, height, longest) {
    const share = Math.min(1, longest / Math.max(width, height));
    return { width: Math.max(1, Math.round(width * share)), height: Math.max(1, Math.round(height * share)) };
  }

  // The mode a file opens in: as what it is for an image or a sound, hex when the first bytes hold a zero (text does
  // not), markdown or html by its name, raw otherwise.
  function defaultMode(name, bytes) {
    if (mediaKind(name)) return mediaKind(name);
    if (bytes.subarray(0, 8192).includes(0)) return 'hex';
    if (/\.html?$/i.test(name)) return 'html';
    return /\.(md|markdown|mdown|mkd)$/i.test(name) ? 'markdown' : 'raw';
  }

  // The languages that are colored, of `languages` (web/languages.json): those
  // the list has on, but where `choices` says something else for one, as
  // { swift: true, less: false }.
  function languagesOn(languages, choices) {
    return languages.filter(one => choices && typeof choices[one.id] === 'boolean' ? choices[one.id] : one.on);
  }

  // What stands at the end of the name of a copy or of an example, after the
  // ending that says what the file is.
  const ENDINGS_OF_A_COPY = /(?:\.(?:bak|backup|old|orig|example|sample|dist|template)|~)$/i;

  // The language of `languages` that a file is in, or null: by its name, and
  // when that says nothing by `start`, the first characters of its text.
  //
  // A whole name goes before an ending (`Cargo.lock` is TOML), and an ending
  // before a name with something after it (`Dockerfile.dev`, `.env.local`).
  function languageOf(name, start, languages) {
    const plain = name.replace(ENDINGS_OF_A_COPY, '').toLowerCase();
    const ending = plain.slice(plain.lastIndexOf('.') + 1);
    const has = (list, test) => list.some(one => test(one.toLowerCase()));
    return languages.find(one => has(one.names, whole => whole === plain)) ||
      (plain.lastIndexOf('.') > 0 && languages.find(one => one.endings.includes(ending))) ||
      languages.find(one => has(one.names, whole => plain.startsWith(whole + '.'))) ||
      languageOfStart(start, languages);
  }

  // The language that the first line of a text names.
  const STARTS = [
    [/^#!.*\b(?:ba|z|k|da)?sh\b/, 'shell'],
    [/^#!.*\bpython/, 'python'],
    [/^#!.*\b(?:node|deno|bun)\b/, 'javascript'],
    [/^#!.*\bruby\b/, 'ruby'],
    [/^#!.*\bperl\b/, 'perl'],
    [/^diff --git /, 'diff'],
    [/^<\?xml\b/, 'xml'],
    [/^<!doctype html\b/i, 'html'],
  ];
  function languageOfStart(start, languages) {
    const found = STARTS.find(([begins]) => begins.test(start));
    return (found && languages.find(one => one.id === found[1])) || null;
  }

  // The inspection mode the browser keeps for files, and the one it keeps for
  // directories: the reader's last choice, which the next item opens in.
  //
  // For a directory that is info, or one of the three drawings that a
  // measuring makes: treemap, age and calendar. For a file it is one of five.
  // Info shows what is known about the file and insight what reading it
  // through tells, the others its content: raw and hex show every file that
  // way, and preview shows each file as what it is, the mode it opens in by
  // itself (an image as an image, a page as html, markdown formatted, text
  // raw, bytes that are no text as hex).
  const FILE_MODES_KEPT = ['info', 'insight', 'raw', 'hex', 'preview'];
  const DIR_MODES_KEPT = ['info', 'treemap', 'age', 'calendar'];

  // What is kept when the reader chooses `mode` for a file that opens by
  // itself as `usual`. Choosing the mode a file opens in anyway asks for
  // nothing but the file as what it is, so it keeps preview, as markdown,
  // html, run and the image, sound and video do. Raw and hex are kept as
  // themselves when they are chosen for a file that would open as something
  // else: that is asking for the bytes. Follow and edit keep nothing, and null
  // says so: each is chosen for one file, a log that is watched or a file that
  // is changed, and the files after it are not followed or opened for editing
  // because of it.
  function fileModeToKeep(mode, usual) {
    if (mode === 'follow' || mode === 'edit') return null;
    if (mode === 'info' || mode === 'insight') return mode;
    if ((mode === 'raw' || mode === 'hex') && mode !== usual) return mode;
    return 'preview';
  }

  // The mode a file that opens by itself as `usual` is shown in when `kept`
  // is the kept mode for files.
  function fileModeToShow(kept, usual) {
    return ['info', 'insight', 'raw', 'hex'].includes(kept) ? kept : usual;
  }

  // The modes of a file that the picker in the inspector's head lists, in the
  // order of its rows: the ways of showing the content first, then follow,
  // which shows the end of the content and what is added to it, and insight,
  // which shows what reading all of it tells. Info is not among them: it has
  // a button of its own.
  const PICKER_MODES = ['image', 'audio', 'video', 'raw', 'hex', 'markdown', 'html', 'run', 'follow', 'insight'];

  // The kept modes for files that show every file the same way, whatever it
  // is. With one of them kept, no file is shown as what it is.
  const KEPT_AS_THEMSELVES = ['raw', 'hex', 'insight'];

  // What the picker says is chosen for a file. `mode` is the mode the file is
  // shown in, `usual` the one it opens in by itself, and `kept` the kept mode
  // for files.
  //
  // Returns `mode`, the mode of the picker that is chosen, and `auto`,
  // whether it is chosen because the file is that: auto is the choice that
  // shows each file as what it is. No file is followed or read through for
  // its insight by itself, so those are never auto. While the info is shown,
  // which is no mode of the picker, and before the file is read, the picker
  // says what the file would be shown as: raw, hex or insight when that is
  // kept, and otherwise the file as what it is. Before the file is read
  // nothing is known of what it is, and `mode` is then null unless one of
  // those three is kept.
  function pickerChoice(mode, usual, kept) {
    const keptAsItself = KEPT_AS_THEMSELVES.includes(kept);
    const chosen = PICKER_MODES.includes(mode) ? mode : (keptAsItself ? kept : usual);
    return { mode: chosen || null, auto: !keptAsItself && chosen === usual };
  }

  // What the button of the picker says for a choice: "auto · image" for a
  // file that is shown as what it is, and the name of the mode otherwise.
  function pickerChoiceInWords(choice) {
    if (!choice.auto) return choice.mode;
    return choice.mode ? 'auto · ' + choice.mode : 'auto';
  }

  // The mode an item that is no file is shown in when `kept` is the kept mode
  // for directories; `kind` is the kind of its row. Only a directory of the
  // listing is measured by itself: not the row of the directory above, which
  // the cursor is on whenever a directory is entered and which holds far
  // more, and not a special file, which has nothing to measure.
  function dirModeToShow(kept, kind) {
    return kind === 'dir' && DIR_MODES_KEPT.includes(kept) ? kept : 'info';
  }

  // `stored` when it is one of `modes`, and `otherwise` when it is not: what
  // the browser kept may be from another version of the page, or nothing.
  function keptMode(stored, modes, otherwise) {
    return modes.includes(stored) ? stored : otherwise;
  }

  // The result of an answer in lines: its last line that holds something, or
  // null when there is none.
  function lastLine(text) {
    const lines = text.split('\n').filter(line => line.trim() !== '');
    return lines.length ? JSON.parse(lines[lines.length - 1]) : null;
  }

  const NO_ANSWER = 'no answer from the Commander\'s server';

  // What a request was answered with: the last line when it is a result or an
  // error, and the no-answer error when the answer ended without one (nothing
  // at all, or only lines that say how far it is).
  function resultOf(text) {
    let line;
    try { line = lastLine(text); } catch (error) { line = null; }
    if (!line || ['waiting', 'progress', 'total', 'hit', 'followed'].includes(line.type)) {
      return { type: 'error', kind: 'other', error: NO_ANSWER };
    }
    return line;
  }

  // Whether `text` ends in a line of the protocol: an object with a `type`.
  function endsInALine(text) {
    try {
      const line = lastLine(text);
      return !!line && typeof line === 'object' && typeof line.type === 'string';
    } catch (error) {
      return false;
    }
  }

  // The longest part of a host's own refusal that is shown.
  const REFUSAL_SHOWN = 200;

  // What an answer with this status and body says. An answer that is not a 200
  // and not in lines is the host's own refusal, such as "The Commander is not
  // ready yet": an error whose text is the start of its body, shown as plain
  // text. Every other answer is its result (resultOf).
  function answerOf(status, text) {
    if (status !== 200 && !endsInALine(text)) {
      const said = text.trim().slice(0, REFUSAL_SHOWN);
      return { type: 'error', kind: 'other', error: said || NO_ANSWER };
    }
    return resultOf(text);
  }

  // What the file manager is called where a browser with this user agent
  // runs: the words after "Reveal in".
  function fileManagerName(userAgent) {
    if (/Mac/.test(userAgent)) return 'Finder';
    if (/Win/.test(userAgent)) return 'File Explorer';
    return 'the file manager';
  }

  // What the Action wizard offers, in the order it lists them, for a
  // `situation`:
  //   where          where it was opened: 'files' or 'inspector'
  //   count          how many items it would act on
  //   files          how many of them a browser can download (downloadable)
  //   destination    the directory the other panel lists; null when it lists
  //                  none, as when it shows the inspector
  //   sameDirectory  whether that is the directory the items are in
  //   fileManager    what Reveal shows an item in (fileManagerName)
  //   onThisMachine  whether the browser is on the machine the Commander runs on
  //   originLocked   whether the Commander may not change the directory the
  //                  items are in
  //   destinationLocked  whether it may not change the one the other panel lists
  //   favorites      whether the page the Commander is on keeps favorites
  // In a directory that may not be changed, nothing can be added, taken out
  // or given another name: Delete, Move, Rename, Duplicate, New directory and
  // New file need the origin to take it, and Copy and Move the destination.
  // A choice that is not `available` says `why`. One that `asksFirst` has a
  // page of its own for the button that starts it; one that does not is
  // started from the page that says what it does; one that is done `atOnce`
  // has no page at all, and is started from the list. Reload lists a panel
  // again, and is always there. Swap is about the
  // panels, not the items, so it is always there,
  // and so is Sort, which is about the order of a panel's list.
  // Copy path puts the paths of the items on the clipboard, and is named by
  // how many there are. Open starts an app with one item, on the machine the
  // Commander runs on, as Reveal opens its window there. New directory and
  // New file make an empty item in the directory the panel lists, so they
  // need no item, and are there wherever that directory may be changed.
  // Download has the browser save the files among the items, where the
  // browser keeps what it downloads. Upload takes files the user chooses in
  // the browser's own window for that, and writes them into the directory
  // the panel lists, so it needs no item either. Extract unpacks one archive
  // beside it, under a name the wizard asks for, and Compress packs the items
  // into a new archive in their directory, whose name says its kind.
  // Favorites takes a panel to one of the directories the host keeps as
  // favorites, so it needs no item; it is off where the host keeps none.
  // Thumbnails draws the list of a panel as tiles with small pictures.
  // Size bars and Compare are about the directories the panels list: bars
  // behind the rows of a list, and what differs between the two. An
  // action that is added goes to the end of the list, so that the digits of
  // the actions before it stay what they were.
  function actionChoices(situation) {
    const nothing = situation.count === 0 ? 'Nothing is selected.' : null;
    const nowhere = whyNowhere(situation);
    let notOne = null;
    if (situation.count > 1) notOne = 'Reveal shows one item, and ' + situation.count + ' are selected.';
    else if (!situation.onThisMachine) notOne = 'Reveal opens a window on the machine the Commander runs on, and this browser is on another.';
    const notOneName = situation.count > 1
      ? 'Rename gives one item another name, and ' + situation.count + ' are selected.' : null;
    const notOneCopy = situation.count > 1
      ? 'Duplicate copies one item, and ' + situation.count + ' are selected.' : null;
    let notOneOpen = null;
    if (situation.count > 1) notOneOpen = 'Open opens one item, and ' + situation.count + ' are selected.';
    else if (!situation.onThisMachine) notOneOpen = 'Open starts an app on the machine the Commander runs on, and this browser is on another.';
    const lockedHere = whyLockedHere(situation), lockedThere = whyLockedThere(situation);
    const notOneLink = situation.count > 1
      ? 'A symlink leads to one item, and ' + situation.count + ' are selected.' : null;
    // A symlink needs only one of the two directories to take it.
    const noPlace = symlinkPlaces(situation).every(place => place.why) ? lockedHere : null;
    let noFile = null;
    if (!situation.files) {
      noFile = situation.count > 1
        ? 'Only files can be downloaded, and none of these is one.'
        : 'Only a file can be downloaded, and this is not one.';
    }
    let noArchive = null;
    if (situation.count > 1) noArchive = 'Extract unpacks one archive, and ' + situation.count + ' are selected.';
    else if (!situation.archive) noArchive = 'Extract unpacks a file whose name ends in ' + ARCHIVE_ENDINGS_IN_WORDS + '.';
    const noFavorites = situation.favorites ? null : 'The page this Commander is on keeps no favorites.';
    let notTwo = null;
    if (situation.unlisted) notTwo = 'One of the panels lists no directory.';
    else if (situation.sameInBoth) notTwo = 'Both panels list the same directory.';
    const choice = (id, label, detail, why, asksFirst, atOnce) =>
      ({ id, label, detail, available: !why, why: why || null, asksFirst, atOnce: !!atOnce });
    const there = 'to ' + (situation.destination || 'the other panel');
    return [
      choice('delete', 'Delete', 'moves to Trash', nothing || lockedHere, true),
      choice('copy', 'Copy', there, nothing || nowhere || lockedThere, true),
      choice('move', 'Move', there, nothing || nowhere || lockedThere || lockedHere, true),
      choice('reveal', 'Reveal', 'in ' + (situation.fileManager || 'the file manager'), nothing || notOne, false),
      choice('rename', 'Rename', 'gives it another name', nothing || notOneName || lockedHere, false),
      choice('swap', 'Swap', 'left panel \u2194 right panel', null, false, true),
      choice('paths', situation.count > 1 ? 'Copy paths' : 'Copy path',
        situation.count > 1 ? 'to the clipboard, one to a line' : 'to the clipboard', nothing, false, true),
      choice('duplicate', 'Duplicate', 'makes a copy beside it', nothing || notOneCopy || lockedHere, false),
      choice('sort', 'Sort', 'by name, date, size or extension', null, false),
      choice('reload', 'Reload', 'lists the panel again', null, false, true),
      choice('open', 'Open', 'with its app, or with one you choose', nothing || notOneOpen, true),
      choice('newdir', 'New directory', 'makes an empty directory here', lockedHere, false),
      choice('newfile', 'New file', 'makes an empty file here', lockedHere, false),
      choice('goto', 'Go to', 'a path you type or paste', null, false),
      choice('search', 'Search', 'for names, or for text inside files', null, false),
      choice('download', 'Download',
        'the browser saves ' + (situation.files > 1 ? 'them' : 'it') + ' in its download folder', nothing || noFile, false, true),
      choice('upload', 'Upload',
        'files you choose, into ' + (situation.where === 'inspector' ? 'the directory this item is in' : 'this directory'),
        lockedHere, false, true),
      choice('extract', 'Extract', 'unpacks the archive beside it', nothing || noArchive || lockedHere, false),
      choice('compress', 'Compress', 'packs into a zip, tgz, tar or gz file here', nothing || lockedHere, false),
      choice('favorites', 'Favorites', 'goes to a directory you keep at hand', noFavorites, false),
      choice('sizes', 'Size bars', situation.sizeBars
        ? 'takes the bars away' : 'shows what takes up the space here', null, false, true),
      choice('compare', 'Compare', 'left panel \u2194 right panel, and what differs', notTwo, false),
      choice('newtab', 'New tab', 'this directory once more, in a tab of its own', null, false, true),
      choice('closetab', 'Close tab', 'and shows the one beside it',
        situation.onlyTab ? 'The panel has only this tab.' : null, false, true),
      choice('symlink', 'Create symlink', 'makes a link that leads to it', nothing || notOneLink || noPlace, false),
      choice('thumbnails', 'Thumbnails', situation.thumbnails
        ? 'lists the items in rows again' : 'shows the images here as small pictures', null, false, true),
    ];
  }

  // Why nothing can be put in the directory of the other panel, of the
  // `situation` that actionChoices takes: null when it lists one that is
  // another than the items'.
  function whyNowhere(situation) {
    if (situation.where === 'inspector') return 'The other panel lists the directory this item is in.';
    if (situation.destination === null) return 'The other panel lists no directory, so there is nowhere to transfer to.';
    return situation.sameDirectory ? 'Both panels list the same directory.' : null;
  }

  // Why the directory of the items may not be changed, and the one of the
  // other panel. The directory is not named: its path stands over the panel,
  // and the sentence is under several choices at once.
  function whyLockedHere(situation) {
    if (!situation.originLocked) return null;
    return situation.where === 'inspector'
      ? 'The Commander may not write in the directory this item is in.'
      : 'The Commander may not write in this directory.';
  }
  function whyLockedThere(situation) {
    return situation.destinationLocked ? 'The Commander may not write in the directory of the other panel.' : null;
  }

  // Where a symlink to an item can be put. The first place that has no `why`
  // is the one its page opens with.
  function symlinkPlaces(situation) {
    return [
      { id: 'other', label: 'in the other panel', why: whyNowhere(situation) || whyLockedThere(situation) },
      { id: 'here', label: 'beside the item', why: whyLockedHere(situation) },
    ];
  }

  // How a symlink says where its item is. `about` tells what that means when
  // one of the two is moved.
  const SYMLINK_TARGETS = [
    { id: 'full', label: 'full path', about: 'The link still works when it is moved, and no longer when the item is.' },
    { id: 'relative', label: 'relative path', about: 'The link still works when it is moved together with the item, and no longer when only one of them is.' },
  ];

  // The endings of a name that say an archive, and the kind each says. An
  // ending that another one ends in comes before it, so that ".tar.gz" is
  // not taken for ".gz". The Commander goes by the same list.
  const ARCHIVE_ENDINGS = [
    ['.tar.gz', 'tgz'],
    ['.tgz', 'tgz'],
    ['.tar', 'tar'],
    ['.zip', 'zip'],
    ['.gz', 'gz'],
  ];
  const ARCHIVE_ENDINGS_IN_WORDS = '.zip, .tgz, .tar.gz, .tar or .gz';

  // The archive that `name` says by its ending, in capitals or not: its
  // `kind` ('zip', 'tgz', 'tar' or 'gz') and its `stem`, the name without
  // the ending. null for a name with another ending, and for one that is
  // nothing but the ending.
  function archiveOf(name) {
    const lower = name.toLowerCase();
    for (const [ending, kind] of ARCHIVE_ENDINGS) {
      if (name.length > ending.length && lower.endsWith(ending)) {
        return { kind, stem: name.slice(0, name.length - ending.length) };
      }
    }
    return null;
  }

  // Whether Extract can unpack the item of `row`: anything but a directory
  // whose name says an archive.
  function isArchive(row) {
    return row.kind !== 'dir' && archiveOf(row.name) !== null;
  }

  // The name offered for what the archive called `name` is unpacked as: the
  // name without its ending, "photos" for "photos.zip", and "photos 2" and so
  // on while an item in `taken` has that name, or something unfinished (the
  // name with ".partial" added) is in its way. What a .gz file holds is one
  // file, so there the number goes before the file's own ending: "notes
  // 2.txt" for "notes.txt.gz".
  function extractName(name, taken) {
    const archive = archiveOf(name);
    const cut = archive.kind === 'gz' ? stemLength(archive.stem, false) : archive.stem.length;
    for (let number = 1; ; number++) {
      const offered = archive.stem.slice(0, cut) + (number > 1 ? ' ' + number : '') + archive.stem.slice(cut);
      if (!taken.includes(offered) && !taken.includes(offered + '.partial')) return offered;
    }
  }

  // The name offered for an archive of the items called `names`: a zip file
  // named after the one item, "notes.txt.zip", or "Archive.zip" for several;
  // and "Archive 2.zip" and so on while an item in `taken` has that name, or
  // something unfinished is in its way.
  function archiveName(names, taken) {
    const stem = names.length === 1 ? names[0] : 'Archive';
    for (let number = 1; ; number++) {
      const offered = stem + (number > 1 ? ' ' + number : '') + '.zip';
      if (!taken.includes(offered) && !taken.includes(offered + '.partial')) return offered;
    }
  }

  // Whether `typed` can be the name of a new archive of the items in `rows`,
  // in a directory whose items are called `taken`. On top of what any new
  // name must be (renameCheck), its ending must say a kind of archive, and a
  // .gz file holds one file and nothing else.
  function archiveNameCheck(typed, rows, taken) {
    const asName = renameCheck('', typed, taken);
    if (!asName.ok) return asName;
    const archive = archiveOf(typed);
    if (!archive) return { ok: false, why: 'The name of an archive ends in ' + ARCHIVE_ENDINGS_IN_WORDS + '.' };
    if (archive.kind === 'gz' && (rows.length > 1 || rows[0].kind === 'dir')) {
      return { ok: false, why: 'A .gz file holds one file. For several items or a directory, end the name in .zip, .tgz or .tar.' };
    }
    return { ok: true, why: null };
  }

  // How far an unpacking is, in words. `done` and `total` each count items
  // and bytes; `seconds` is what secondsLeft gave. The bytes are those of the
  // archive that were read, for a tar, tgz or gz file, and those that are
  // unpacked, for a zip file: "Unpacking … 12.0 MB of 52.4 MB · about 20 s
  // left". A zip file whose list could not be read is counted in its items:
  // "Unpacking … 3 of 6 items".
  function unpackingInWords(done, total, seconds) {
    if (!total.bytes) {
      return 'Unpacking \u2026 ' + Math.min(done.items, total.items).toLocaleString('en-US') + ' of ' + plural(total.items, 'item', 'items');
    }
    const unpacked = 'Unpacking \u2026 ' + formatSize(Math.min(done.bytes, total.bytes)) + ' of ' + formatSize(total.bytes);
    return seconds === null ? unpacked : unpacked + ' \u00b7 ' + timeLeftInWords(seconds);
  }

  // How far a packing is, in words. `total` is what was counted before the
  // packing started, the items with everything under them and the bytes of
  // the files among them; `done` has how many of those bytes have been read;
  // `seconds` is what secondsLeft gave. "Packing 6 items … 12.0 MB of 52.4 MB
  // · about 20 s left", and with nothing but empty files and directories:
  // "Packing 3 items …".
  function packingInWords(done, total, seconds) {
    const packing = 'Packing ' + plural(total.items, 'item', 'items') + ' \u2026';
    if (!total.bytes) return packing;
    const read = packing + ' ' + formatSize(Math.min(done.bytes, total.bytes)) + ' of ' + formatSize(total.bytes);
    return seconds === null ? read : read + ' \u00b7 ' + timeLeftInWords(seconds);
  }

  // ---- insight: what reading a file through tells about it ----

  // A file smaller than this many bytes has its insight worked out as soon as
  // the mode shows it. A larger one takes time to read through, so it waits
  // until the reader asks for it.
  const INSIGHT_AT_ONCE_BELOW = 1000000;
  function insightStartsAtOnce(size) {
    return size < INSIGHT_AT_ONCE_BELOW;
  }

  // How far the reading of a file for its insight is: "Reading big.iso …
  // 120.0 MB of 2.1 GB · about 12 s left". `seconds` is what secondsLeft
  // gave, null while that cannot be said.
  function analyzingInWords(name, bytes, size, seconds) {
    const read = 'Reading ' + name + ' \u2026 ' + formatSize(Math.min(bytes, size)) + ' of ' + formatSize(size);
    return seconds === null ? read : read + ' \u00b7 ' + timeLeftInWords(seconds);
  }

  // "1,204 (12.3%)": how many of `all` bytes, and what share of them that is.
  // A share that rounds to nothing or to everything is said to be under or
  // over, so that 0.0% and 100.0% are not said of some and of nearly all.
  function countWithShare(count, all) {
    if (!count) return 'none';
    const percent = count / all * 100;
    let share = percent.toFixed(1);
    if (count === all) share = '100';
    else if (percent < 0.1) share = 'under 0.1';
    else if (percent > 99.9) share = 'over 99.9';
    return count.toLocaleString('en-US') + ' (' + share + '%)';
  }

  // How the bytes of a file read as text, in words, by what the Commander
  // calls it.
  function encodingInWords(encoding) {
    const byMark = ', by the byte-order mark at its start';
    return {
      ascii: 'Text in ASCII',
      utf8: 'Text in UTF-8',
      utf8_with_mark: 'Text in UTF-8, with a byte-order mark at its start',
      utf16_little_endian: 'Text in UTF-16, little-endian' + byMark,
      utf16_big_endian: 'Text in UTF-16, big-endian' + byMark,
      utf32_little_endian: 'Text in UTF-32, little-endian' + byMark,
      utf32_big_endian: 'Text in UTF-32, big-endian' + byMark,
      eight_bit: 'Text in an encoding older than UTF-8, such as Latin-1 or Windows-1252, by the look of it',
      no_text: 'No text',
    }[encoding] || encoding;
  }

  // How the lines of a text end. `endings` counts the line feeds that stand
  // alone (lf), the carriage returns followed by a line feed (crlf), and the
  // carriage returns that stand alone (cr).
  function lineEndingsInWords(endings) {
    const kinds = [
      ['LF', endings.lf, 'as on Unix and macOS'],
      ['CRLF', endings.crlf, 'as on Windows'],
      ['CR', endings.cr, 'as on the classic Mac'],
    ].filter(kind => kind[1] > 0);
    if (!kinds.length) return 'none: it is one line';
    if (kinds.length === 1) return kinds[0][0] + ', ' + kinds[0][2];
    return 'mixed: ' + kinds.map(kind => kind[1].toLocaleString('en-US') + ' ' + kind[0]).join(', ');
  }

  // What the lines of a text are indented with, by how many of them begin
  // with a tab and how many with a space.
  function indentationInWords(text) {
    const tabs = text.lines_beginning_with_tab, spaces = text.lines_beginning_with_space;
    if (!tabs && !spaces) return 'none';
    if (tabs && spaces) {
      return 'mixed: ' + plural(tabs, 'line begins', 'lines begin') + ' with a tab, ' +
        spaces.toLocaleString('en-US') + ' with a space';
    }
    return tabs ? 'tabs, on ' + plural(tabs, 'line', 'lines') : 'spaces, on ' + plural(spaces, 'line', 'lines');
  }

  // How much a byte of the file holds, from 0 to 8 bits, and what bytes that
  // hold so much usually are.
  function entropyInWords(bits) {
    const said = bits.toFixed(2) + ' bits per byte';
    if (bits === 0) return said + ': every byte is the same';
    if (bits >= 7.5) return said + ', close to the 8 a byte can hold: compressed or encrypted, by the look of it';
    if (bits >= 6) return said + ': dense, as a program or packed data is';
    if (bits >= 3.5) return said + ': as text has, and data that is not packed';
    return said + ': few different bytes, or the same ones over and over';
  }

  // What a name ends in after its last dot, in lower case, or null: for a
  // name without a dot, and for one whose only dot is its first character.
  function endingOfName(name) {
    const dot = name.lastIndexOf('.');
    return dot <= 0 || dot === name.length - 1 ? null : name.slice(dot + 1).toLowerCase();
  }

  // Whether the name of a file ends as the names of files of its `kind` do,
  // in words that follow "Its name"; null for a kind whose files are named
  // any way. `kind` is what the Commander found the file to be by its first
  // bytes.
  function nameFitInWords(name, kind) {
    if (kind.name_fits === null || kind.name_fits === undefined) return null;
    const ending = endingOfName(name);
    if (kind.name_fits) return 'ends in .' + ending + ', as the names of such files do';
    const shown = kind.usual_endings.slice(0, 4).map(usual => '.' + usual);
    const usual = shown.join(', ') + (kind.usual_endings.length > shown.length ? ' and others' : '');
    return (ending ? 'ends in .' + ending : 'has no ending') + '; such files usually end in ' + usual;
  }

  // What the insight view shows of a file called `name` that has `size`
  // bytes: its sections in order, each with a title and its facts, a fact
  // being a label, what is said, and when it is drawn in a way of its own
  // how ('copy': with a button that copies it; 'warning': as something to
  // look at). The section of the bytes has the counts for its drawing, and
  // that of the strings the strings. The timeline of a log and the strip of
  // the parts of the file are sections that are only a drawing. `found` is
  // what the Commander found.
  function insightSections(name, size, found) {
    const count = number => number.toLocaleString('en-US');
    const orNone = (number, one, many) => number ? plural(number, one, many) : 'none';
    const sums = found.checksums;
    const sections = [{ title: 'Checksums', facts: [
      ['CRC-32', sums.crc32, 'copy'],
      ['MD5', sums.md5, 'copy'],
      ['SHA-1', sums.sha1, 'copy'],
      ['SHA-256', sums.sha256, 'copy'],
      ['SHA-512', sums.sha512, 'copy'],
    ] }];
    if (size === 0) {
      sections.push({ title: 'What it is', facts: [['Content', 'none: the file is empty, and these are the checksums of no bytes']] });
      return sections;
    }
    const what = [['Begins like', found.kind ? found.kind.what : 'nothing the Commander knows by its first bytes']];
    const fit = found.kind ? nameFitInWords(name, found.kind) : null;
    if (fit) what.push(found.kind.name_fits ? ['Its name', fit] : ['Its name', fit, 'warning']);
    what.push(['Reads as', encodingInWords(found.encoding)]);
    const text = found.text;
    if (text) {
      what.push(['Line endings', lineEndingsInWords(text.line_endings)]);
      what.push(['Ends with', text.ends_with_line_break ? 'a line break' : 'no line break']);
    }
    sections.push({ title: 'What it is', facts: what });
    if (text) {
      sections.push({ title: 'Text', facts: [
        ['Lines', count(text.lines)],
        ['Words', count(text.words)],
        ['Characters', count(text.characters)],
        ['Longest line', plural(text.longest_line, 'character', 'characters')],
        ['Blank lines', text.blank_lines ? count(text.blank_lines) : 'none'],
        ['Space at line ends', text.lines_ending_in_space ? 'on ' + plural(text.lines_ending_in_space, 'line', 'lines') : 'none'],
        ['Indentation', indentationInWords(text)],
        ['Beyond ASCII', orNone(text.beyond_ascii, 'character', 'characters')],
        ['Control characters', orNone(text.control_characters, 'character', 'characters')],
      ] });
    }
    if (found.timeline) sections.push({ title: 'When its lines were written', timeline: found.timeline, facts: [] });
    if (found.strip && found.strip.parts.length) {
      sections.push({ title: 'What is where', strip: found.strip, facts: [] });
    }
    const bytes = found.bytes;
    sections.push({ title: 'Bytes', histogram: bytes.histogram, facts: [
      ['Entropy', entropyInWords(bytes.entropy)],
      ['Different values', bytes.different + ' of 256'],
      ['Zero bytes', countWithShare(bytes.zeros, size)],
      ['Printable', countWithShare(bytes.printable, size)],
    ] });
    if (found.strings) {
      const strings = found.strings;
      sections.push({ title: 'Strings', strings: strings.first, facts: [
        ['Runs', strings.count
          ? plural(strings.count, 'run', 'runs') + ' of 6 or more printable characters' +
            (strings.count > strings.first.length ? '; the first ' + strings.first.length + ' are shown' : '')
          : 'none of 6 or more printable characters'],
      ] });
    }
    return sections;
  }

  // The lines of a text that comes in parts. `so` is what was counted of the
  // parts before: { breaks, open }, the line breaks, and whether there is
  // text after the last of them, which is a line too. `text` is the next
  // part. A text that has not begun is { breaks: 0, open: false }.
  function linesCounted(so, text) {
    if (!text) return so;
    let breaks = so.breaks;
    for (let at = text.indexOf('\n'); at !== -1; at = text.indexOf('\n', at + 1)) breaks++;
    return { breaks, open: !text.endsWith('\n') };
  }

  // How many lines were counted: one for each line break, and one more for
  // text that no line break ends.
  function lineCount(counted) {
    return counted.breaks + (counted.open ? 1 : 0);
  }

  // How far a file is scrolled, from 0 to 1: 0 at its top and 1 at its end.
  // `scrolled` is how far down the view is scrolled, in pixels, and `range`
  // how far it can be. A text that fits in the view cannot be scrolled, and
  // is at its end. The shown text is the first `loaded` of the file's `size`
  // bytes, so with more to come the end of what is shown is not the end.
  function shareScrolled(scrolled, range, loaded, size) {
    if (!size) return 1;
    // A pixel short of the end is the end: browsers round where they scroll.
    const ofShown = range <= 0 || scrolled >= range - 1 ? 1 : Math.max(0, scrolled / range);
    return ofShown * Math.min(1, loaded / size);
  }

  // How far down a list of `count` rows the cursor is, from 0 to 1: 0 on the
  // first row and 1 on the last. The only row of a list is its last.
  function shareOfList(cursor, count) {
    return count < 2 ? 1 : cursor / (count - 1);
  }

  // "38%" for a share from 0 to 1. Only the very end is 100%: a share just
  // under it is 99%, so that 100% says the end of the file or of the list.
  function percentInWords(share) {
    return Math.floor(100 * Math.max(0, Math.min(1, share))) + '%';
  }

  // Whether a page of the wizard is that of an action that is over and did
  // all it was asked to: nothing went wrong, it was not stopped, and no item
  // stayed behind. Such a page has nothing on it but what was done, and any
  // key closes it. A page that says what went wrong or which items stayed
  // is closed with Esc, so that a key pressed in passing does not take it
  // away unread.
  function endedWell(page) {
    const stayed = page.result && page.result.kept ? page.result.kept.length : 0;
    return !!page.finished && !page.failure && stayed === 0;
  }

  // The keys that are pressed with another key and do nothing by themselves.
  const KEYS_PRESSED_WITH_ANOTHER = ['Shift', 'CapsLock', 'Control', 'Alt', 'AltGraph', 'Meta', 'Fn'];

  // Whether a key closes the page of an action that ended well: any key
  // does, but not one that only goes with another, and not one that is held
  // down. The Enter that started an action which was over at once would
  // otherwise close its page before it is read.
  function isKeyThatCloses(event) {
    return !event.repeat && !KEYS_PRESSED_WITH_ANOTHER.includes(event.key);
  }

  // What the page of Extract says once it is over: the archive called `name`,
  // of `bytes`, was unpacked as `to`, a file when the archive held one file
  // (`oneFile`) and a directory otherwise. "Unpacked photos.zip, 52.4 MB. It
  // took 12 s, 4.4 MB per second. What was in it is in photos."
  function extractedInWords(name, to, oneFile, bytes, milliseconds) {
    const where = oneFile ? ' The file in it is ' + to + '.' : ' What was in it is in ' + to + '.';
    return overInWords('Unpacked ' + name, bytes, milliseconds) + where;
  }

  // What the page of Compress says once it is over: the items called `names`
  // were packed into the archive `to`, which has `bytes`. One item is named.
  // "Packed 3 items into Archive.zip, 9.0 MB. It took 0.4 s, 22.5 MB per
  // second."
  function compressedInWords(names, to, bytes, milliseconds) {
    const what = names.length === 1 ? names[0] : plural(names.length, 'item', 'items');
    return overInWords('Packed ' + what + ' into ' + to, bytes, milliseconds);
  }

  // Which of `rows` a browser can download: the files, a link to a file
  // among them. A directory has no bytes of its own to send, and neither has
  // a link that leads nowhere.
  function downloadable(rows) {
    return rows.filter(row => row.kind === 'file' && !row.broken);
  }

  // What the page of a download says it does: the browser saves the files
  // called `names`; `leftOut` is how many of the items were no files.
  function downloadedInWords(names, leftOut) {
    const saves = 'The browser saves ' + (names.length === 1 ? names[0] : plural(names.length, 'file', 'files')) +
      ' in its download folder.';
    if (!leftOut) return saves;
    return saves + ' ' + (leftOut === 1 ? '1 item is no file, and was' : leftOut.toLocaleString('en-US') + ' items are no files, and were') + ' left out.';
  }

  // Which of the files a user chose, called `names`, are sent to a directory
  // whose items are called `taken`: `goes` has their places in `names`, and
  // `kept` those that stay behind, each with the reason. An upload never
  // takes the place of an item, so a file whose name is taken is not sent.
  // The Commander refuses it too; here it is known before a byte is sent.
  function uploadPlan(names, taken) {
    const goes = [], kept = [];
    names.forEach((name, index) => {
      if (taken.includes(name)) kept.push({ name, reason: 'an item of that name is here already' });
      else goes.push(index);
    });
    return { goes, kept };
  }

  // Whether what is dragged over the page is files from outside the browser,
  // by the kinds of thing the drag says it carries. Text that is dragged
  // within the page carries none.
  function carriesFiles(kinds) {
    return Array.from(kinds || []).includes('Files');
  }

  // Which of the things dropped on a panel an upload can send: `files` has
  // the places in `things` of those that are files, and `kept` those that
  // stay behind, each with the reason. Each thing has its `name` and whether
  // it is a `directory`: an upload sends files, one request for each.
  function droppedPlan(things) {
    const files = [], kept = [];
    things.forEach((thing, index) => {
      if (thing.directory) kept.push({ name: thing.name, reason: 'it is a directory, and an upload sends files' });
      else files.push(index);
    });
    return { files, kept };
  }

  // How far an upload or a download is, for the line under its bar. `verb` is
  // 'Uploaded' or 'Downloaded'; `done` and `total` have files (`items`) and
  // bytes; `seconds` is what secondsLeft gave. "Uploaded 12.0 MB of 52.4 MB,
  // 40.4 MB to go · 1 of 3 files · about 20 s left". Files without content
  // are counted in files alone.
  function filesInWords(verb, done, total, seconds) {
    const files = Math.min(done.items, total.items).toLocaleString('en-US') + ' of ' + plural(total.items, 'file', 'files');
    if (!total.bytes) return verb + ' ' + files;
    const bytes = Math.min(done.bytes, total.bytes);
    const parts = [
      verb + ' ' + formatSize(bytes) + ' of ' + formatSize(total.bytes) + ', ' + formatSize(total.bytes - bytes) + ' to go',
      files,
    ];
    if (seconds !== null) parts.push(timeLeftInWords(seconds));
    return parts.join(' \u00b7 ');
  }

  // The milliseconds under which a time is not told, nor a speed worked out
  // from it: the figure would be chance.
  const TOO_SHORT_TO_TIME = 100;

  // How long something took, in words: "no time to speak of", "0.6 s",
  // "1.5 s", "12 s", "1 min 12 s", "2 h 5 min". Under ten seconds the tenths
  // of a second are told, so that the time and a speed beside it agree.
  function tookInWords(milliseconds) {
    if (milliseconds < TOO_SHORT_TO_TIME) return 'no time to speak of';
    if (milliseconds < 9950) return (milliseconds / 1000).toFixed(1) + ' s';
    const seconds = Math.round(milliseconds / 1000);
    if (seconds < 60) return seconds + ' s';
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return minutes + ' min' + (seconds % 60 ? ' ' + (seconds % 60) + ' s' : '');
    const hours = Math.floor(minutes / 60);
    return hours + ' h' + (minutes % 60 ? ' ' + (minutes % 60) + ' min' : '');
  }

  // What a page says once its action is over: `what` went ("Uploaded 2
  // files"), with `bytes` in all, how long that took, and how fast it was.
  // "Uploaded 2 files, 335.5 MB. It took 1 min 12 s, 4.7 MB per second."
  // `bytes` is null for what was not counted in bytes, and then neither a
  // size nor a speed is told. The speed is also left out for what took no
  // time to speak of, and for no bytes at all: the figure would say nothing.
  function overInWords(what, bytes, milliseconds) {
    const size = bytes === null ? '' : ', ' + formatSize(bytes);
    const timed = milliseconds >= TOO_SHORT_TO_TIME && bytes > 0;
    const speed = timed ? ', ' + formatSize(Math.round(bytes / (milliseconds / 1000))) + ' per second' : '';
    return what + size + '. It took ' + tookInWords(milliseconds) + speed + '.';
  }

  // What the page of an upload or a download says once it is over, about the
  // files that went, called `names`. One file is named.
  function sentInWords(verb, names, bytes, milliseconds) {
    const what = names.length === 1 ? names[0] : plural(names.length, 'file', 'files');
    return overInWords(verb + ' ' + what, bytes, milliseconds);
  }

  // What the page of a copy or a move says once it is over, about the items
  // that went, called `names`. One item is named. `bytes` is what was
  // copied, with everything under the items; a move that was a renaming
  // copied nothing, and is told without a size: "Moved 3 items. It took
  // 0.2 s."
  function transferredInWords(moving, names, bytes, milliseconds) {
    const what = names.length === 1 ? names[0] : plural(names.length, 'item', 'items');
    return overInWords((moving ? 'Moved ' : 'Copied ') + what, bytes > 0 ? bytes : null, milliseconds);
  }

  // How far the downloads of `files` are. Each file has its `name`, the
  // `token` its download was given, and the `size` its listing said; `told`
  // is what the Commander said about the downloads with these tokens, one for
  // each the browser has asked for so far.
  //   bytes      sent of the files that are still sent or went whole
  //   total      the size of those files, and of those not asked for yet
  //   whole      the names of the files that went whole
  //   kept       the files whose download broke, each with the reason
  //   notAsked   how many files the browser has not asked for yet
  // A file whose download broke is counted in neither bytes nor total, so
  // the bar is about the others. The Commander's word on a file's size
  // counts for more than the listing's, which may be older.
  function downloadsSoFar(files, told) {
    const so = { bytes: 0, total: 0, whole: [], kept: [], notAsked: 0 };
    files.forEach(file => {
      const download = told.find(one => one.token === file.token);
      if (!download) {
        so.notAsked += 1;
        so.total += file.size;
      } else if (download.state.is === 'broken') {
        so.kept.push({ name: file.name, reason: download.state.error });
      } else if (download.state.is === 'whole') {
        so.whole.push(file.name);
        so.bytes += download.total;
        so.total += download.total;
      } else {
        // Until the Commander has looked at the file, it tells no size.
        const size = download.total || file.size;
        so.bytes += Math.min(download.sent, size);
        so.total += size;
      }
    });
    return so;
  }

  // What a filter can show of the files in a panel's list, as the picker of
  // the filter bar lists it. `shows` is what the picker's button says.
  const FILTER_KINDS = [
    { id: 'all', label: 'All files', shows: 'all files', detail: 'whatever they are' },
    { id: 'images', label: 'Images', shows: 'images', detail: 'png, jpg, gif, svg, heic and other pictures' },
    { id: 'text', label: 'Text', shows: 'text files', detail: 'txt, md, json, csv, source code and other files of text' },
  ];

  // The ways the name typed into the filter bar is looked for in a name.
  const FILTER_MODES = [
    { id: 'fuzzy', label: 'Fuzzy', title: 'The typed letters in their order, with anything between them: abc finds a-b-c' },
    { id: 'prefix', label: 'Prefix', title: 'The name begins with what is typed' },
    { id: 'infix', label: 'Infix', title: 'The name has what is typed somewhere in it' },
    { id: 'suffix', label: 'Suffix', title: 'The name ends with what is typed' },
  ];

  // When a panel filters its list, as the picker in the panel's head has it.
  // `label` is the word after "Filter" on the picker's button.
  const FILTER_USES = [
    { id: 'auto', label: 'auto', does: 'filters as a name is typed in the list' },
    { id: 'off', label: 'off', does: 'turns off name filtering' },
    { id: 'on', label: 'on', does: 'keeps the filter bar over the list' },
  ];

  // `stored` when it is an id of FILTER_USES, and auto when it is not: what
  // the browser kept may be from another version of the page, or nothing.
  function filterUseKept(stored) {
    return FILTER_USES.some(use => use.id === stored) ? stored : 'auto';
  }

  // The name a list is filtered by after `key` is pressed in the list, where
  // `typed` is the name before: a letter, a digit or a sign that is usual
  // in names (isNameKey) is added at its end, and Backspace takes its last
  // character away. null when the key does not change the name: any other
  // key, and Backspace when nothing is typed.
  function nameAfterKey(typed, key) {
    if (isNameKey(key)) return typed + key;
    if (key === 'Backspace' && typed !== '') return Array.from(typed).slice(0, -1).join('');
    return null;
  }

  // The endings of the names of the typical files of text, and the names
  // some of them have without an ending.
  const TEXT_ENDINGS = new RegExp('\\.(' + [
    'txt', 'md', 'markdown', 'rst', 'log', 'json', 'jsonl', 'yaml', 'yml', 'toml', 'xml', 'csv', 'tsv',
    'ini', 'cfg', 'conf', 'env', 'plist', 'html', 'htm', 'css', 'js', 'mjs', 'cjs', 'ts', 'jsx', 'tsx',
    'py', 'rs', 'go', 'rb', 'java', 'kt', 'swift', 'c', 'h', 'cc', 'cpp', 'hpp', 'm', 'cs', 'php', 'pl',
    'lua', 'r', 'sql', 'sh', 'bash', 'zsh', 'fish', 'bat', 'ps1', 'tex', 'srt', 'vtt', 'diff', 'patch', 'lock',
  ].join('|') + ')$', 'i');
  const TEXT_NAMES = /^(readme|license|licence|copying|authors|changelog|makefile|dockerfile|gemfile|rakefile|procfile|\.gitignore|\.gitattributes|\.editorconfig)$/i;

  // Whether a file of this name is one of the typical files of text.
  function isTextName(name) {
    return TEXT_ENDINGS.test(name) || TEXT_NAMES.test(name);
  }

  // Whether `name` has what is `typed` into the filter bar, looked for in the
  // way called `mode` (an id of FILTER_MODES), in either case. Fuzzy takes the
  // typed letters in their order with anything between them, as the pattern
  // a.*b.*c would. Nothing typed is in every name.
  function nameMatches(name, typed, mode) {
    const letters = name.toLowerCase(), wanted = typed.toLowerCase();
    if (mode === 'prefix') return letters.startsWith(wanted);
    if (mode === 'infix') return letters.includes(wanted);
    if (mode === 'suffix') return letters.endsWith(wanted);
    return hasLettersInOrder(name, typed);
  }

  // Whether a `filter` shows a row of a panel's list:
  //   kind   which files it shows, an id of FILTER_KINDS
  //   mode   how the typed name is looked for, an id of FILTER_MODES
  //   text   the name that is typed
  // The row of the directory above is always shown. The typed name is looked
  // for in every other name. A directory is shown whatever the files are kept
  // to, so that the way on stays open; what is neither a file nor a directory
  // is shown only among all files.
  function filterLetsThrough(row, filter) {
    if (row.kind === 'up') return true;
    if (!nameMatches(row.name, filter.text, filter.mode)) return false;
    if (row.kind === 'dir' || filter.kind === 'all') return true;
    if (row.kind !== 'file') return false;
    return filter.kind === 'images' ? mediaKind(row.name) === 'image' : isTextName(row.name);
  }

  // Split the directory's files near the thirds by count. Cut only between
  // different sizes, leaving room for all three groups whenever possible.
  // With two sizes there is no middle group, with one only the smallest.
  function sizeBins(entries) {
    const sizes = entries.filter(row => row.kind === 'file' && Number.isFinite(row.size))
      .map(row => row.size).sort((a, b) => a - b);
    const gaps = [];
    for (let i = 1; i < sizes.length; i++) {
      if (sizes[i] !== sizes[i - 1]) gaps.push(i);
    }
    const count = sizes.length;
    let first = gaps[0] ?? count, last = first;
    if (gaps.length > 1) {
      const nearest = (choices, target) => choices.reduce((best, gap) =>
        Math.abs(gap - target) < Math.abs(best - target) ? gap : best);
      first = nearest(gaps.slice(0, -1), count / 3);
      last = nearest(gaps.filter(gap => gap > first), 2 * count / 3);
    }
    const bin = (start, end) => start === end ? null :
      { min: sizes[start], max: sizes[end - 1], count: end - start };
    return { smallest: bin(0, first), medium: bin(first, last), biggest: bin(last, count) };
  }

  // What a reader typed or pasted into the field of Go to, read as a path.
  // It may come from many places, so a few ways of writing one are taken:
  //   /Users/you/notes      a whole path
  //   ~/notes, ~            a path from the home directory
  //   notes/today           a path from the directory the panel lists
  //   "/Users/you/notes"    quotes around any of them, single or double
  //   file:///Users/you/a%20b   the address a browser has for a file
  // Space around it, as a paste often brings, is left out. The answer says
  // where the path starts `from` ('root', 'home' or 'here') and the `rest`
  // of it, for pathFrom to put together; or `why` it cannot be read, which is
  // '' while nothing is typed.
  function pathTyped(text) {
    let typed = text.trim();
    const quoted = /^(["'])(.*)\1$/.exec(typed);
    if (quoted) typed = quoted[2];
    if (typed === '') return { why: '' };
    if (/^file:/i.test(typed)) {
      const address = /^file:\/\/(?:localhost)?(\/.*)$/i.exec(typed);
      if (!address) return { why: 'An address of a file begins with file:/// and goes on with the path.' };
      try {
        typed = decodeURIComponent(address[1]);
      } catch (e) {
        return { why: 'The address has a % that is not followed by the two digits of a character.' };
      }
    }
    if (typed === '~' || typed.startsWith('~/')) return { from: 'home', rest: typed.slice(2), why: null };
    if (typed.startsWith('/')) return { from: 'root', rest: typed, why: null };
    return { from: 'here', rest: typed, why: null };
  }

  // The path that `rest` leads to from the directory `base`, as the Commander
  // takes one: whole, with one slash between the names and none at the end,
  // and without the names . (this directory) and .. (the one above), which
  // are followed here. Above the root there is only the root.
  function pathFrom(base, rest) {
    const names = [];
    (base + '/' + rest).split('/').forEach(name => {
      if (name === '' || name === '.') return;
      if (name === '..') names.pop();
      else names.push(name);
    });
    return '/' + names.join('/');
  }

  // How long a panel remembers how far the list of a directory was scrolled
  // when it left it: a quarter of an hour, in milliseconds.
  const SCROLL_KEPT_FOR = 15 * 60 * 1000;

  // How far down the list of a directory is scrolled when a panel shows it,
  // in pixels from the top of the list.
  //   left    how the panel left this directory: {scrollTop, at}, the scroll
  //           it had and the time (milliseconds); nothing when it was not
  //           here before
  //   now     the time, in milliseconds
  //   row     the row of the cursor: {top, height}, counted from the top of
  //           the whole list
  //   view    the height of the part of the list that is seen
  // The list is where it was left when that is less than SCROLL_KEPT_FOR ago
  // and the row of the cursor is in sight there, so the way back shows the
  // rows where the eye left them. After longer, or with the cursor out of
  // sight, the row of the cursor is in the middle. The browser keeps a list
  // from being scrolled past its end.
  function scrollOnShowing(left, now, row, view) {
    const recent = !!left && now - left.at < SCROLL_KEPT_FOR;
    const inSight = recent && row.top >= left.scrollTop && row.top + row.height <= left.scrollTop + view;
    if (inSight) return left.scrollTop;
    return Math.max(0, Math.round(row.top + row.height / 2 - view / 2));
  }

  // The key that chooses the wizard's choice number `index`, counted from 0:
  // 1 to 9 for the first nine, and 0 for the tenth, as the keys lie on the
  // keyboard. '' for one beyond those: only a digit is such a key, and a
  // choice without one is reached with the arrows or by typing letters of
  // its name.
  function keyOfChoice(index) {
    return index < 10 ? String((index + 1) % 10) : '';
  }

  // Whether `name` has the letters of `typed` in their order, with whatever
  // else between them, in either case: "eee" is in "Delete", as the pattern
  // e.*e.*e would find it, and not in "Reveal". Nothing typed is in every
  // name.
  function hasLettersInOrder(name, typed) {
    const letters = name.toLowerCase();
    let from = 0;
    for (const letter of typed.toLowerCase()) {
      const at = letters.indexOf(letter, from);
      if (at < 0) return false;
      from = at + letter.length;
    }
    return true;
  }

  // What a host answers when it is asked for the favorites, as the page of
  // Favorites uses it: `favorites`, each a `name` and an absolute `path`, in
  // the host's order, and `settings`, the address on the host where they are
  // edited, or null when it names none. null for an answer that is not a
  // list of favorites; an entry that is not a favorite is left out.
  function favoritesOf(answer) {
    if (!answer || !Array.isArray(answer.favorites)) return null;
    const isText = value => typeof value === 'string' && value.trim() !== '';
    const favorites = answer.favorites
      .filter(one => !!one && isText(one.name) && isText(one.path) && one.path.startsWith('/'))
      .map(one => ({ name: one.name, path: one.path }));
    // Only an address on the host itself is linked to: a path, and not one
    // that begins with two slashes, which names another host.
    const onTheHost = isText(answer.settings) && answer.settings.startsWith('/') && !answer.settings.startsWith('//');
    return { favorites, settings: onTheHost ? answer.settings : null };
  }

  // The places in `favorites` of those the page of Favorites shows while
  // `typed` is typed: all of them for no letters, and else those whose name
  // has the letters in their order.
  function favoritesShown(favorites, typed) {
    return favorites.map((favorite, index) => index).filter(index => hasLettersInOrder(favorites[index].name, typed));
  }

  // Which favorite is chosen after the typed letters changed, when the one at
  // `chosen` was: the first that is shown whose name begins with the letters,
  // so that "do" is Documents though Old downloads has the letters too. When
  // no name begins with them, the choice stays while it is still shown, and
  // else goes to the first that is shown. -1 when none is shown.
  function favoriteAfterTyping(favorites, typed, chosen) {
    const shown = favoritesShown(favorites, typed);
    const begins = index => typed !== '' && favorites[index].name.toLowerCase().startsWith(typed.toLowerCase());
    if (shown.includes(chosen) && begins(chosen)) return chosen;
    const beginning = shown.find(begins);
    if (beginning !== undefined) return beginning;
    if (shown.includes(chosen)) return chosen;
    return shown.length ? shown[0] : -1;
  }

  // Which favorite is chosen after the choice moved `steps` rows among those
  // that are shown, down for a positive number: it stops at the first and at
  // the last. From a favorite that is not shown, it goes to the first.
  function favoriteAfterMoving(favorites, typed, chosen, steps) {
    const shown = favoritesShown(favorites, typed);
    if (shown.length === 0) return -1;
    const at = shown.indexOf(chosen);
    if (at < 0) return shown[0];
    return shown[Math.min(shown.length - 1, Math.max(0, at + steps))];
  }

  // Whether a key types a letter, of any alphabet.
  function isLetterKey(key) {
    return /^\p{L}$/u.test(key);
  }

  // The signs that are usual in the names of files. A list takes them as
  // typed, with the letters and the digits. Space is not among them, since it
  // opens the inspector, nor is ?, the key of the help sheet.
  const NAME_SIGNS = "._-+,@#%&=~!()'";

  // Whether a key types what a name typed in a list is made of: a letter or
  // a digit, of any alphabet, or one of NAME_SIGNS.
  function isNameKey(key) {
    return /^[\p{L}\p{N}]$/u.test(key) || (key.length === 1 && NAME_SIGNS.includes(key));
  }

  // The two rows of Open's page: the item opened with the app the system has
  // for it, and the way on to the apps there are to choose among. `openers`
  // is what the Commander answered about the item's apps; it is null while
  // that is asked, and when the asking failed, which `failure` then says.
  // A row that is not `available` says `why`.
  //   Open         names the app. When the asking failed, or the system keeps
  //                its apps to itself, the row is there without a name.
  //   Open With…   says how many apps there are; where the system has a
  //                window of its own to choose in, that window is opened.
  function openRows(openers, failure) {
    const row = (id, label, detail, why) => ({ id, label, detail, available: !why, why: why || null });
    const asking = !openers && !failure ? 'Asking which apps there are …' : null;
    const usual = openers ? openers.default_app : null;
    const own = !!openers && openers.system_chooser;
    const count = openers ? openers.apps.length : 0;
    const noApp = openers && !usual && !own ? 'No app is set to open it.' : null;
    const noChoice = openers && !own && count === 0 ? 'No app is offered for it.' : null;
    return [
      row('default', 'Open', usual ? usual.name : 'with the app the system has for it', asking || noApp),
      row('with', 'Open With…', own ? 'the system asks which app' : 'choose among ' + plural(count, 'app', 'apps'),
        asking || failure || noChoice),
    ];
  }

  // Which choice a key chooses, counted from 0; -1 for a key that chooses none.
  function choiceOfKey(key) {
    return /^[0-9]$/.test(key) ? (Number(key) + 9) % 10 : -1;
  }

  // What the item of a row is, in words, for the inspector's info: "directory",
  // "special file", and for a symlink what it points at: "symlink to
  // directory", "symlink to something that is missing".
  function kindInWords(row) {
    let what = 'directory';
    if (row.broken) what = 'something that is missing';
    else if (row.kind === 'other') what = specialKindOf(row) ? specialKindOf(row).name : 'special file';
    else if (row.kind === 'file') what = 'file';
    return row.link ? 'symlink to ' + what : what;
  }

  // The kinds of item that are neither a file nor a directory, by the name
  // the Commander has for the kind: what the kind is called, what such an
  // item is, and what reading it would mean. None of them has content that is
  // kept on a disk.
  const SPECIAL_KINDS = {
    character_device: {
      name: 'character device',
      is: 'a name for a device or a service of the system, such as a terminal or /dev/null, and not a file with content on a disk',
      reading: 'Reading it asks the device for bytes. That may never end, may wait for input that never comes, ' +
        'or may take input away from the program it was meant for.',
    },
    block_device: {
      name: 'block device',
      is: 'a name for a whole disk, or a part of one, and not a file with content on a disk',
      reading: 'Reading it gives the disk itself, under its files and directories, which the system lets only an administrator do.',
    },
    pipe: {
      name: 'pipe',
      is: 'what one program writes into it, another program reads out of it, and nothing of it is kept on a disk',
      reading: 'Reading it waits until a program writes, and takes what was written away from the program it was meant for.',
    },
    socket: {
      name: 'socket',
      is: 'a place where programs connect to talk to each other, with no content of its own',
      reading: 'The system does not let it be opened like a file.',
    },
  };

  // The special kind of the item of a row, or null when the Commander did not
  // say which it is.
  function specialKindOf(row) {
    return row.special && Object.hasOwn(SPECIAL_KINDS, row.special) ? SPECIAL_KINDS[row.special] : null;
  }

  // Whether the absolute path of what a symlink points at tells more than
  // the target the link has written: not when the link has that very path.
  const linkPathTellsMore = row => !!row.link_path && row.link_path !== row.link;

  // What the info says about where a symlink leads: the target as the link
  // has it written, which is often a path from the directory the link is in
  // ("../../shared/notes"), and under it the absolute path of what that is,
  // with every link on the way followed. For a symlink that points at nothing
  // the path is where the target would be, and the line says so. The second
  // line is left out when the link has that very path written.
  function linkFacts(row) {
    if (!row.link) return [];
    const facts = [['Links to', row.link]];
    if (linkPathTellsMore(row)) {
      facts.push(['Target path', row.broken ? row.link_path + ' (nothing is there)' : row.link_path]);
    }
    return facts;
  }

  // Why the item of a row has no content to show, for an item that is neither
  // a file nor a directory: the sentence that says so, and the lines under it
  // that say what the item is and what reading it would mean. It is told from
  // what the item is, not found out by trying: the Commander reads the content
  // of files only.
  function whyNoContent(row) {
    if (row.broken) {
      const lines = ['The symlink points at ' + row.link + ', and nothing is there.'];
      if (linkPathTellsMore(row)) lines.push('Its target would be at ' + row.link_path + '.');
      return { heading: 'There is no content to show.', lines };
    }
    const itIs = row.link ? 'The symlink points at ' + row.link + ', which is ' : 'It is ';
    const special = specialKindOf(row);
    const lines = special
      ? [itIs + 'a ' + special.name + ': ' + special.is + '.', special.reading]
      : [itIs + 'neither a file nor a directory, and the Commander cannot tell what it is.'];
    lines.push('The Commander reads the content of files only.');
    return { heading: 'The content of this item cannot be shown.', lines };
  }

  // The times the inspector's info tells about the item of a row, as pairs of
  // what a time is and the time, in seconds since 1970. An item has when it
  // was made and when it was last modified. A symlink has those times of its
  // own, and beside them those of what it points at, which are the times its
  // row carries; one that points at nothing has only its own. A time the
  // Commander did not give is left out.
  function timeFacts(row) {
    const facts = [];
    const add = (what, seconds) => {
      if (seconds !== null && seconds !== undefined) facts.push([what, seconds]);
    };
    if (!row.link) {
      add('Created', row.created);
      add('Modified', row.mtime);
      return facts;
    }
    const ofLink = row.link_times || {};
    add('Symlink created', ofLink.created);
    add('Symlink modified', ofLink.mtime);
    if (!row.broken) {
      add('Target created', row.created);
      add('Target modified', row.mtime);
    }
    return facts;
  }

  // How long ago a time was, in words: "13 hours ago". `seconds` is the time
  // and `now` the time it is told at, both in seconds since 1970. It is told
  // in the largest unit that has passed whole, so 90 minutes is "1 hour ago"
  // and 400 days "1 year ago"; a month counts as a twelfth of a year, and a
  // year as 365 days and a quarter. Less than a minute either way is "just
  // now", and a time that is still to come is told as "in 3 days".
  function timeAgo(seconds, now) {
    const apart = Math.abs(now - seconds);
    const minute = 60, hour = 60 * minute, day = 24 * hour, year = 365.25 * day, month = year / 12;
    if (apart < minute) return 'just now';
    let count;
    if (apart < hour) count = plural(Math.floor(apart / minute), 'minute', 'minutes');
    else if (apart < day) count = plural(Math.floor(apart / hour), 'hour', 'hours');
    else if (apart < month) count = plural(Math.floor(apart / day), 'day', 'days');
    else if (apart < year) count = plural(Math.floor(apart / month), 'month', 'months');
    else count = plural(Math.floor(apart / year), 'year', 'years');
    return seconds > now ? 'in ' + count : count + ' ago';
  }

  // The letters of permission bits as `ls` writes them, in their three
  // groups: ['rwx', 'r-x', 'r-x']. The first three letters are what the owner
  // may do (read, write, execute), the next three the group, the last three
  // everyone else. Set-user-id and set-group-id show as s where the x of the
  // owner or the group would be, and the sticky bit as t where the x of
  // everyone else would be; a capital S or T says that the x under it is not
  // set.
  function permissionLetters(mode) {
    const three = (shift, special, letter) => {
      const bits = (mode >> shift) & 7;
      const executes = (bits & 1) !== 0;
      let last = executes ? 'x' : '-';
      if (mode & special) last = executes ? letter : letter.toUpperCase();
      return (bits & 4 ? 'r' : '-') + (bits & 2 ? 'w' : '-') + last;
    };
    return [three(6, 0o4000, 's'), three(3, 0o2000, 's'), three(0, 0o1000, 't')];
  }

  // Permission bits in words: the letters with a space between the owner's,
  // the group's and everyone else's, and the number beside:
  // "rwx r-x r-x (755)".
  function permissionsInWords(mode) {
    return permissionLetters(mode).join(' ') + ' (' + mode.toString(8).padStart(3, '0') + ')';
  }

  // A user or a group that holds an item: its name with its number beside,
  // "you (501)", or the number alone when the system has no name for it.
  function holderInWords(holder) {
    return holder.name ? holder.name + ' (' + holder.id + ')' : String(holder.id);
  }

  // What the inspector's info tells about who may do what with the item of a
  // row, as pairs of what a line is and its text; the line of the permission
  // letters has 'permissions' as a third, which is how it is drawn, and a
  // line that lists flags, entries or attributes has 'list'. `answer`
  // is what the Commander said about its permissions. An item has its permissions, its
  // owner and its group, and what the system keeps beside those: its flags,
  // the entries of its access control list, and its extended attributes, each
  // with its size. One of these three that has nothing in it says "none", and
  // one the system could not be asked about is left out. The entries and the
  // attributes are one to a line. A symlink has all of it of its own, and
  // beside that those of what it points at, when it points at something.
  // The labels of the info that are written short, with the words they stand for.
  const SHORT_LABELS = { XAttr: 'extended attributes', ACL: 'access control list' };

  // A label of the info written out, for the text that shows when the pointer
  // rests on it: 'XAttr' is 'Extended attributes', 'Symlink ACL' is 'Symlink
  // access control list'. null for a label that is not written short.
  function labelInFull(label) {
    const words = label.split(' ');
    const lastWord = words[words.length - 1];
    if (!Object.hasOwn(SHORT_LABELS, lastWord)) return null;
    words[words.length - 1] = SHORT_LABELS[lastWord];
    const written = words.join(' ');
    return written[0].toUpperCase() + written.slice(1);
  }

  function permissionFacts(row, answer) {
    const linesOf = (before, permissions) => {
      const what = word => before ? before + ' ' + word : word[0].toUpperCase() + word.slice(1);
      const lines = [
        [what('permissions'), permissionsInWords(permissions.mode), 'permissions'],
        [what('owner'), holderInWords(permissions.owner)],
        [what('group'), holderInWords(permissions.group)],
      ];
      const addList = (word, list, between) => {
        if (!list) return;
        lines.push(list.length ? [what(word), list.join(between), 'list'] : [what(word), 'none']);
      };
      addList('flags', permissions.flags, ', ');
      addList('ACL', permissions.access_control, '\n');
      addList('XAttr', permissions.extended_attributes && permissions.extended_attributes.map(attributeInWords), '\n');
      return lines;
    };
    if (!row.link) return linesOf('', answer.item);
    return linesOf('Symlink', answer.item).concat(answer.target ? linesOf('Target', answer.target) : []);
  }

  // An extended attribute: its name with its size beside, "com.apple.macl
  // (72 B)", or the name alone when the size is not known.
  function attributeInWords(attribute) {
    return attribute.name + (attribute.size === null ? '' : ' (' + formatSize(attribute.size) + ')');
  }

  // The warning of the inspector's info about data that an item carries out
  // of sight: its resource fork, and extended attributes that are no usual
  // notes. The Commander says which those are. Each is a name with its size.
  // null when there is none. For a symlink it is about what the link points
  // at too, and says which of the two has it.
  function hiddenDataWarning(row, answer) {
    const found = [];
    const look = (whose, permissions) => {
      ((permissions && permissions.extended_attributes) || []).forEach(attribute => {
        if (attribute.kind === 'ordinary') return;
        found.push({
          name: whose + (attribute.kind === 'resource_fork' ? 'Resource fork' : attribute.name),
          size: attribute.size === null ? 'size not known' : sizeInWords(attribute.size),
        });
      });
    };
    look(row.link ? 'Symlink: ' : '', answer.item);
    if (row.link) look('Target: ', answer.target);
    if (!found.length) return null;
    const what = row.link ? 'symlink' : row.kind === 'dir' || row.kind === 'up' ? 'directory' : 'file';
    return {
      heading: 'Suspicious: this ' + what + (row.link ? ' or its target' : '') + ' carries hidden data',
      found,
      why: 'It is stored beside the content, where no size counts it and no other view shows it. '
        + 'Malware hides code this way. It can also be harmless: old Mac files, custom icons and some programs use it.',
    };
  }

  // Why the Commander may not read a file, in sentences, from the file's
  // permissions and from who the Commander runs as; both are of the answer
  // about the file's permissions.
  //
  // Of the nine permission letters only three count for one reader: the first
  // three for the owner of the file, the middle three for a member of its
  // group who is not the owner, and the last three for everyone else. The
  // first sentence says which the Commander is, the second what those three
  // letters are. When they do allow reading, or the Commander runs as root,
  // whom the letters do not hold back, something else refuses: the second
  // sentence then names the entries of the access control list that deny, or
  // says that it is not the letters.
  function whyNotReadable(permissions, runsAs) {
    const who = holderInWords(runsAs.user);
    const owner = holderInWords(permissions.owner), group = holderInWords(permissions.group);
    const letters = permissionsInWords(permissions.mode);
    let whoItIs, whose, which, whichThree;
    if (runsAs.user.id === permissions.owner.id) {
      whoItIs = 'the owner of the file';
      whose = 'the owner'; which = 'first'; whichThree = 0;
    } else if (runsAs.groups.includes(permissions.group.id)) {
      whoItIs = 'not the owner, ' + owner + ', but a member of the group ' + group;
      whose = 'the group'; which = 'middle'; whichThree = 1;
    } else {
      whoItIs = 'neither the owner, ' + owner + ', nor a member of the group ' + group;
      whose = 'everyone else'; which = 'last'; whichThree = 2;
    }
    const three = permissionLetters(permissions.mode)[whichThree];
    const sentences = ['The Commander runs as ' + who + ': ' + whoItIs + '.'];
    const isRoot = runsAs.user.id === 0;
    if (three[0] !== 'r' && !isRoot) {
      sentences.push('The permissions are ' + letters + ', and ' + whose + ' may not read: the '
        + which + ' three letters, ' + three + ', have no r.');
      return sentences;
    }
    const denying = (permissions.access_control || []).filter(entry => /\bdeny\b/.test(entry));
    const allowed = isRoot
      ? 'The permissions, ' + letters + ', do not hold root back'
      : 'The permissions, ' + letters + ', let ' + whose + ' read';
    sentences.push(allowed + ', so something else refuses: ' + (denying.length
      ? 'the access control list of the file has ' + denying.join('; ') + '.'
      : 'a protection the system keeps for this place, or the permissions of a directory above the file.'));
    return sentences;
  }

  // What an assessment counted, in words: "2 directories, 40 files, 1 other
  // item, 1.2 MB in the files". A kind there is none of is left out. The
  // bytes are those of the files, as the foot of a panel counts them.
  function assessmentInWords(assessment) {
    const parts = [];
    if (assessment.directories) parts.push(plural(assessment.directories, 'directory', 'directories'));
    if (assessment.files) parts.push(plural(assessment.files, 'file', 'files'));
    if (assessment.others) parts.push(plural(assessment.others, 'other item', 'other items'));
    if (!parts.length) parts.push('nothing');
    return parts.join(', ') + ', ' + formatSize(assessment.bytes) + ' in the files';
  }

  // What a measuring that took `seconds` found, in words: "1.2 MB on the
  // disk — 40 items — read in 0.1 s", and after the bytes on the disk what is
  // in the cloud, which takes no room here: ", 7.2 MB in the cloud (10
  // files)". Then the directories that were not read, when there are any:
  // reading one in the cloud would fetch it.
  function measuredInWords(tree, seconds) {
    const parts = [formatSize(tree.bytes) + ' on the disk' + (tree.cloud_files
      ? ', ' + formatSize(tree.cloud_bytes) + ' in the cloud (' + plural(tree.cloud_files, 'file', 'files') + ')' : ''),
      plural(tree.items, 'item', 'items'), 'read in ' + seconds.toFixed(1) + ' s'];
    if (tree.cloud_directories) {
      parts.push(plural(tree.cloud_directories, 'directory', 'directories') + ' in the cloud ' +
        (tree.cloud_directories === 1 ? 'was' : 'were') + ' not read');
    }
    if (tree.unreadable) parts.push(plural(tree.unreadable, 'directory', 'directories') + ' could not be read');
    return parts.join(' — ');
  }

  // ---- tabs ----

  // What the tabs of a panel are called: each after its directory, with the
  // directories above in front as far as it takes to tell two apart that have
  // one name.
  function tabLabels(paths) {
    const names = paths.map(path => path.split('/').filter(name => name !== ''));
    const label = (index, length) => names[index].slice(-length).join('/') || paths[index] || 'home';
    return paths.map((path, index) => {
      let length = 1;
      while (length < names[index].length &&
        paths.some((other, at) => other !== path && label(at, length) === label(index, length))) length++;
      return label(index, length);
    });
  }

  // Which of `count` tabs is shown after the one at `closed` is gone, while
  // the one at `shown` was: the same one, or for the shown one itself the one
  // after it, and the one before when it was the last.
  function shownAfterClosing(shown, closed, count) {
    if (closed < shown) return shown - 1;
    return Math.min(shown, count - 2);
  }

  // The rows of the menu of the tab at `index` of `count`, in the panel on
  // `side` (0 is the left one). What cannot be done is there and off: a panel
  // keeps its only tab.
  function tabMenuRows(index, count, side) {
    const row = (id, label, detail, available) => ({ id, label, detail, available });
    return [
      row('duplicate', 'Duplicate tab', '', true),
      row('left', 'Move left', '', index > 0),
      row('right', 'Move right', '', index < count - 1),
      row('side', 'Move side', side === 0 ? 'to the right panel' : 'to the left panel', count > 1),
      row('close', 'Close', '', count > 1),
    ];
  }

  // The tabs a panel starts with: those of `saved`, what the browser kept of
  // it ({shown, tabs: [{path, sort, sizeBars, thumbnails}]}, or anything), with the tab
  // of the directory `path` shown. When no tab has that directory the shown
  // one gets it; an empty path asks for none.
  function tabsKept(saved, path) {
    const tabs = (saved && Array.isArray(saved.tabs) ? saved.tabs : [])
      .filter(tab => tab && typeof tab.path === 'string' && tab.path !== '')
      .map(tab => ({
        path: tab.path,
        sort: SORT_ORDERS.some(order => order.id === tab.sort) ? tab.sort : 'name',
        sizeBars: tab.sizeBars === true,
        thumbnails: tab.thumbnails === true,
      }));
    if (!tabs.length) return { shown: 0, tabs: [{ path }] };
    let shown = Number.isInteger(saved.shown) && tabs[saved.shown] ? saved.shown : 0;
    if (path && tabs[shown].path !== path) {
      const same = tabs.findIndex(tab => tab.path === path);
      if (same >= 0) shown = same;
      else tabs[shown].path = path;
    }
    return { shown, tabs };
  }

  // ---- comparing the two panels ----

  // By what two files of one name and size are taken to be the same, as the
  // page of Compare offers it and the Commander is asked for it.
  const COMPARE_WAYS = [
    { id: 'date', label: 'Size and date' },
    { id: 'contents', label: 'Contents' },
  ];

  // The groups of a comparison, in the order they are drawn, with what each
  // is called. All but the last are differences.
  const COMPARE_GROUPS = [
    { id: 'only_left', label: 'Only in the left panel' },
    { id: 'only_right', label: 'Only in the right panel' },
    { id: 'newer_left', label: 'Newer in the left panel' },
    { id: 'newer_right', label: 'Newer in the right panel' },
    { id: 'different', label: 'Different, and neither is newer' },
    { id: 'same', label: 'The same' },
  ];

  // The groups of `comparison` that hold anything.
  function groupsFound(comparison) {
    return COMPARE_GROUPS.filter(group => comparison.groups[group.id].items > 0);
  }

  // The group whose differences are listed after `shown` (null for all of
  // them), going `step` (1 or -1) round the groups there are any of.
  function groupAfter(comparison, shown, step) {
    const groups = [null].concat(groupsFound(comparison).map(group => group.id).filter(id => id !== 'same'));
    return groups[(groups.indexOf(shown) + step + groups.length) % groups.length];
  }

  // What a comparison comes to, in a sentence or a few.
  function comparisonInWords(comparison, by) {
    const groups = comparison.groups;
    const differ = COMPARE_GROUPS.filter(group => group.id !== 'same')
      .reduce((sum, group) => sum + groups[group.id].items, 0);
    const said = [];
    if (differ) said.push(plural(differ, 'item differs', 'items differ') + ', and ' + plural(groups.same.items, 'is', 'are') + ' the same.');
    else if (groups.same.items) said.push('No differences: ' + plural(groups.same.items, 'item is', 'items are') + ' the same.');
    else said.push('No differences: there are no items in either.');
    if (by === 'contents' && comparison.by_date_only) {
      said.push(plural(comparison.by_date_only, 'file was', 'files were') + ' judged by size and date, being in the cloud or not readable.');
    }
    if (comparison.left_out) {
      said.push(plural(comparison.left_out, 'directory', 'directories') + ' on another disk or in the cloud ' +
        (comparison.left_out === 1 ? 'was' : 'were') + ' left out.');
    }
    if (comparison.unread) said.push(plural(comparison.unread, 'directory or item', 'directories or items') + ' could not be read.');
    if (comparison.not_listed) {
      said.push('The first ' + plural(comparison.differences.length, 'difference is', 'differences are') + ' listed; there are ' +
        comparison.not_listed.toLocaleString('en-US') + ' more.');
    }
    return said.join(' ');
  }

  // Whether the last comparison is still about what the panels list: the two
  // directories themselves, or the same place below each of them, where the
  // reader is after a difference was shown in the panels.
  function isComparisonOf(last, left, right) {
    const below = (directory, path) => path === directory ? '' : pathBelow(directory, path);
    const [ofLeft, ofRight] = [below(last.left, left), below(last.right, right)];
    return ofLeft === ofRight && !ofLeft.startsWith('/');
  }

  // Two directories in a line, with what tells them apart first, since the
  // end of a long line is cut: "left \u2194 right, in /a/compare".
  function pairInWords({ left, right }) {
    const ours = left.split('/'), theirs = right.split('/');
    let same = 0;
    while (same < Math.min(ours.length, theirs.length) - 1 && ours[same] === theirs[same]) same++;
    if (same < 2) return left + ' \u2194 ' + right;
    return ours.slice(same).join('/') + ' \u2194 ' + theirs.slice(same).join('/') + ', in ' + ours.slice(0, same).join('/');
  }

  // Where a difference is below one of the compared directories: the
  // directory it is in, and its name.
  function placeOfDifference(directory, path) {
    const cut = path.lastIndexOf('/');
    const base = directory.replace(/\/$/, '');
    return { directory: cut < 0 ? directory : base + '/' + path.slice(0, cut), name: path.slice(cut + 1) };
  }

  // What an assessment says about files that are kept in the cloud: such a
  // file has its size and takes no room on this disk, so the items take less
  // here than the files hold. null when no file is in the cloud.
  function cloudInWords(assessment) {
    if (!assessment.in_cloud) return null;
    return plural(assessment.in_cloud, 'file is', 'files are') + ' in the cloud, not on this disk: here the items take ' +
      formatSize(assessment.on_disk) + '.';
  }

  // Whether an assessment lets the delete go on: the counting is done, the
  // directory lets items out, and no item would stay.
  function mayDelete(assessment) {
    return !!assessment && !assessment.closed && assessment.kept.length === 0;
  }

  // What a survey for a copy or a move counted, in words: "2 directories, 40
  // files, 1 link, 1.2 MB". A kind there is none of is left out.
  function surveyInWords(survey) {
    const parts = [];
    if (survey.directories) parts.push(plural(survey.directories, 'directory', 'directories'));
    if (survey.files) parts.push(plural(survey.files, 'file', 'files'));
    if (survey.links) parts.push(plural(survey.links, 'link', 'links'));
    if (!parts.length) parts.push('nothing');
    return parts.join(', ') + ', ' + formatSize(survey.bytes);
  }

  // Whether a survey lets the copy or the move go on: the looking is done,
  // and nothing stands in the way.
  function mayTransfer(survey) {
    return !!survey && survey.refused.length === 0;
  }

  // How many seconds are left of a copying, judged by how fast the last of
  // it went. `samples` are moments of it, oldest first, each with the clock's
  // milliseconds (`at`) and the bytes copied by then; `totalBytes` is what
  // there is to copy in all. null while that cannot be said: before two
  // moments a second apart are known, and while nothing moves.
  function secondsLeft(samples, totalBytes) {
    if (samples.length < 2) return null;
    const first = samples[0], last = samples[samples.length - 1];
    const milliseconds = last.at - first.at, bytes = last.bytes - first.bytes;
    if (milliseconds < 1000 || bytes <= 0) return null;
    const bytesPerSecond = bytes / (milliseconds / 1000);
    return Math.max(0, totalBytes - last.bytes) / bytesPerSecond;
  }

  // "about 40 s left", "about 3 min left", "about 2 h 10 min left". Coarse on
  // purpose: the figure is a guess from the speed of the last seconds.
  function timeLeftInWords(seconds) {
    if (seconds < 5) return 'a few seconds left';
    if (seconds < 55) return 'about ' + Math.ceil(seconds / 5) * 5 + ' s left';
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return 'about ' + minutes + ' min left';
    const hours = Math.floor(minutes / 60), rest = minutes % 60;
    return 'about ' + hours + ' h' + (rest ? ' ' + rest + ' min' : '') + ' left';
  }

  // How far a copy or a move is, in words. `done` and `total` each count
  // items and bytes; `seconds` is what secondsLeft gave. With bytes to copy:
  // "Copied 12.0 MB of 52.4 MB, 40.4 MB to go · 3 of 6 items · about 20 s
  // left". A move that is a renaming copies no bytes, and is counted in items
  // alone: "Moved 2 of 3 items".
  function transferInWords(moving, done, total, seconds) {
    const verb = moving ? 'Moved' : 'Copied';
    const items = Math.min(done.items, total.items).toLocaleString('en-US') + ' of ' + plural(total.items, 'item', 'items');
    if (!total.bytes) return verb + ' ' + items;
    const bytes = Math.min(done.bytes, total.bytes);
    const parts = [
      verb + ' ' + formatSize(bytes) + ' of ' + formatSize(total.bytes) + ', ' + formatSize(total.bytes - bytes) + ' to go',
      items,
    ];
    if (seconds !== null) parts.push(timeLeftInWords(seconds));
    return parts.join(' \u00b7 ');
  }

  // How much of a copy or a move is done, from 0 to 1: by the bytes when
  // there are bytes to copy, by the items when there are none.
  function transferFraction(done, total) {
    const part = total.bytes ? done.bytes / total.bytes : (total.items ? done.items / total.items : 0);
    return Math.max(0, Math.min(1, part));
  }

  // What the foot of a panel says after the paths of the items called
  // `names` were copied. One item is named, since a path would be cut off
  // before its end there.
  function copiedInWords(names) {
    return names.length === 1
      ? 'Copied the path of ' + names[0] + ' to the clipboard.'
      : 'Copied ' + plural(names.length, 'path', 'paths') + ' to the clipboard.';
  }

  // Whether `typed` can be the new name of the item called `current`, in a
  // directory whose items are called `taken`. When it cannot, `why` says so,
  // and is null where nothing needs saying: no name yet, or the one it has.
  // For the name of a copy `current` is '', since the item keeps its own.
  // The Commander has the last word; it also knows names that differ only in
  // their capitals, on a disk that does not tell those apart.
  function renameCheck(current, typed, taken) {
    const no = why => ({ ok: false, why });
    if (typed === '' || typed === current) return no(null);
    if (typed.includes('/')) return no('A name cannot contain a slash.');
    if (typed === '.' || typed === '..') return no(typed + ' is not a name an item can have.');
    if (taken.includes(typed)) return no('There is already an item called ' + typed + ' here.');
    return { ok: true, why: null };
  }

  // The name a copy of the item called `name` is offered: "notes copy.txt",
  // and "notes copy 2.txt" and so on while an item in `taken` has that name,
  // or an unfinished copy (the name with ".partial" added) is in its way.
  function duplicateName(name, isDirectory, taken) {
    return nameWithWord(name, isDirectory, 'copy',
      offered => !taken.includes(offered) && !taken.includes(offered + '.partial'));
  }

  // The name a symlink to the item called `name` is offered: the item's own
  // where no item in `taken` has it, and "notes link.txt", "notes link 2.txt"
  // and so on where one does, as the item itself does beside it.
  function symlinkName(name, isDirectory, taken) {
    const isFree = offered => !taken.includes(offered);
    return isFree(name) ? name : nameWithWord(name, isDirectory, 'link', isFree);
  }

  // The first name that `isFree` lets through, of `name` with `word` before
  // its ending, and then with a number from 2 on after the word.
  function nameWithWord(name, isDirectory, word, isFree) {
    const cut = stemLength(name, isDirectory);
    const stem = name.slice(0, cut), ending = name.slice(cut);
    for (let number = 1; ; number++) {
      const offered = stem + ' ' + word + (number > 1 ? ' ' + number : '') + ending;
      if (isFree(offered)) return offered;
    }
  }

  // How much of a name is selected when the field for a new name opens: a
  // file's name up to its last dot, so that typing keeps the ending, and all
  // of a directory's name. A name whose only dot is its first is one piece.
  function stemLength(name, isDirectory) {
    const dot = name.lastIndexOf('.');
    return isDirectory || dot <= 0 ? name.length : dot;
  }

  // The orders a panel can list its items in. Directories come before the
  // files in each of them, and items that an order does not tell apart are in
  // name order.
  //   by         how the foot of a panel names the order
  //   detail     what the wizard says beside the label
  const SORT_ORDERS = [
    { id: 'name', label: 'Name', by: 'name', detail: 'a to z' },
    { id: 'date', label: 'Date', by: 'date', detail: 'newest first, then by name' },
    { id: 'size', label: 'Size', by: 'size', detail: 'largest first, then by name' },
    { id: 'extension', label: 'Extension', by: 'extension', detail: 'a to z, then by name' },
  ];

  // What a file's name ends with after its last dot, in small letters:
  // "txt" for "Notes.TXT". None ('') for a name without a dot, and for one
  // whose only dot is its first, like ".gitignore".
  function extensionOf(name) {
    return name.slice(stemLength(name, false) + 1).toLowerCase();
  }

  // Compares two numbers so that the larger comes first, and one that is not
  // known (null) comes last.
  function largerFirst(one, other) {
    if (one === other) return 0;
    if (one === null || one === undefined) return 1;
    if (other === null || other === undefined) return -1;
    return other - one;
  }

  // The items of a listing in the order called `order` (an id of SORT_ORDERS).
  // `entries` are as the Commander lists them: directories first, each group
  // in name order. Sorting keeps items that compare equal in the order they
  // had, so that name order is what settles a tie, and what the directories
  // are in where the order is about files only (size, extension).
  function sortEntries(entries, order) {
    const isDirectory = entry => entry.kind === 'dir';
    const compare = {
      name: () => 0,
      date: (one, other) => largerFirst(one.mtime, other.mtime),
      size: (one, other) => isDirectory(one) ? 0 : largerFirst(one.size, other.size),
      extension: (one, other) => {
        if (isDirectory(one)) return 0;
        const a = extensionOf(one.name), b = extensionOf(other.name);
        return a < b ? -1 : a > b ? 1 : 0;
      },
    }[order];
    if (!compare || order === 'name') return entries.slice();
    return entries.slice().sort((one, other) =>
      isDirectory(one) !== isDirectory(other) ? (isDirectory(one) ? -1 : 1) : compare(one, other));
  }

  function plural(n, one, many) { return n.toLocaleString('en-US') + ' ' + (n === 1 ? one : many); }

  // Where a search looks for its text, and how it reads the text, as the page
  // of Search offers them and as the Commander is asked for them. The first of
  // each is what a search starts with.
  const SEARCH_PLACES = [
    { id: 'content', label: 'Inside files' },
    { id: 'names', label: 'Names' },
  ];
  const SEARCH_READINGS = [
    { id: 'exact', label: 'Exact text' },
    { id: 'regex', label: 'Regular expression' },
  ];

  // The choice after the one with `id` in `choices`, and the first after the last.
  function choiceAfter(choices, id) {
    const at = choices.findIndex(choice => choice.id === id);
    return choices[(at + 1) % choices.length].id;
  }

  // A path that was found as the list of finds shows it: from the directory
  // that was searched on, since everything found is under it.
  function pathBelow(directory, path) {
    const above = directory.endsWith('/') ? directory : directory + '/';
    return path.startsWith(above) ? path.slice(above.length) : path;
  }

  // What a search says while it runs: how much it went through, and how much
  // it found. `searched` counts names for a search in names, and files for
  // one inside files.
  function searchingInWords(looksIn, searched, hits) {
    const through = looksIn === 'names'
      ? plural(searched, 'name', 'names') + ' looked at'
      : plural(searched, 'file', 'files') + ' read';
    return 'Searching \u2026 ' + through + ', ' + hits.toLocaleString('en-US') + ' found';
  }

  // What a search says when it is over. `found` is the Commander's last line
  // about it, and `files` how many files the lines that were found are in.
  function searchInWords(looksIn, found, files) {
    const inNames = looksIn === 'names';
    let result = 'Not found.';
    if (found.cut_short) {
      result = 'These are the first ' + found.hits.toLocaleString('en-US') + ' finds; there are more.';
    } else if (found.hits > 0 && inNames) {
      result = 'Found in ' + plural(found.hits, 'name', 'names') + '.';
    } else if (found.hits > 0) {
      result = 'Found on ' + plural(found.hits, 'line', 'lines') + ' of ' + plural(files, 'file', 'files') + '.';
    }
    const through = inNames
      ? 'Looked at ' + plural(found.searched, 'name', 'names')
      : 'Read ' + plural(found.searched, 'file', 'files') + ' of text';
    const unread = found.unread
      ? ' ' + plural(found.unread, 'directory was', 'directories were') + ' not read.' : '';
    return result + ' ' + through + ' with ' + found.engine + '.' + unread;
  }

  // ---- following a file ----

  // How many lines a follow view keeps at least, once it has that many. What
  // came before them is let go, so that a file that is written to all day
  // does not fill the page.
  const FOLLOW_KEEPS = 5000;

  // After how many milliseconds without a step a follow view says that the
  // file does not answer. The steps come five times a second.
  const FOLLOW_SILENT_AFTER = 2000;

  // A follow view is made of pieces, one for each step that brought text,
  // oldest first; `lines` is how many lines each piece holds. Returns how
  // many pieces can be let go from the start so that those left still hold
  // `keeps` lines. The newest piece always stays.
  function piecesToLetGo(lines, keeps) {
    let left = lines.reduce((sum, count) => sum + count, 0);
    let letGo = 0;
    while (letGo < lines.length - 1 && left - lines[letGo] >= keeps) {
      left -= lines[letGo];
      letGo++;
    }
    return letGo;
  }

  // The line a follow view shows where the file called `name` did more than
  // grow; `change` is the one of the step (FollowChange in src/protocol.rs).
  function followChangeInWords(change, name) {
    const words = {
      emptied: name + ' was emptied; this is what it holds now',
      replaced: 'another file is called ' + name + ' now; this is the new one',
      gone: name + ' is gone; what is still written to it is shown',
      back: name + ' is back',
    };
    return words[change] || '';
  }

  // The line a follow view shows where it begins a file at `offset` and not
  // at its start.
  function followSkippedInWords(offset) {
    return 'the ' + formatSize(offset) + ' before this are not shown; raw shows the file from its start';
  }

  // The foot of a follow view of the file called `name`.
  //   size     how many bytes the file holds
  //   atEnd    whether the view is scrolled to its end, where it stays as
  //            lines come
  //   below    how many lines came while it was not
  //   silent   for how many seconds no step has come; 0 while they come
  function followFoot(name, state) {
    if (state.silent) return name + ' has not answered for ' + state.silent + ' s';
    const size = formatSize(state.size) + ' — following';
    if (state.atEnd) return size;
    if (!state.below) return size + '; End goes to the newest line';
    return size + '; ' + state.below + (state.below === 1 ? ' new line' : ' new lines') + ' below, End shows them';
  }

  // ---- editing a file ----

  // How the lines of `text` end: 'lf' when none ends in a carriage return,
  // 'crlf' when every one ends in a carriage return and a line feed, and
  // 'mixed' for anything else.
  function lineEndingOf(text) {
    if (!text.includes('\r')) return 'lf';
    const withoutPairs = text.replace(/\r\n/g, '');
    return withoutPairs.includes('\r') || withoutPairs.includes('\n') ? 'mixed' : 'crlf';
  }

  // `text` as a text field holds it: every line ends in a line feed alone.
  function textForEditing(text) {
    return text.replace(/\r\n?/g, '\n');
  }

  // What is written to the file for `value`, the content of the text field,
  // when the lines of the file ended as `ending` says: a file of CRLF lines
  // gets them back, and every other file gets line feeds.
  function textToSave(value, ending) {
    return ending === 'crlf' ? value.replace(/\n/g, '\r\n') : value;
  }

  // Where in the text field of an edit view the character stands that is at
  // `shownOffset` in the text as raw shows it. `text` is the file's text. Raw
  // shows it without the byte order mark a file may begin with, and the field
  // holds it with one character for every line break (textForEditing).
  function offsetForEditing(text, shownOffset) {
    const mark = text.charCodeAt(0) === 0xFEFF ? 1 : 0;
    const before = text.slice(0, Math.max(0, Math.min(text.length, shownOffset + mark)));
    return textForEditing(before).length;
  }

  // What the key that saves is called where a browser with this user agent
  // runs.
  function saveKeyName(userAgent) {
    return /Mac/.test(userAgent) ? '\u2318S' : 'Ctrl+S';
  }

  // What the help sheet says: three tabs, from the keys that are enough to
  // get around to all of them, and a fourth with the keys the Commander
  // cannot use, and why. A tab has a digit, which is its key in the
  // sheet, a name, and sections; a section has rows, each with the keys as
  // they are printed on them and a sentence on what they do.
  const KEY_HELP = [
    {
      key: '1', name: 'basic',
      about: 'Enough to get around: two panels, each lists a directory.',
      sections: [
        { title: null, rows: [
          { keys: ['Tab'], does: 'Switch to the other panel.' },
          { keys: ['Shift Tab'], does: 'Show the next tab of the panel, and after the last the first. A tab is opened with + over the panel, and closed with ×. A click on the shown tab opens its menu, which also moves it, to the other panel too.' },
          { keys: ['↑', '↓'], does: 'Move the cursor one row up or down.' },
          { keys: ['Enter'], does: 'Open the directory under the cursor, or show the image under it on the full screen.' },
          { keys: ['Shift Backspace'], does: 'Go to the parent directory. The cursor lands on the directory that was left.' },
          { keys: ['a … z', '0 … 9', '. _ -'], does: 'Filter the list by a name: only the items that have what is typed are shown. Letters, digits and the signs that are usual in names are typed. Backspace takes one back, and Esc all of them. This is while the picker Filter in the head of the panel is on auto.' },
          { keys: ['Space'], does: 'Inspect the item under the cursor: the other panel shows what is in it. Space again hides the inspector.' },
        ] },
      ],
    },
    {
      key: '2', name: 'medium',
      about: 'Doing something with items: select them, then choose an action.',
      sections: [
        { title: null, rows: [
          { keys: ['Shift ↑', 'Shift ↓'], does: 'Select the row the cursor leaves. Moving without Shift keeps what is selected.' },
          { keys: ['Shift Space'], does: 'Open the Action wizard on what is selected, or on the item under the cursor when nothing is selected. Shift Space again closes it.' },
        ] },
        { title: 'In the Action wizard', rows: [
          { keys: ['↑', '↓'], does: 'Choose an action: Delete, Copy, Move, Reveal, Rename, Swap, Duplicate, Sort, Reload, Open, New directory, New file, Go to, Search, Download, Upload, Extract, Compress, Favorites, Size bars, Compare, New tab, Close tab, Create symlink, Thumbnails.' },
          { keys: ['1 … 9', '0'], does: 'Choose the action with that digit before its name.' },
          { keys: ['letters'], does: 'Type letters of an action’s name to find it.' },
          { keys: ['fav', 'Enter'], does: 'Favorites: the directories kept as favorites, where this page keeps any. Choose one as an action is chosen, with ↑ ↓, its digit or letters of its name, and Enter lists it in the panel.' },
          { keys: ['sym', 'Enter'], does: 'Create symlink: a link that leads to the item. Tab chooses whether it is put in the other panel or beside the item, and Shift Tab whether it has the full path or a relative one.' },
          { keys: ['comp', 'Enter'], does: 'Compare: how the directories of the two panels differ. ↑ ↓ choose a difference and Enter shows it in both panels, ← → choose which differences are listed, Tab compares by contents instead of size and date, and R compares again.' },
          { keys: ['Enter'], does: 'Go on with the chosen action.' },
          { keys: ['Esc'], does: 'Go back one page, and close the wizard from its first page.' },
        ] },
      ],
    },
    {
      key: '3', name: 'advanced',
      about: 'Every other key.',
      sections: [
        { title: 'Moving', rows: [
          { keys: ['PageUp', 'PageDown'], does: 'Move a page up or down, on a keyboard that has these keys.' },
          { keys: ['Option ↑', 'Option ↓'], does: 'The same, on a Mac.' },
          { keys: ['Alt ↑', 'Alt ↓'], does: 'The same, on Windows and Linux.' },
          { keys: ['Home', 'End'], does: 'Go to the first or the last row.' },
          { keys: ['Cmd ↑', 'Cmd ↓'], does: 'Go to the top or the bottom, on a Mac.' },
          { keys: ['Ctrl ↑', 'Ctrl ↓'], does: 'The same, on Windows and Linux.' },
          { keys: ['Ctrl Home', 'Ctrl End'], does: 'The same, on a keyboard that has Home and End.' },
          { keys: ['Shift'], does: 'With any of the keys above: select the rows on the way.' },
          { keys: ['Shift Enter'], does: 'List the directory under the cursor in the other panel.' },
        ] },
        { title: 'Thumbnails', rows: [
          { keys: ['thumb', 'Enter'], does: 'In the Action wizard: show the list as tiles with small pictures of the images, or as rows again. The button with four squares over the list does the same.' },
          { keys: ['←', '→'], does: 'Among the tiles: go to the one before or after. ↑ and ↓ go a line of tiles up or down.' },
        ] },
        { title: 'An image on the full screen', rows: [
          { keys: ['←', '→'], does: 'Show the image before or after it in the list. The keys that go to the top and the bottom show the first and the last.' },
          { keys: ['Esc'], does: 'Close it, as Enter and Space do. The cursor is then on the image that was seen last.' },
        ] },
        { title: 'Esc', rows: [
          { keys: ['Esc'], does: 'Stop a wait: a directory, a file or an action that takes its time.' },
          { keys: ['Esc'], does: 'In a file panel that waits for nothing: clear the selection.' },
          { keys: ['Esc'], does: 'In an edit: go back to the view. With changes that are not saved, the first Esc says so and the second discards them.' },
          { keys: ['Esc'], does: 'In a list filtered by a typed name, clear the name filter.' },
          { keys: ['Esc'], does: 'In the field of a filter: hide the filter.' },
        ] },
        { title: 'In the inspector', rows: [
          { keys: ['Tab'], does: 'Give the inspector the keyboard. The keys with a digit, which choose how the item is shown, are read only while it has it: in a list a digit is typed into a name.' },
          { keys: ['↑', '↓', '←', '→'], does: 'Scroll, when the inspector has the keyboard. The keys that move a page, and to the top and the bottom, scroll too.' },
          { keys: ['1'], does: 'Info: the facts about the file or the directory.' },
          { keys: ['2', '3'], does: 'Raw, the file as text, and hex, its bytes. For a directory, 2 is the treemap of what takes up the space, and 3 is age: its files by how old and how large they are.' },
          { keys: ['4', '5', '6'], does: 'Markdown, html with its scripts off, and run, the page with its scripts. For a directory, 4 is the calendar of the days its files were last modified on.' },
          { keys: ['7'], does: 'The image, the sound or the video, for a file that is one. Enter shows the image on the full screen.' },
          { keys: ['0'], does: 'Auto: the file as what it is, the way it opens by itself. The picker in the inspector\'s head lists these ways of showing the content, and says which is chosen.' },
          { keys: ['8'], does: 'Follow: the end of the file, and what is added to it as it is written.' },
          { keys: ['9'], does: 'Insight: the file read through, for its checksums, what it really is, and what its text and its bytes are made of. A file of 1 MB or more is read when you ask: with its button, or Enter here.' },
          { keys: ['P'], does: 'Play or pause a sound or a video.' },
          { keys: ['Backspace'], does: 'Zoom out of the treemap.' },
        ] },
        { title: 'Editing a file', rows: [
          { keys: ['E'], does: 'Edit what is shown: the text in raw, the bytes in hex.' },
          { keys: ['Cmd S', 'Ctrl S'], does: 'Save.' },
          { keys: ['Tab'], does: 'In the text: type a tab. In hex: go between the digits and the text beside them.' },
          { keys: ['Backspace'], does: 'In hex: step back one byte and take its change back.' },
          { keys: ['Cmd Z', 'Ctrl Z'], does: 'Take the last change back.' },
        ] },
        { title: 'This sheet', rows: [
          { keys: ['?'], does: 'Show the keybindings, and hide them again.' },
        ] },
      ],
    },
    {
      key: '4', name: 'unavailable',
      about: 'Keys the Commander cannot use, and why: the browser or the system takes them, or a keyboard does not have them.',
      sections: [
        { title: 'Taken by the browser', rows: [
          { keys: ['Cmd ←', 'Cmd →'], does: 'On a Mac: go back and forward in the browser’s history.' },
          { keys: ['Alt ←', 'Alt →'], does: 'On Windows and Linux: the same.' },
          { keys: ['Cmd 1', 'Cmd 2', '…'], does: 'On a Mac: jump to the first tab of the browser, the second, and so on.' },
          { keys: ['Ctrl 1', 'Alt 1', '…'], does: 'On Windows and Linux: the same, with Ctrl or with Alt, whichever the browser has.' },
          { keys: ['Ctrl Tab'], does: 'Goes to the next tab of the browser. Shift Tab is the key for the tabs of a panel.' },
          { keys: ['Cmd T', 'Cmd W'], does: 'On a Mac: open and close a tab of the browser. The tabs of a panel have New tab and Close tab in the Action wizard.' },
          { keys: ['Ctrl T', 'Ctrl W'], does: 'On Windows and Linux: the same.' },
          { keys: ['F3'], does: 'Opens the Find bar in Firefox.' },
          { keys: ['F5'], does: 'Reloads the page.' },
          { keys: ['F7'], does: 'Turns caret browsing on and off in Firefox.' },
          { keys: ['F11'], does: 'Shows the page on the full screen.' },
          { keys: ['F12'], does: 'Opens the developer tools.' },
        ] },
        { title: 'Taken by the system', rows: [
          { keys: ['Ctrl ←', 'Ctrl →'], does: 'macOS: change to the desktop beside this one.' },
          { keys: ['Ctrl ↑', 'Ctrl ↓'], does: 'macOS: Mission Control, and the windows of the app. On Windows and Linux they are free, and go to the top and the bottom.' },
          { keys: ['Cmd Space'], does: 'macOS: opens Spotlight search.' },
          { keys: ['Win', 'Super'], does: 'Windows and the Linux desktops: this key, with any other, is theirs. With an arrow it moves the window.' },
          { keys: ['Ctrl Alt ←', 'Ctrl Alt →'], does: 'Many Linux desktops: change to the workspace beside this one.' },
        ] },
        { title: 'Not on every keyboard', rows: [
          { keys: ['PageUp', 'PageDown', 'Home', 'End'], does: 'Many laptop keyboards have no such keys of their own: there they are Fn with an arrow. They work where a keyboard has them, and nothing needs them. A page: Option ↑ and Option ↓ on a Mac, Alt ↑ and Alt ↓ on Windows and Linux. The top and the bottom: Cmd ↑ and Cmd ↓ on a Mac, Ctrl ↑ and Ctrl ↓ on Windows and Linux.' },
          { keys: ['F1 … F12'], does: 'On many laptops an F-key needs Fn held down, and the browser has several of them, so nothing here depends on one.' },
          { keys: ['[', ']', '{', '}', '\\'], does: 'Where the brackets, the braces, the backslash and other punctuation are depends on the layout of the keyboard. On many European layouts they need Option or AltGr, and some of them a third key as well: the backslash is Shift Option 7 on several Mac layouts. No key of the Commander is one of them.' },
        ] },
      ],
    },
  ];

  // The tab of the help sheet that a key chooses, counted from the tab that
  // is shown: its digit, or an arrow to the one beside it. Null for a key
  // that chooses none.
  function helpTabOfKey(key, shown) {
    const byDigit = KEY_HELP.findIndex(tab => tab.key === key);
    if (byDigit >= 0) return byDigit;
    if (key === 'ArrowLeft') return Math.max(0, shown - 1);
    if (key === 'ArrowRight') return Math.min(KEY_HELP.length - 1, shown + 1);
    return null;
  }

  // Which end a key event goes to, 'top' or 'bottom', or null when it is no
  // such key. With Cmd, ArrowUp and ArrowDown, as in the apps of a Mac. With
  // Ctrl the same two, for Windows and Linux, where the Windows key is the
  // system's (on a Mac the system takes these, so they never come here), and
  // Home and End, where a keyboard has them. Shift may be held with it,
  // which the file panel reads as selecting on the way.
  function endOfKey(event) {
    if (event.altKey) return null;
    const withCommand = !!event.metaKey && !event.ctrlKey;
    const withControl = !!event.ctrlKey && !event.metaKey;
    if (!withCommand && !withControl) return null;
    if (event.key === 'ArrowUp') return 'top';
    if (event.key === 'ArrowDown') return 'bottom';
    if (withControl && event.key === 'Home') return 'top';
    if (withControl && event.key === 'End') return 'bottom';
    return null;
  }

  // Which way a key event moves by a page, 'up' or 'down', or null when it is
  // no such key: PageUp and PageDown, and for a keyboard without them the
  // arrows up and down with Option, which is Alt outside of a Mac. Shift may
  // be held with it, which the file panel reads as selecting on the way.
  function pageOfKey(event) {
    if (event.metaKey || event.ctrlKey) return null;
    if (event.altKey) return { ArrowUp: 'up', ArrowDown: 'down' }[event.key] || null;
    return { PageUp: 'up', PageDown: 'down' }[event.key] || null;
  }

  // Whether a key event is the key that saves: S with Cmd or with Ctrl, and
  // with nothing else.
  function isSaveKey(event) {
    return !!(event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey &&
      typeof event.key === 'string' && event.key.toLowerCase() === 's';
  }

  // The time of day of `date`, to the second: 23:59:07.
  function timeOfDay(date) {
    const two = n => String(n).padStart(2, '0');
    return two(date.getHours()) + ':' + two(date.getMinutes()) + ':' + two(date.getSeconds());
  }

  // The line that says there are unsaved changes, and what to do about them.
  // `inTheText` says that Esc is read from a text field, which must have the
  // keyboard for it.
  function unsavedInWords(saveKey, inTheText) {
    return 'Not saved. ' + saveKey + ' saves; Esc twice ' + (inTheText ? 'in the text ' : '') + 'discards the changes.';
  }

  // What the Commander said about the file at `path`, for a foot, which is
  // short: the file is called by its name alone.
  function withNameForPath(said, path, name) {
    return said.split(path).join(name);
  }

  // The foot of an edit view.
  //   size      how many bytes the file holds on the disk
  //   ending    how its lines end (lineEndingOf)
  //   changed   whether the text differs from what is on the disk
  //   saving    whether a save is on its way
  //   saved     after a save: { at: the time of day, written: how (Written
  //             in src/protocol.rs) }; null before the first
  //   saveKey   what the key that saves is called
  function editFoot(state) {
    if (state.saving) return 'Saving \u2026';
    const keys = state.saveKey + ' saves, Esc leaves';
    if (state.changed) return 'Changed \u2014 ' + keys;
    if (state.saved) {
      const how = state.saved.written === 'in_place' ? 'written into the file itself' : 'written as a new file in its place';
      return 'Saved ' + state.saved.at + ' \u2014 ' + formatSize(state.size) + ', ' + how;
    }
    const ending = { lf: '', crlf: '; its CRLF line endings are kept', mixed: '; its line endings are mixed, and a save makes them all LF' };
    return formatSize(state.size) + ' \u2014 ' + keys + (ending[state.ending] || '');
  }

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = {
      selectRange, hexRows, byteAsCharacter, HEX_ROW_LENGTH, hexColumnOf, textColumnOf, byteAtHexColumn, withNibble,
      runsOfBytes, sameVersion, hexEditFoot, formatSize, mediaKind, imagesOf, stepAmongTiles, thumbnailSize, defaultMode, languagesOn, languageOf, lastLine, resultOf, answerOf,
      SEARCH_PLACES, SEARCH_READINGS, choiceAfter, pathBelow, searchingInWords, searchInWords,
      actionChoices, pathTyped, pathFrom, scrollOnShowing, SCROLL_KEPT_FOR, FILTER_KINDS, FILTER_USES, filterUseKept, nameAfterKey, nameMatches, filterLetsThrough, fileManagerName, assessmentInWords, mayDelete, renameCheck, stemLength, copiedInWords,
      duplicateName, symlinkName, symlinkPlaces, SYMLINK_TARGETS, SORT_ORDERS, extensionOf, sortEntries, sizeBins, rowsInOrder,
      surveyInWords, mayTransfer, secondsLeft, timeLeftInWords, transferInWords, transferFraction,
      downloadable, downloadedInWords, uploadPlan, carriesFiles, droppedPlan, filesInWords, tookInWords, sentInWords, transferredInWords, downloadsSoFar,
      archiveOf, isArchive, extractName, archiveName, archiveNameCheck, unpackingInWords, packingInWords, extractedInWords, compressedInWords, endedWell, isKeyThatCloses, linesCounted, lineCount, shareScrolled, shareOfList, percentInWords, rowsOfHex,
      insightStartsAtOnce, analyzingInWords, countWithShare, encodingInWords, lineEndingsInWords, indentationInWords,
      entropyInWords, endingOfName, nameFitInWords, insightSections,
      keyOfChoice, choiceOfKey, cloudInWords, measuredInWords, openRows, hasLettersInOrder, isLetterKey, isNameKey, NAME_SIGNS,
      favoritesOf, favoritesShown, favoriteAfterTyping, favoriteAfterMoving,
      iconOf, fileModeToKeep, fileModeToShow, dirModeToShow, keptMode, PICKER_MODES, pickerChoice, pickerChoiceInWords,
      FOLLOW_KEEPS, piecesToLetGo, followChangeInWords, followSkippedInWords, followFoot,
      lineEndingOf, textForEditing, textToSave, offsetForEditing, saveKeyName, isSaveKey, endOfKey, pageOfKey, KEY_HELP, helpTabOfKey, timeOfDay, unsavedInWords, withNameForPath, editFoot,
      tabLabels, shownAfterClosing, tabMenuRows, tabsKept,
      COMPARE_GROUPS, groupsFound, groupAfter, comparisonInWords, isComparisonOf, pairInWords, placeOfDifference,
      kindInWords, whyNoContent, linkFacts, timeFacts, timeAgo, permissionLetters, labelInFull, permissionsInWords, holderInWords, permissionFacts, hiddenDataWarning, sizeInWords, whyNotReadable,
    };
    return;
  }

  // ---- the page -----------------------------------------------------------

  // Where the Commander lives: this script's own address up to `/static/`, so
  // the page works under any prefix a host gives it. Read now: the script's
  // address is known only while it first runs.
  const BASE = (() => {
    const script = document.currentScript;
    const path = script ? new URL(script.src, location.href).pathname : '';
    const at = path.lastIndexOf('/static/');
    return at < 0 ? '' : path.slice(0, at);
  })();
  // How long a request goes without an answer before its panel says it waits.
  const WAITING_AFTER = 300;

  const root = document.getElementById('commander');
  if (!root) return;
  // Where the favorites are read from: an address the host puts on the
  // element, as `data-favorites`. null on a page whose host keeps none.
  const FAVORITES_URL = root.dataset.favorites || null;
  // Which languages are colored where the list of them (web/languages.json)
  // says otherwise, as the page's host has them; none on a page whose host
  // says nothing.
  const LANGUAGE_CHOICES = JSON.parse(root.dataset.languages || '{}');
  // The languages that raw text is colored in, once the list has been read.
  let languages = [];
  root.classList.add('cmd-root');
  buildPage(root);

  // The two panels and the key legend: the whole of the page's markup.
  function buildPage(element) {
    const side = name => `
      <section class="cmd-side" id="cmd-${name}" aria-label="${name} panel">
        <div class="cmd-tabbar">
          <div class="cmd-tabs" data-el="tabs" role="tablist" aria-label="Tabs of the ${name} panel"></div>
          <div class="cmd-picker-menu cmd-tab-menu" data-el="tabMenu" role="menu" aria-label="What to do with the tab" hidden></div>
        </div>
        <div class="cmd-view" data-view="files">
          <div class="cmd-filter" data-el="filterBar" hidden>
            <div class="cmd-filter-top">
              <span class="what">Filter</span>
              <span class="cmd-picker">
                <button type="button" class="cmd-picker-button cmd-filter-kind" data-el="filterKindButton" aria-haspopup="true" aria-expanded="false"
                  title="Choose what the filter shows of the files"><span data-el="filterShows"></span><span class="arrow" aria-hidden="true">▾</span></button>
                <span class="cmd-picker-menu no-keys kinds" data-el="filterKindMenu" hidden></span>
              </span>
              <span class="cmd-filter-modes" data-el="filterModes"></span>
              <button type="button" class="hide" data-el="filterHide" title="Hide the name filter (Esc in the field)">Hide filter</button>
            </div>
            <input type="text" data-el="filterField" aria-label="Name to filter by" placeholder="Type letters of a name"
              spellcheck="false" autocomplete="off" autocapitalize="off">
          </div>
          <div class="cmd-filter cmd-filter-top cmd-size-filter" data-el="sizeFilterBar" hidden>
            <span class="what">Size</span>
            <span class="cmd-filter-modes" role="group" aria-label="Filter by size">
              <button type="button" data-bin="all">All</button>
              <button type="button" data-bin="smallest">Smallest <span></span></button>
              <button type="button" data-bin="medium">Medium <span></span></button>
              <button type="button" data-bin="biggest">Biggest <span></span></button>
            </span>
            <button type="button" class="hide" data-el="sizeFilterHide" aria-label="Hide size filter">Hide filter</button>
          </div>
          <div class="cmd-head">
            <span class="cmd-path"><bdi data-el="path"></bdi></span>
            <span class="cmd-picker">
              <button type="button" class="cmd-picker-button cmd-look" data-el="look" aria-pressed="false"
                title="Show thumbnails" aria-label="Show thumbnails"></button>
              <button type="button" class="cmd-picker-button cmd-filter-use" data-el="filterUseButton" aria-haspopup="true" aria-expanded="false"
                title="Filter by name or size"><span class="word">Filter</span><span class="how" data-el="filterUseLabel"></span><span class="arrow" aria-hidden="true">▾</span></button>
              <span class="cmd-picker-menu at-end no-keys" data-el="filterUseMenu" hidden></span>
            </span>
          </div>
          <div class="cmd-list" data-el="list"></div>
          <div class="cmd-foot" data-el="foot"></div>
        </div>
        <div class="cmd-view" data-view="inspector" hidden>
          <div class="cmd-head">
            <span class="cmd-path"><bdi data-el="itemPath"></bdi></span>
            <span class="cmd-modes" data-el="dirModes" hidden>
              <button type="button" data-mode="info" title="Show the facts about the directory (1)"><kbd>1</kbd>info</button>
              <button type="button" data-mode="treemap" title="Measure everything in it, and show what takes up the space (2)"><kbd>2</kbd>treemap</button>
              <button type="button" data-mode="age" title="Measure everything in it, and show its files by how old and how large they are (3)"><kbd>3</kbd>age</button>
              <button type="button" data-mode="calendar" title="Measure everything in it, and show the days its files were last modified on (4)"><kbd>4</kbd>calendar</button>
            </span>
            <span class="cmd-modes" data-el="modes">
              <button type="button" data-mode="info" title="Show the facts about the file: its size, its times, and who may do what with it (1)"><kbd>1</kbd>info</button>
              <span class="cmd-picker">
                <button type="button" class="cmd-picker-button" data-el="pickerButton" aria-haspopup="true" aria-expanded="false"
                  title="Choose how the content of the file is shown"><span data-el="pickerLabel">auto</span><span class="arrow" aria-hidden="true">▾</span></button>
                <span class="cmd-picker-menu" data-el="pickerMenu" hidden>
                  <button type="button" data-mode="auto" title="Show the file as what it is (0)"><kbd>0</kbd><b>auto</b><span data-el="pickerAuto"></span></button>
                  <span class="cmd-picker-line"></span>
                  <button type="button" data-mode="image" title="Show the image (7)" hidden><kbd>7</kbd><b>image</b><span>the image</span></button>
                  <button type="button" data-mode="audio" title="Play the sound (7)" hidden><kbd>7</kbd><b>audio</b><span>the sound, with its player</span></button>
                  <button type="button" data-mode="video" title="Play the video (7)" hidden><kbd>7</kbd><b>video</b><span>the video, with its player</span></button>
                  <button type="button" data-mode="raw" title="Show as text (2)"><kbd>2</kbd><b>raw</b><span>the file as text</span></button>
                  <button type="button" data-mode="hex" title="Show the bytes (3)"><kbd>3</kbd><b>hex</b><span>its bytes</span></button>
                  <button type="button" data-mode="markdown" title="Show as formatted markdown (4)"><kbd>4</kbd><b>markdown</b><span>formatted markdown</span></button>
                  <button type="button" data-mode="html" title="Show as a web page, with its scripts off (5)"><kbd>5</kbd><b>html</b><span>a web page, with its scripts off</span></button>
                  <button type="button" data-mode="run" title="Show as a web page and run its scripts (6). They can use the web, and read the files in the page's folder."><kbd>6</kbd><b>run</b><span>a web page, with its scripts running</span></button>
                  <button type="button" data-mode="follow" title="Show the end of the file, and what is added to it as it is written (8)"><kbd>8</kbd><b>follow</b><span>its end, and what is added to it</span></button>
                  <button type="button" data-mode="insight" title="Read the file through: its checksums, what it really is, and what it is made of (9)"><kbd>9</kbd><b>insight</b><span>its checksums, and what it is made of</span></button>
                </span>
              </span>
              <button type="button" data-mode="edit" title="Change the file and save it: its text in raw, its bytes in hex (E)" disabled><kbd>E</kbd>edit</button>
            </span>
          </div>
          <div class="cmd-body" data-el="body"></div>
          <div class="cmd-foot" data-el="itemFoot"></div>
        </div>
      </section>`;
    element.innerHTML = `
      <div class="cmd-split">${side('left')}${side('right')}</div>
      <div class="cmd-keys">
        <button type="button" class="cmd-keys-help" title="Show what every key does (?)"><kbd>?</kbd>keybindings</button>
      </div>`;
  }

  // Loads a file of the component; true once it is there, false when it
  // cannot be loaded. The page goes on without it.
  function loadScript(name) {
    return new Promise(resolve => {
      const script = document.createElement('script');
      script.src = BASE + '/static/' + name;
      script.addEventListener('load', () => resolve(true));
      script.addEventListener('error', () => resolve(false));
      (document.head || document.documentElement).append(script);
    });
  }

  // Reads the list of languages. Without it every text stays plain.
  async function loadLanguages() {
    try {
      const response = await fetch(BASE + '/static/languages.json');
      if (response.ok) languages = languagesOn(await response.json(), LANGUAGE_CHOICES);
    } catch (error) { /* the list could not be read */ }
  }

  const ICON = p => '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" ' +
    'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + p + '</svg>';
  const ICON_DIR = ICON('<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>');
  const ICON_FILE = ICON('<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6"/>');
  const ICON_UP = ICON('<path d="M12 20V5"/><path d="M6 11l6-6 6 6"/>');
  const ICON_IMAGE = ICON('<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.1-3.1a2 2 0 0 0-2.8 0L6 21"/>');
  const ICON_AUDIO = ICON('<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>');
  const ICON_VIDEO = ICON('<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m10 9 5 3-5 3z"/>');
  const ICON_ARCHIVE = ICON('<path d="M21 8v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8"/><rect x="2" y="3" width="20" height="5" rx="1"/><path d="M10 12h4"/>');
  const ICON_TILES = ICON('<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>');
  // The drawing before a row's name, by what `iconOf` says the row is.
  const ICONS = { up: ICON_UP, dir: ICON_DIR, image: ICON_IMAGE, audio: ICON_AUDIO, video: ICON_VIDEO, archive: ICON_ARCHIVE, file: ICON_FILE };
  const STORE_KEY = 'commander.paths';
  const TABS_KEY = 'commander.tabs';
  const AUTOPLAY_KEY = 'commander.autoplay';
  const SORT_KEY = 'commander.sort';
  const SIZE_BARS_KEY = 'commander.sizeBars';
  const FILTER_USE_KEY = 'commander.filterUse';
  const FILE_MODE_KEY = 'commander.fileInspectionMode';
  const DIR_MODE_KEY = 'commander.dirInspectionMode';

  function makePanel(side) {
    const element = root.querySelector('#cmd-' + side);
    const el = {};
    element.querySelectorAll('[data-el]').forEach(e => { el[e.dataset.el] = e; });
    const panel = {
      root: element, el,
      filesView: element.querySelector('[data-view=files]'),
      inspectorView: element.querySelector('[data-view=inspector]'),
      // The panel's tabs, and which of them is shown. What belongs to the
      // shown one is in the fields below, and its entry in the list is only
      // brought up to date when another is shown (putTabAway).
      tabs: [{ path: '' }],
      shown: 0,
      path: null,
      rows: [],          // what is listed; the first is '..' except at the root
      parent: null,      // the directory above the listed one; null at the root
      listed: [],        // the items as the Commander listed them, in name order
      sort: 'name',      // the order the rows are in, an id of SORT_ORDERS
      filter: null,      // {kind, mode, text} while the filter bar is shown (filterLetsThrough)
      sizeFilter: null,  // null when hidden, 'all' or a key of sizeBins while shown
      sizeBins: null,    // ranges for the whole listing, independent of the name filter
      filterUse: 'auto', // when the list is filtered, an id of FILTER_USES
      filterUseBefore: 'auto', // what filterUse was before it was put on: auto or off
      filterMatch: 'fuzzy',    // the way a typed name is looked for, an id of FILTER_MODES, kept while no bar is shown
      leftAt: new Map(), // how each directory was left: its path -> {scrollTop, at} (scrollOnShowing)
      cursor: 0,
      marks: new Set(),  // names of the selected items
      gesture: null,     // {anchor, base, on} while selecting with Shift
      request: null,     // the open request (an AbortController), at most one
      waiting: false,    // whether the foot says that the request waits
      asked: 0,          // the newest listing asked for; older answers are dropped
      thumbnails: false, // whether the list is drawn as tiles with small pictures
      thumbnailWatch: null, // what tells which of the tiles are in sight
      sizeBars: false,   // whether the rows have bars that say what takes up the space
      sizes: null,       // what was measured for them: {all, of: name -> bytes}
      sizesSaid: '',     // what the foot says about the measuring
      // The measuring holds a request of its own, so that the panel can list
      // another directory meanwhile. It says how far it is in the foot's line.
      measuring: { request: null, waiting: false, asked: 0, place: { inFoot: true, put: () => {} } },
    };
    // The panel waits in its foot.
    panel.place = { inFoot: true, put: box => {
      el.foot.classList.remove('err');
      el.foot.title = '';
      el.foot.replaceChildren(box);
    } };
    return panel;
  }

  // The two panels, the left one first. Swapping them exchanges their places
  // here, so a panel is held by itself, or looked up by its number when it is
  // needed, and never remembered by a number.
  const panels = [makePanel('left'), makePanel('right')];
  // Each panel starts in the order it had when this browser last showed it.
  try {
    const saved = JSON.parse(localStorage.getItem(SORT_KEY));
    panels.forEach((panel, index) => {
      if (SORT_ORDERS.some(order => order.id === saved[index])) panel.sort = saved[index];
    });
  } catch (e) {}
  // And with bars behind its rows when it had them.
  try {
    const saved = JSON.parse(localStorage.getItem(SIZE_BARS_KEY));
    panels.forEach((panel, index) => { panel.sizeBars = saved[index] === true; });
  } catch (e) {}
  // And each filters its list when it did then. A panel whose filter was on
  // starts with the bar over its list.
  try {
    const saved = JSON.parse(localStorage.getItem(FILTER_USE_KEY));
    panels.forEach((panel, index) => {
      panel.filterUse = filterUseKept(saved[index]);
      if (panel.filterUse === 'on') panel.filter = { kind: 'all', mode: panel.filterMatch, text: '' };
    });
  } catch (e) {}
  let active = 0;           // the panel with the keyboard
  let inspectorSide = null; // the panel the inspector covers; null = hidden
  let item = null;          // what the inspector shows
  let itemTimer = null;
  let wantedKey = null;     // a mode key pressed before the item it was for was ready
  let wantedRow = null;     // the row under the cursor when that key was pressed
  // After an edit view was left: { path, top }, the file whose raw text is to
  // be scrolled as far down as the field was, once it is shown. Null otherwise.
  let scrollToCarry = null;
  // The item E was pressed for before it was shown; it is edited once it is.
  let editWantedFor = null;

  // The inspector holds one request too, and waits in its body.
  const inspector = {
    request: null,
    waiting: false,
    asked: 0,
    place: { inFoot: false, put: box => {
      if (inspectorSide === null) return;
      panels[inspectorSide].el.body.replaceChildren(box);
    } },
  };

  const inspecting = () => inspectorSide !== null;
  const other = i => 1 - i;

  // The line that says a request waits, with its Stop button: a line of text
  // for a foot, a box for the inspector's body.
  function waitingBox(inFoot, stopRequest) {
    const box = document.createElement(inFoot ? 'span' : 'div');
    const says = document.createElement(inFoot ? 'span' : 'div');
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = 'Stop';
    // A clicked button must not take the keyboard: Space would press it again.
    button.addEventListener('mousedown', event => event.preventDefault());
    button.addEventListener('click', stopRequest);
    if (inFoot) {
      box.append(button, says);
    } else {
      box.className = 'cmd-scan';
      box.append(says, button);
    }
    return { box, says };
  }

  // Asks the server for `name` (those in POSTED are POSTs, the others GETs) on behalf
  // of `holder`, a panel or the inspector, which holds one request: asking
  // again closes the one before. Returns what the answer says (answerOf); a request
  // that fails or is stopped returns an error line of kind 'other' or
  // 'stopped'. Without an answer after a moment the holder says that it waits,
  // by this page's clock (a request the browser holds back waits as well), at
  // `options.place` or the holder's own place.
  //   options.what     what is waited for, in the waiting line
  //   options.text     seconds -> the waiting line, instead of the usual one
  //   options.after    milliseconds before the waiting line shows
  //   options.onLine   is given each line as it comes
  // What is asked for with a POST: what starts something on the machine the
  // Commander runs on, and what is about the items of a directory. Only
  // `save`, `patch`, `trash`, `rename`, `duplicate`, `create`, `transfer` and `symlink`
  // change the disk. `save` carries the text of a file, and `patch` the bytes
  // that were changed in it. An upload is a POST too, and changes the disk; it
  // carries a file instead of JSON, so it is sent by sendFile.
  const POSTED = ['save', 'patch', 'run', 'reveal', 'openers', 'open', 'assess', 'trash', 'rename', 'duplicate', 'create', 'survey', 'transfer', 'extract', 'compress', 'symlink'];

  async function ask(name, params, holder, options) {
    options = options || {};
    if (holder.request) holder.request.abort();
    const request = holder.request = new AbortController();
    holder.waiting = false;
    const place = options.place || holder.place;
    const started = performance.now();
    const after = options.after === undefined ? WAITING_AFTER : options.after;
    const text = options.text || (seconds => 'Waiting for ' + options.what + ' … ' + seconds + ' s');
    const waiting = waitingBox(place.inFoot, () => request.abort());
    const tick = () => {
      const elapsed = performance.now() - started;
      if (elapsed < after || request.signal.aborted) return;
      waiting.says.textContent = text(Math.floor(elapsed / 1000));
      if (!holder.waiting && holder.request === request) {
        holder.waiting = true;
        place.put(waiting.box);
      }
    };
    const timer = setInterval(tick, 100);
    tick();
    try {
      const posted = POSTED.includes(name);
      const init = posted
        ? { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(params) }
        : { method: 'GET' };
      const address = BASE + '/api/' + name + (posted ? '' : '?' + new URLSearchParams(params));
      const response = await fetch(address, Object.assign(init, { signal: request.signal }));
      const reader = response.body.getReader(), decoder = new TextDecoder();
      let answer = '', handed = 0;
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        answer += decoder.decode(value, { stream: true });
        const end = answer.lastIndexOf('\n');
        if (options.onLine && end > handed) {
          answer.slice(handed, end).split('\n')
            .filter(line => line.trim() !== '')
            .forEach(line => options.onLine(JSON.parse(line)));
          // Only the last line can be the result, so the lines before it are
          // let go: an answer that goes on for hours does not pile up.
          const startOfLast = answer.lastIndexOf('\n', end - 1) + 1;
          answer = answer.slice(startOfLast);
          handed = end + 1 - startOfLast;
        }
      }
      answer += decoder.decode();
      return answerOf(response.status, answer);
    } catch (error) {
      if (request.signal.aborted) return { type: 'error', kind: 'stopped', error: 'Stopped.' };
      return { type: 'error', kind: 'other', error: NO_ANSWER };
    } finally {
      clearInterval(timer);
      waiting.box.remove();
      if (holder.request === request) {
        holder.request = null;
        holder.waiting = false;
      }
    }
  }

  // Closes the request `holder` has open, if any.
  function stop(holder) {
    if (holder.request) holder.request.abort();
  }

  // Sends `file`, one the user chose in the browser, to be written into
  // `directory` under its name, on behalf of `holder`, which holds it as its
  // one request, so that stop(holder) ends it. `onSent` is told how many
  // bytes have gone, as they go. Returns what the answer says, as ask does.
  // The file is the body of the request as it is: the browser reads it from
  // the disk while it sends, so a large file is never held in memory. This is
  // the one request made the older way, because fetch does not say how much
  // of a body it has sent.
  function sendFile(file, directory, holder, onSent) {
    return new Promise(resolve => {
      const request = new XMLHttpRequest();
      const held = holder.request = { abort: () => request.abort() };
      const answered = answer => {
        if (holder.request === held) holder.request = null;
        resolve(answer);
      };
      request.open('POST', BASE + '/api/upload?' + new URLSearchParams({ directory, name: file.name }));
      // Whatever the file is, it is sent as bytes: the Commander takes an
      // upload in this type alone.
      request.setRequestHeader('Content-Type', 'application/octet-stream');
      request.upload.addEventListener('progress', event => onSent(event.loaded));
      request.addEventListener('load', () => answered(answerOf(request.status, request.responseText)));
      request.addEventListener('abort', () => answered({ type: 'error', kind: 'stopped', error: 'Stopped.' }));
      request.addEventListener('error', () => answered({
        type: 'error', kind: 'other',
        error: 'the browser could not read the file, or got ' + NO_ANSWER,
      }));
      request.send(file);
    });
  }

  // Opens the browser's own window for choosing files, and returns the files
  // that were chosen there: none when the window was closed without a choice.
  // A browser opens that window only from a key or a click of the user, so
  // this is called straight from one. A browser that does not say when the
  // window is closed without a choice never answers then, which whoever waits
  // must be able to live with.
  function chooseFiles() {
    return new Promise(resolve => {
      const picker = document.createElement('input');
      picker.type = 'file';
      picker.multiple = true;
      picker.hidden = true;
      const chosen = files => { picker.remove(); resolve(files); };
      picker.addEventListener('change', () => chosen(Array.from(picker.files)));
      picker.addEventListener('cancel', () => chosen([]));
      // Some browsers open the window only for a field that is on the page.
      document.body.append(picker);
      picker.click();
    });
  }

  // A token for a download, of this page's own making: 32 hex digits that
  // no other download has. The Commander counts what it sends of a download
  // under its token, which is how the page learns how far the browser is.
  function downloadToken() {
    const bytes = crypto.getRandomValues(new Uint8Array(16));
    return Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('');
  }

  // Has the browser save the file at `path` as a download called `name`: a
  // link to its bytes, marked as one to save, is clicked for it. The page
  // stays as it is. The download is followed under `token`.
  function saveThroughBrowser(path, name, token) {
    const link = document.createElement('a');
    link.href = fileUrl(path) + '?download=' + token;
    link.download = name;
    link.hidden = true;
    document.body.append(link);
    link.click();
    link.remove();
  }

  // The last name of a path, for a waiting line.
  function nameOf(path) {
    return path.replace(/\/+$/, '').split('/').pop() || path || 'the home directory';
  }

  function joinPath(dir, name) { return dir.replace(/\/$/, '') + '/' + name; }

  function formatTime(seconds) {
    if (seconds === null || seconds === undefined) return '';
    const d = new Date(seconds * 1000), p = n => String(n).padStart(2, '0');
    return d.getFullYear() + '-' + p(d.getMonth() + 1) + '-' + p(d.getDate()) +
      ' ' + p(d.getHours()) + ':' + p(d.getMinutes());
  }

  // ---- clipboard ----------------------------------------------------------

  // Copies `text` through a selection, and says whether the browser did it:
  // 'ok', 'blocked' (it said so, and nothing was copied), or 'unavailable'
  // (this way cannot be gone here). That the browser says it copied is no
  // proof: an extension that guards the clipboard answers the same and copies
  // nothing. The browser's own `copy` event is the proof, so this waits for
  // it.
  function copyThroughSelection(text) {
    if (!document.execCommand) return 'unavailable';
    const holder = document.createElement('textarea');
    holder.value = text;
    holder.readOnly = true;
    holder.style.position = 'fixed';
    holder.style.opacity = '0';
    root.append(holder);
    const hadKeyboard = document.activeElement;
    holder.select();
    let copied = false;
    const witness = () => { copied = true; };
    document.addEventListener('copy', witness, true);
    let claimed = false;
    try { claimed = document.execCommand('copy'); } catch (error) { claimed = false; }
    document.removeEventListener('copy', witness, true);
    holder.remove();
    if (hadKeyboard && hadKeyboard.focus) hadKeyboard.focus();
    if (claimed && copied) return 'ok';
    return claimed ? 'blocked' : 'unavailable';
  }

  // Puts `text` on the clipboard; true when it is there. The way whose
  // outcome the browser confirms is gone first. The clipboard's own call says
  // the same whether it wrote or was kept from it, so it is used only where
  // the first way cannot be gone; a copy that was blocked is not tried again
  // another way, and is said to have failed.
  async function copyToClipboard(text) {
    const through = copyThroughSelection(text);
    if (through !== 'unavailable') return through === 'ok';
    if (!navigator.clipboard || !navigator.clipboard.writeText) return false;
    try { await navigator.clipboard.writeText(text); return true; } catch (error) { return false; }
  }

  // ---- panels -------------------------------------------------------------

  // Show a directory. On failure the panel stays where it was and says why.
  // Returns the answer, or null when a newer one was asked for.
  async function openDir(p, path, cursorName) {
    const d = await listFor(p, path);
    if (d && d.type !== 'error') showListing(p, d, cursorName);
    return d;
  }

  // Asks for the listing of a directory on behalf of a panel, whose foot says
  // why when there is none. Returns the answer, or null when the panel asked
  // for another one meanwhile.
  async function listFor(p, path) {
    const ticket = ++p.asked;
    const d = await ask('list', { path }, p, { what: nameOf(path) });
    if (ticket !== p.asked) return null;
    if (d.type === 'error') {
      if (d.kind === 'stopped') showFoot(p, null, d.error);
      else showFoot(p, d.error);
    }
    return d;
  }

  // Puts the listing `d`, which the Commander answered with, in a panel: its
  // rows in the panel's order, nothing selected, and the cursor on the item
  // called `cursorName`, or on the first row when there is no such item. With
  // `keepSizes` what was measured for the bars of the rows is not measured
  // anew.
  function showListing(p, d, cursorName, keepSizes) {
    rememberScroll(p);
    // A name typed in the list was for the directory it was typed in.
    if (p.filterUse === 'auto' && p.filter && d.path !== p.path) {
      p.filter = null;
      renderFilterBar(p);
    }
    // The sizes are of the directory that was listed; read again, the list
    // keeps them until they are measured anew.
    if (d.path !== p.path) p.sizes = null;
    p.path = d.path;
    p.parent = d.parent;
    // Whether the Commander may not change the directory. Only a plain no
    // counts: an answer that was not given holds nothing back.
    p.locked = d.writable === false;
    p.listed = d.entries.map(e => Object.assign(e, { path: joinPath(d.path, e.name) }));
    renderSizeFilter(p, true);
    p.rows = rowsInOrder(p);
    p.marks = new Set();
    p.gesture = null;
    p.cursor = Math.max(0, p.rows.findIndex(r => r.name === cursorName));
    renderRows(p);
    scrollAsLeft(p);
    if (!keepSizes || !p.sizes) measureSizes(p);
    renderTabs(p);
    rememberPaths();
    if (p === panels[active]) inspectCurrent();
  }

  // Notes how far the list of a panel is scrolled, and when, before the panel
  // shows another directory, and forgets the directories that were left too
  // long ago to count. A list that is not on the page, because the inspector
  // covers it, has no scroll to note.
  function rememberScroll(p) {
    if (p.path === null || p.filesView.hidden) return;
    const now = Date.now();
    p.leftAt.forEach((left, path) => { if (now - left.at >= SCROLL_KEPT_FOR) p.leftAt.delete(path); });
    p.leftAt.set(p.path, { scrollTop: p.el.list.scrollTop, at: now });
  }

  // Scrolls the list of a panel that has just been drawn: to where the
  // directory was left a short while ago, and else so that the row of the
  // cursor is in the middle (scrollOnShowing).
  function scrollAsLeft(p) {
    const row = p.el.list.children[p.cursor];
    if (!row || p.filesView.hidden) return;
    p.el.list.scrollTop = scrollOnShowing(p.leftAt.get(p.path), Date.now(),
      { top: row.offsetTop, height: row.offsetHeight }, p.el.list.clientHeight);
  }
  // The rows of a panel: '..' first, except at the root, then what is listed,
  // in the panel's order.
  function rowsInOrder(p) {
    let shown = p.filter ? p.listed.filter(entry => filterLetsThrough(entry, p.filter)) : p.listed;
    if (p.sizeFilter && p.sizeFilter !== 'all') {
      const bin = p.sizeBins[p.sizeFilter];
      shown = shown.filter(row => bin && row.kind === 'file' && Number.isFinite(row.size) &&
        row.size >= bin.min && row.size <= bin.max);
    }
    return (p.parent === null ? [] : [{ name: '..', kind: 'up', path: p.parent }])
      .concat(sortEntries(shown, p.sort));
  }

  // ---- filter -------------------------------------------------------------

  // Measure once when the bar opens or the listing changes. Typing in the
  // name field and changing bins both leave the ranges alone.
  function renderSizeFilter(p, newListing) {
    p.el.sizeFilterBar.hidden = !p.sizeFilter;
    p.el.sizeFilterToggle.classList.toggle('on', !!p.sizeFilter);
    p.el.sizeFilterToggle.setAttribute('aria-expanded', String(!!p.sizeFilter));
    if (!p.sizeFilter) { p.sizeBins = null; return; }
    if (newListing || !p.sizeBins) p.sizeBins = sizeBins(p.listed);
    p.el.sizeFilterBar.querySelectorAll('[data-bin]').forEach(button => {
      const id = button.dataset.bin;
      const selected = id === p.sizeFilter;
      button.classList.toggle('on', selected);
      button.setAttribute('aria-pressed', String(selected));
      if (id === 'all') return;
      const bin = p.sizeBins[id];
      button.disabled = !bin;
      button.querySelector('span').textContent = '(' + (bin ? bin.count : 0) + ')';
      button.title = !bin ? 'No files in this group' : bin.min === bin.max
        ? sizeInWords(bin.min) : sizeInWords(bin.min) + ' – ' + sizeInWords(bin.max);
    });
  }

  function setSizeFilter(p, choice) {
    const previous = p.sizeFilter;
    p.sizeFilter = choice;
    renderSizeFilter(p);
    if ((previous || 'all') !== (choice || 'all')) applyFilter(p);
    else if (!previous) p.el.list.children[p.cursor]?.scrollIntoView({ block: 'nearest' });
  }

  // The filter bar of a panel, as its filter is: hidden without one; with
  // one, what it shows of the files, the way of looking that is on, and the
  // typed name in the field.
  function renderFilterBar(p) {
    const filter = p.filter;
    p.el.filterBar.hidden = !filter;
    if (!filter) return;
    p.el.filterShows.textContent = FILTER_KINDS.find(kind => kind.id === filter.kind).shows;
    p.el.filterKindMenu.querySelectorAll('button').forEach(row => {
      row.classList.toggle('on', row.dataset.kind === filter.kind);
    });
    p.el.filterModes.querySelectorAll('button').forEach(button => {
      button.classList.toggle('on', button.dataset.match === filter.mode);
    });
    if (p.el.filterField.value !== filter.text) p.el.filterField.value = filter.text;
  }

  // Lists a panel's rows again after its filter changed. The cursor stays on
  // the item it is on while that is shown, and else goes to the first item
  // that is. What is selected stays selected only where it is still shown,
  // so that an action never takes an item that cannot be seen.
  function applyFilter(p) {
    const under = p.rows[p.cursor];
    p.rows = rowsInOrder(p);
    const names = new Set(p.rows.map(row => row.name));
    p.marks = new Set([...p.marks].filter(name => names.has(name)));
    p.gesture = null;
    const same = p.rows.findIndex(row => under && under.kind !== 'up' && row.name === under.name);
    const firstItem = p.rows.findIndex(row => row.kind !== 'up');
    p.cursor = Math.max(0, same >= 0 ? same : firstItem);
    renderRows(p);
    inspectCurrent();
  }

  // Keeps the files of a panel's filter to `kind` (an id of FILTER_KINDS),
  // which the picker of its bar chooses. Directories stay in the list
  // whatever is chosen. The kind is the bar's: a bar that goes, as the one of
  // a filter on auto does when the typed name is taken back, comes again
  // showing all files.
  function setFilterKind(p, kind) {
    if (!p.filter) return;
    p.filter.kind = kind;
    renderFilterBar(p);
    applyFilter(p);
  }

  // Takes the name filter bar of a panel away. A
  // filter that was on is as it was before it was put on, auto or off.
  function hideFilter(p) {
    p.filter = null;
    setFilterUse(p, p.filterUse === 'on' ? p.filterUseBefore : p.filterUse);
  }

  // ---- when a panel filters its list ----

  // The picker stands at the right of a panel's head. It is one button,
  // which says when the panel filters its list, and a menu under it with a
  // row for each of FILTER_USES:
  //
  //   auto  A letter typed in the list filters it: the bar comes when the
  //         first is typed and goes when the last is taken back.
  //   off   Typing does nothing. The word on the button is struck out.
  //   on    The bar stays over the list, with nothing typed too. The button
  //         is lit.

  // Says on the picker of a panel when its list is filtered, and puts the
  // mark before that row of the menu.
  function showFilterUse(p) {
    const button = p.el.filterUseButton;
    button.classList.toggle('on', p.filterUse === 'on');
    button.classList.toggle('off', p.filterUse === 'off');
    p.el.filterUseLabel.textContent = p.filterUse === 'auto' ? 'auto' : '';
    button.setAttribute('aria-label', 'Filter: ' + p.filterUse);
    p.el.filterUseMenu.querySelectorAll('[data-use]').forEach(row => {
      row.classList.toggle('on', row.dataset.use === p.filterUse);
    });
  }

  function chooseFilter(p, row) {
    if (row === p.el.sizeFilterToggle) setSizeFilter(p, p.sizeFilter ? null : 'all');
    else setFilterUse(p, row.dataset.use);
  }

  // Has a panel filter its list as `use` says (an id of FILTER_USES), which
  // the browser keeps for the next visit. Put on, the bar is shown and its
  // field gets the keyboard. Taken off, the bar and what it filtered by are
  // gone. On auto a bar stays only while it has a name typed into it. While
  // it is on, the filter is the panel's and not the directory's: it stays as
  // it is, with the typed name, in every directory the panel goes to, until
  // it is hidden.
  function setFilterUse(p, use) {
    if (use === 'on' && p.filterUse !== 'on') p.filterUseBefore = p.filterUse;
    p.filterUse = use;
    try { localStorage.setItem(FILTER_USE_KEY, JSON.stringify(panels.map(panel => panel.filterUse))); } catch (e) {}
    if (use === 'on' && !p.filter) p.filter = { kind: 'all', mode: p.filterMatch, text: '' };
    if (use === 'off' || (use === 'auto' && p.filter && p.filter.text === '')) p.filter = null;
    showFilterUse(p);
    renderFilterBar(p);
    applyFilter(p);
    if (use === 'on') p.el.filterField.focus();
    else if (!p.filter) p.el.filterField.blur();
  }

  // A key that types a name was pressed in the list of a panel whose filter
  // is on auto (nameAfterKey): the list is filtered by the name as it is
  // now. The keyboard stays in the list, so the arrows and Enter go on from
  // what the typed name left.
  function typeInList(p, key) {
    const typed = nameAfterKey(p.filter ? p.filter.text : '', key);
    if (typed === '') { hideFilter(p); return; }
    if (p.filter) p.filter.text = typed;
    else p.filter = { kind: 'all', mode: p.filterMatch, text: typed };
    renderFilterBar(p);
    applyFilter(p);
  }

  // Whether a key that is pressed in the list of panel `p` types a name
  // there: a letter, a digit, a sign of names or Backspace, while the panel's
  // filter is on auto.
  // Shift + Backspace is the key of the parent directory.
  function typesInList(event, p) {
    if (p.filterUse !== 'auto' || (event.key === 'Backspace' && event.shiftKey)) return false;
    return nameAfterKey(p.filter ? p.filter.text : '', event.key) !== null;
  }

  // The menu over a list that is open, in whichever panel: the one of a tab,
  // the one of when the list is filtered, or the one of what the filter shows
  // of the files. With it comes what choosing a row of it does. null when
  // none is open.
  function openListMenu() {
    for (const p of panels) {
      if (!p.el.tabMenu.hidden) return { menu: p.el.tabMenu, choose: row => chooseForTab(p, row.dataset.does) };
      if (!p.el.filterUseMenu.hidden) return { menu: p.el.filterUseMenu, choose: row => chooseFilter(p, row) };
      if (!p.el.filterKindMenu.hidden) return { menu: p.el.filterKindMenu, choose: row => setFilterKind(p, row.dataset.kind) };
    }
    return null;
  }

  // Opens a `menu` of the filter under its `button`, with its cursor on the
  // row that is chosen.
  function openFilterPicker(button, menu) {
    closePicker();
    menu.hidden = false;
    button.setAttribute('aria-expanded', 'true');
    pointAtPickerRow(menu, menu.querySelector('button.on'));
  }

  // The keys the field of a filter bar does not take as typing. The field is
  // the row over the list: \u2193 and Enter give the keyboard to the list, as
  // \u2191 on the list's first row gives it to the field. Esc hides the filter,
  // Tab goes to the other panel, Shift + Tab to the next tab, and Shift +
  // Space opens the wizard, as they do in the list, and Shift + Enter lists the directory under the cursor
  // in the other panel, as it does there. Every other key is typed: Space is
  // a space of a name here, and does not open the inspector. Returns whether
  // the key was used.
  function filterKey(event, p) {
    if (event.key === 'Escape') hideFilter(p);
    else if (event.key === 'Enter' && event.shiftKey) enterDirInOther(p);
    else if (event.key === 'ArrowDown' || event.key === 'Enter') p.el.filterField.blur();
    else if (event.key === 'Tab' && event.shiftKey) { if (!event.repeat) { p.el.filterField.blur(); showNextTab(); } }
    else if (event.key === 'Tab') setActive(other(active));
    else if (event.key === ' ' && event.shiftKey) { if (!event.repeat) openWizard(); }
    else return false;
    return true;
  }

  // Puts the rows of a panel in the order called `order`. The cursor stays on
  // the item it is on, and the selection is kept.
  function sortPanel(p, order) {
    const under = p.rows[p.cursor];
    p.sort = order;
    p.rows = rowsInOrder(p);
    p.cursor = Math.max(0, p.rows.findIndex(row => under && row.name === under.name));
    p.gesture = null;
    renderRows(p);
    rememberSort();
  }

  // Lists a panel's directory again, for what another program added, removed
  // or changed there. The cursor stays on the item it was on, and that item
  // stays where it was on the screen, so the list does not jump when rows
  // above it came or went. When the item is gone, the cursor is on the row
  // where it was, and the list stays scrolled as far as it was. What was
  // selected stays selected, except the items that are gone. When the
  // directory cannot be listed, the panel stays as it is and its foot says
  // why. With `keepSizes` what was measured, for its size bars and for the
  // drawings of a directory, is kept as it is.
  async function reloadPanel(p, keepSizes) {
    if (p.path === null) return;
    if (!keepSizes) measured = null;
    const answer = await listFor(p, p.path);
    if (!answer || answer.type === 'error') return;
    // Only now: the cursor may have moved while the directory was read.
    const list = p.el.list;
    const cursor = p.cursor;
    const under = p.rows[cursor];
    const marks = p.marks;
    const scrolledTo = list.scrollTop;
    // How far below the top of what is shown the cursor's row is.
    const rowBelowTop = list.children[cursor] ? list.children[cursor].offsetTop - scrolledTo : 0;
    showListing(p, answer, under ? under.name : null, keepSizes);
    const stillThere = !!under && p.rows.some(row => row.name === under.name);
    if (!stillThere) p.cursor = Math.max(0, Math.min(cursor, p.rows.length - 1));
    p.marks = new Set(p.rows.filter(row => row.kind !== 'up' && marks.has(row.name)).map(row => row.name));
    renderState(p);
    // After renderState, which brings the cursor's row into view: the list
    // may have been scrolled away from the cursor, and stays there. The
    // browser keeps the figure within what the list's new length allows.
    list.scrollTop = stillThere && list.children[p.cursor]
      ? list.children[p.cursor].offsetTop - rowBelowTop
      : scrolledTo;
    inspectCurrent(true);
  }

  // Each panel's order is kept in this browser's storage, left panel first.
  function rememberSort() {
    try { localStorage.setItem(SORT_KEY, JSON.stringify(panels.map(p => p.sort))); } catch (e) {}
    rememberTabs();
  }

  // Shows a path in the head of a view: the directories it goes through in
  // grey, and its last name, which is what the view shows, in full weight.
  // The text of the element stays the path as it is.
  function showPath(element, path) {
    const cut = path.lastIndexOf('/') + 1;
    const leaf = path.slice(cut);
    // The root has no last name: it is shown whole.
    element.replaceChildren(span('parents', leaf ? path.slice(0, cut) : ''), span('leaf', leaf || path));
    element.parentElement.title = path;
  }

  function span(cls, text) {
    const s = document.createElement('span');
    s.className = cls;
    s.textContent = text;
    return s;
  }

  function renderRows(p) {
    showPath(p.el.path, p.path);
    const list = document.createDocumentFragment();
    p.rows.forEach((r, i) => {
      const row = document.createElement('div');
      row.className = 'cmd-row' + (r.kind === 'dir' || r.kind === 'up' ? ' dir' : '') + (r.broken ? ' broken' : '');
      row.dataset.index = i;
      const what = iconOf(r);
      const ico = span('ico ' + what, '');
      ico.innerHTML = ICONS[what];
      const name = span('name', r.name);
      name.title = r.name;
      if (r.link) {
        name.append(span('link', ' → ' + r.link));
        name.title = r.name + (r.broken ? ' → (missing) ' : ' → ') + r.link;
        // Under it, where that is: the absolute path of the target.
        if (linkPathTellsMore(r)) name.title += '\n' + r.link_path;
      }
      row.append(ico, name, span('size', formatSize(r.size)), span('time', formatTime(r.mtime)));
      list.append(row);
    });
    p.el.list.replaceChildren(list);
    p.el.list.classList.toggle('tiles', p.thumbnails);
    p.el.look.classList.toggle('on', p.thumbnails);
    p.el.look.setAttribute('aria-pressed', String(p.thumbnails));
    showSizes(p);
    showThumbnails(p);
    p.el.list.scrollTop = 0;
    renderState(p);   // scrolls to the cursor
  }

  // The cursor, the selection and the line under the list.
  function renderState(p) {
    const els = p.el.list.children;
    for (let i = 0; i < els.length; i++) {
      els[i].classList.toggle('cursor', i === p.cursor);
      els[i].classList.toggle('marked', p.marks.has(p.rows[i].name));
    }
    if (els[p.cursor]) els[p.cursor].scrollIntoView({ block: 'nearest' });
    showFoot(p, null, stateInWords(p));
  }

  // What the line under a list says while nothing is the matter.
  function stateInWords(p) {
    const items = p.rows.filter(r => r.kind !== 'up');
    const marked = items.filter(r => p.marks.has(r.name));
    // An order other than by name is named at the end of the line.
    const order = SORT_ORDERS.find(one => one.id === p.sort);
    // What the filter keeps from showing is counted at the end.
    const hidden = p.listed.length - items.length;
    return (marked.length ? 'Selected: ' : '') + summaryOf(marked.length ? marked : items) +
      (order && order.id !== 'name' ? ' \u00b7 sorted by ' + order.by : '') +
      (hidden > 0 ? ' \u00b7 ' + plural(hidden, 'item', 'items') + ' hidden by the filter' : '') +
      (p.sizeBars && p.sizesSaid ? ' \u00b7 ' + p.sizesSaid : '');
  }

  // ---- size bars ----

  // Draws behind each row of a panel how much of the directory it takes up,
  // and gives the directories their size, as far as that was measured.
  function showSizes(p) {
    const sizes = p.sizeBars ? p.sizes : null;
    [...p.el.list.children].forEach((element, index) => {
      const row = p.rows[index];
      const bytes = sizes && row.kind !== 'up' ? sizes.of.get(row.name) : undefined;
      const share = bytes && sizes.all ? bytes / sizes.all : 0;
      element.classList.toggle('sized', share > 0);
      element.style.setProperty('--share', 100 * share + '%');
      if (row.kind === 'dir') element.querySelector('.size').textContent = bytes === undefined ? '' : formatSize(bytes);
    });
  }

  // Says in the foot how the measuring goes, unless the foot says that the
  // panel waits or what went wrong.
  function saySizes(p, words) {
    p.sizesSaid = words;
    if (!p.waiting && p.path !== null && !p.el.foot.classList.contains('err')) showFoot(p, null, stateInWords(p));
  }

  // Measures the directory a panel lists, for the bars of its rows. It is
  // given up when the panel lists another directory, with Esc, and when the
  // bars are taken away.
  async function measureSizes(p) {
    stop(p.measuring);
    if (!p.sizeBars || p.path === null) return;
    const ticket = ++p.measuring.asked, path = p.path;
    saySizes(p, 'measuring \u2026');
    const answer = await ask('sizes', { path }, p.measuring, {
      after: Infinity,
      onLine: line => {
        if (line.type === 'progress' && ticket === p.measuring.asked) {
          saySizes(p, 'measuring \u2026 ' + plural(line.items, 'item', 'items'));
        }
      },
    });
    if (ticket !== p.measuring.asked || p.path !== path || !p.sizeBars) return;
    if (answer.type === 'sizes') {
      p.sizes = { all: answer.bytes, of: new Map(answer.items.map(item => [item.name, item.bytes])) };
      showSizes(p);
      saySizes(p, formatSize(answer.bytes) + ' on the disk');
    } else {
      saySizes(p, answer.kind === 'stopped' ? 'measuring stopped' : 'not measured');
    }
  }

  // Puts bars behind the rows of a panel, or takes them away.
  function toggleSizeBars(p) {
    p.sizeBars = !p.sizeBars;
    p.sizes = null;
    p.sizesSaid = '';
    rememberSizeBars();
    showSizes(p);
    renderState(p);
    measureSizes(p);
  }

  // ---- thumbnails ----
  //
  // The rows of a list drawn as tiles, each with its picture over its name.
  // A tile is the same element as a row, at the same place in the list, so
  // the cursor, the selection and the filter are what they are with rows. The
  // small pictures are made here: the browser loads an image and draws it at
  // the size of a tile.

  // The longest side of a small picture, in pixels: twice that of a tile's
  // place for it, for a screen that has two pixels to one of the page.
  const THUMBNAIL_SIDE = 256;
  // How many are made at once, and how many are kept.
  const THUMBNAILS_AT_ONCE = 3;
  const THUMBNAILS_KEPT = 2000;
  // The longest wait for an image, in milliseconds, and the largest file that
  // is read for one, in bytes.
  const THUMBNAIL_LONGEST = 20 * 1000;
  const THUMBNAIL_LARGEST = 64 * 1024 * 1024;

  // The small pictures that were made, as addresses the page can show, oldest
  // first; the tiles that are in sight and wait for theirs, as { row, place };
  // and how many are being made.
  const thumbnails = { made: new Map(), wanted: [], making: 0 };

  // By what a picture is known: a file that was changed gets another.
  const thumbnailKey = row => row.mtime + ' ' + row.size + ' ' + row.path;

  function putThumbnail(place, address) {
    const picture = document.createElement('img');
    picture.alt = '';
    picture.draggable = false;
    picture.src = address;
    place.replaceChildren(picture);
    place.classList.add('pictured');
  }

  // Gives the tiles of a panel their pictures: at once those that were made
  // before, and the others when they come into sight.
  function showThumbnails(p) {
    if (p.thumbnailWatch) p.thumbnailWatch.disconnect();
    p.thumbnailWatch = null;
    if (!p.thumbnails) return;
    const jobs = new Map();
    const watch = p.thumbnailWatch = new IntersectionObserver(seen => {
      seen.forEach(({ target, isIntersecting }) => {
        const job = jobs.get(target);
        thumbnails.wanted = thumbnails.wanted.filter(one => one !== job);
        if (isIntersecting && !job.place.classList.contains('pictured')) thumbnails.wanted.push(job);
      });
      makeThumbnails();
    }, { root: p.el.list, rootMargin: '200px 0px' });
    const images = new Set(imagesOf(p.rows));
    [...p.el.list.children].forEach((tile, index) => {
      const row = p.rows[index];
      if (!images.has(row) || row.size > THUMBNAIL_LARGEST) return;
      const place = tile.querySelector('.ico'), made = thumbnails.made.get(thumbnailKey(row));
      if (made) { putThumbnail(place, made); return; }
      jobs.set(tile, { row, place });
      watch.observe(tile);
    });
  }

  // Makes the pictures that are waited for, a few at a time, and none while
  // the viewer is open: it has the disk for itself.
  function makeThumbnails() {
    while (!viewer && thumbnails.making < THUMBNAILS_AT_ONCE && thumbnails.wanted.length) {
      const { row, place } = thumbnails.wanted.shift();
      // The list was drawn anew.
      if (!place.isConnected) continue;
      const key = thumbnailKey(row);
      thumbnails.making++;
      Promise.resolve(thumbnails.made.get(key) || makeThumbnail(row)).then(address => {
        keepThumbnail(key, address);
        putThumbnail(place, address);
      }, () => { /* the tile keeps its drawing */ }).then(() => {
        thumbnails.making--;
        makeThumbnails();
      });
    }
  }

  function keepThumbnail(key, address) {
    thumbnails.made.set(key, address);
    if (thumbnails.made.size <= THUMBNAILS_KEPT) return;
    const [oldest, itsAddress] = thumbnails.made.entries().next().value;
    thumbnails.made.delete(oldest);
    if (itsAddress.startsWith('blob:')) URL.revokeObjectURL(itsAddress);
  }

  // The address of a small picture of the image `row`. Fails when the browser
  // cannot show the image, and when it takes too long.
  async function makeThumbnail(row) {
    const image = new Image();
    image.src = fileUrl(row.path);
    let timer = null;
    try {
      // Decoded beside the page, so that drawing it does not hold the page up.
      await Promise.race([image.decode(), new Promise((_, giveUp) => {
        timer = setTimeout(() => giveUp(new Error('the image did not come')), THUMBNAIL_LONGEST);
      })]);
    } catch (error) {
      image.src = '';   // stops the loading
      throw error;
    } finally {
      clearTimeout(timer);
    }
    // An SVG file that says no measures is drawn by the browser at any size.
    if (!image.naturalWidth || !image.naturalHeight) return fileUrl(row.path);
    const canvas = document.createElement('canvas');
    Object.assign(canvas, thumbnailSize(image.naturalWidth, image.naturalHeight, THUMBNAIL_SIDE));
    const drawing = canvas.getContext('2d');
    drawing.imageSmoothingQuality = 'high';
    drawing.drawImage(image, 0, 0, canvas.width, canvas.height);
    const blob = await new Promise(resolve => canvas.toBlob(resolve, 'image/webp', 0.85));
    if (!blob) throw new Error('the picture could not be made');
    return URL.createObjectURL(blob);
  }

  // Draws the list of a panel as tiles, or as rows again.
  function toggleThumbnails(p) {
    if (p.path === null) return;
    p.thumbnails = !p.thumbnails;
    renderRows(p);
    rememberTabs();
  }

  // How many tiles stand in a line of the list.
  function tilesInLine(p) {
    return getComputedStyle(p.el.list).gridTemplateColumns.split(' ').length;
  }

  // ---- the viewer ----
  //
  // One image on the full screen, and the way to the images beside it in the
  // list. Where the browser refuses the full screen it fills the window.

  // The viewer while it is open:
  //   p        the panel whose images it goes through
  //   images   their rows, in the order of the list
  //   at       which of them is seen
  //   held     the images that are loaded: path -> <img>, of the one that is
  //            seen and those beside it
  //   full     whether the browser has given it the full screen
  let viewer = null;
  // How long the words and the buttons stay when nothing is touched, in
  // milliseconds.
  const VIEWER_IDLE = 2500;

  // Opens the image `row` of a panel. Returns whether it is one.
  function openViewer(p, row) {
    const images = imagesOf(p.rows), at = images.findIndex(one => one.path === (row && row.path));
    if (at < 0 || viewer) return at >= 0;
    const box = document.createElement('div');
    box.className = 'cmd-viewer';
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-label', 'Image');
    const stage = span('stage', ''), says = span('says', '');
    says.setAttribute('aria-live', 'polite');
    const button = (name, sign, title, does) => {
      const one = document.createElement('button');
      one.type = 'button';
      one.className = name;
      one.textContent = sign;
      one.title = title;
      one.setAttribute('aria-label', title);
      one.addEventListener('click', does);
      return one;
    };
    const before = button('before', '\u2039', 'The image before (\u2190)', () => showInViewer(viewer.at - 1));
    const after = button('after', '\u203a', 'The image after (\u2192)', () => showInViewer(viewer.at + 1));
    box.append(stage, before, after, button('close', '\u00d7', 'Close (Esc)', closeViewer), says);
    // A click must not take the keyboard, nor reach the panels.
    box.addEventListener('mousedown', event => { event.preventDefault(); event.stopPropagation(); });
    box.addEventListener('mousemove', wakeViewer);
    root.append(box);
    viewer = { p, images, at, held: new Map(), full: false, idle: null, box, stage, says, before, after };
    if (box.requestFullscreen) box.requestFullscreen().catch(() => {});
    showInViewer(at);
    return true;
  }

  // The full screen is left with a key of the browser's too, which this page
  // is not told of: the viewer goes with it.
  document.addEventListener('fullscreenchange', () => {
    if (!viewer) return;
    if (document.fullscreenElement === viewer.box) viewer.full = true;
    else if (viewer.full) closeViewer();
  });

  // Shows the image `to` of the viewer's, when there is one, and loads those
  // beside it.
  function showInViewer(to) {
    const { images, stage, held } = viewer;
    wakeViewer();
    if (!images[to]) return;
    viewer.at = to;
    const near = [to, to + 1, to - 1].filter(index => images[index]).map(index => images[index]);
    // The others are let go, and one that is still loading is stopped.
    held.forEach((image, path) => {
      if (near.some(row => row.path === path)) return;
      held.delete(path);
      image.src = '';
    });
    near.forEach(row => { if (!held.has(row.path)) held.set(row.path, imageForViewer(row)); });
    const image = held.get(images[to].path);
    stage.replaceChildren(image.dataset.failed ? viewerFailure(images[to]) : image);
    viewer.before.disabled = to === 0;
    viewer.after.disabled = to === images.length - 1;
    sayInViewer();
  }

  function imageForViewer(row) {
    const image = document.createElement('img');
    image.alt = row.name;
    image.draggable = false;
    const isSeen = () => viewer && viewer.held.get(row.path) === image && viewer.images[viewer.at] === row;
    image.addEventListener('load', () => { if (isSeen()) sayInViewer(); });
    image.addEventListener('error', () => {
      image.dataset.failed = 'yes';
      if (isSeen()) viewer.stage.replaceChildren(viewerFailure(row));
    });
    image.src = fileUrl(row.path);
    return image;
  }

  const viewerFailure = row => note('This browser cannot show ' + row.name + '.');

  // The words under the image: its name, its place among the others, its
  // measures once it has come, and the size of its file.
  function sayInViewer() {
    const { images, at, held, says } = viewer, row = images[at], image = held.get(row.path);
    says.replaceChildren(span('name', row.name), span('', [
      (at + 1) + ' of ' + images.length,
      image.naturalWidth ? image.naturalWidth + ' \u00d7 ' + image.naturalHeight : '',
      formatSize(row.size),
    ].filter(Boolean).join(' \u00b7 ')));
  }

  // Shows the words, the buttons and the pointer, and takes them away again
  // after a while.
  function wakeViewer() {
    clearTimeout(viewer.idle);
    const { box } = viewer;
    box.classList.remove('idle');
    viewer.idle = setTimeout(() => box.classList.add('idle'), VIEWER_IDLE);
  }

  // Closes the viewer, with the panel's cursor on the image that was seen last.
  function closeViewer() {
    const { p, images, at, held, box, idle } = viewer;
    viewer = null;
    clearTimeout(idle);
    held.forEach(image => { image.src = ''; });
    if (document.fullscreenElement === box) document.exitFullscreen().catch(() => {});
    box.remove();
    const index = p.rows.findIndex(row => row.path === images[at].path);
    if (index >= 0 && index !== p.cursor) moveCursor(p, index, false);
    makeThumbnails();
  }

  // A key pressed while the viewer is open. Returns whether it was used:
  // every key is, so that nothing happens behind the image, but for the keys
  // with a modifier and the function keys, which are the browser's.
  function viewerKey(e) {
    const end = endOfPanelKey(e);
    if (!end && (e.metaKey || e.ctrlKey || e.altKey || e.isComposing || /^F\d+$/.test(e.key))) return false;
    if (end) showInViewer(end === 'top' ? 0 : viewer.images.length - 1);
    else if (e.key === 'ArrowLeft') showInViewer(viewer.at - 1);
    else if (e.key === 'ArrowRight') showInViewer(viewer.at + 1);
    else if (['Escape', 'Enter', ' '].includes(e.key)) { if (!e.repeat) closeViewer(); }
    return true;
  }

  function rememberSizeBars() {
    try { localStorage.setItem(SIZE_BARS_KEY, JSON.stringify(panels.map(p => p.sizeBars))); } catch (e) {}
    rememberTabs();
  }

  // What these rows are, in a line: "2 directories, 1 file, 6.1 kB in the files".
  function summaryOf(rows) {
    const directories = rows.filter(row => row.kind === 'dir').length;
    const bytes = rows.reduce((sum, row) => sum + (row.size || 0), 0);
    return plural(directories, 'directory', 'directories') + ', ' +
      plural(rows.length - directories, 'file', 'files') +
      (bytes ? ', ' + formatSize(bytes) + ' in the files' : '');
  }

  // The line under the list. While the panel waits, the foot is the waiting
  // line, and it stays until the answer comes. At its right it says how far
  // down the list the cursor is; an error has the whole line.
  function showFoot(p, error, text) {
    if (p.waiting) return;
    p.el.foot.classList.toggle('err', !!error);
    p.el.foot.textContent = error || text;
    p.el.foot.title = error || '';
    if (error || !p.rows.length) return;
    // Before the text, so that it keeps its place when the text is too long.
    const place = span('cmd-foot-place', percentInWords(shareOfList(p.cursor, p.rows.length)));
    place.title = 'How far down the list the cursor is: 0% on the first row, 100% on the last';
    p.el.foot.prepend(place);
  }

  // Moves the cursor of a panel to the row `to`, or to the end of the list
  // that lies that way. `select` says whether that selects, as with Shift:
  //   false      it does not, and what is selected stays
  //   'passed'   the rows the cursor leaves are selected, not the one it comes
  //              to: Shift with an arrow key takes one row at a press. At an
  //              end of the list, where the cursor cannot leave its row, that
  //              row is taken, so the last row can be selected too.
  //   'through'  the row it comes to is selected as well: a Shift-click, and
  //              Shift with Home or End
  // A range that starts on a selected row deselects.
  function moveCursor(p, to, select) {
    if (!p.rows.length) return;
    const wanted = to;
    to = Math.max(0, Math.min(p.rows.length - 1, to));
    const moved = to !== p.cursor;
    if (select) {
      if (!p.gesture) {
        p.gesture = { anchor: p.cursor, base: p.marks, on: !p.marks.has(p.rows[p.cursor].name) };
      }
      const g = p.gesture;
      const names = p.rows.map(r => r.kind === 'up' ? null : r.name);
      const through = select === 'through' || wanted !== to;
      p.marks = selectRange(g.base, names, g.anchor, to, g.on, through);
    } else {
      p.gesture = null;
    }
    p.cursor = to;
    renderState(p);
    if (moved) inspectCurrent();
  }

  function enterDir(p) {
    const r = p.rows[p.cursor];
    if (!r || openViewer(p, r)) return;
    if (r.kind === 'up') goUp(p);
    else if (r.kind === 'dir') openDir(p, r.path);
  }

  // Lists the directory under the cursor of a panel in the other panel:
  // Shift + Enter. On the row of the directory above, that is the parent.
  // The keyboard and the cursor stay where they are, so one directory after
  // another can be put beside the list they are in. An inspector in the other
  // panel is hidden first, since the panel it covers is the one that lists.
  // A file has no directory to list, and nothing happens.
  function enterDirInOther(p) {
    const row = p.rows[p.cursor];
    if (!row || (row.kind !== 'dir' && row.kind !== 'up')) return;
    if (keptByUnsavedEdit()) return;
    if (inspecting()) toggleInspector();
    openDir(panels[other(panels.indexOf(p))], row.path);
  }

  // The parent directory, with the cursor on the directory just left.
  function goUp(p) {
    const up = p.rows[0];
    if (up && up.kind === 'up') openDir(p, up.path, p.path.split('/').pop());
  }

  function setActive(i) {
    active = i;
    panels.forEach((p, n) => {
      p.root.classList.toggle('active', n === i);
      // The field of a filter bar has the keyboard only in the panel that has it.
      if (n !== i && document.activeElement === p.el.filterField) p.el.filterField.blur();
    });
  }

  // Puts each panel on the side its place in `panels` says. The elements stay
  // where they are in the page and are only shown in another order, because
  // an element that is moved starts a running page again and stops a sound.
  function placePanels() {
    panels.forEach((panel, index) => {
      panel.root.style.order = index;
      panel.root.classList.toggle('at-right', index === 1);
    });
  }

  // Exchanges the two panels: each shows on the other side what it showed,
  // with its cursor and its selection, and the inspector and the keyboard go
  // along with the panel that has them. Nothing is listed again.
  function swapPanels() {
    panels.reverse();
    active = other(active);
    if (inspecting()) inspectorSide = other(inspectorSide);
    placePanels();
    rememberPaths();
    rememberSort();
    rememberSizeBars();
  }

  // Both directories are in the URL, so a reload or a copied link returns to
  // them, and in this browser's storage for a visit without any in the URL.
  function rememberPaths() {
    if (panels.some(p => p.path === null)) return;
    try { localStorage.setItem(STORE_KEY, JSON.stringify(panels.map(p => p.path))); } catch (e) {}
    rememberTabs();
  }

  // ---- tabs ---------------------------------------------------------------

  // The tabs of both panels are kept in this browser's storage, for the next
  // visit, and with the page in the browser's history, where a reload finds
  // the tabs of this very window: another window may have written its own to
  // the storage since. Of a tab only what a new visit can use is kept.
  //
  // This is where the URL is written too. Showing another tab changes several
  // things that are remembered, one after the other, and a browser refuses a
  // page that writes to its history too often, so it is written once, after
  // all of them.
  let remembering = false;
  function rememberTabs() {
    if (remembering) return;
    remembering = true;
    queueMicrotask(() => { remembering = false; writeTabs(); });
  }

  function writeTabs() {
    if (panels.some(p => p.path === null)) return;
    const q = new URLSearchParams({ left: panels[0].path, right: panels[1].path });
    const address = location.pathname + '?' + q.toString().replace(/%2F/g, '/');
    const kept = panels.map(p => ({
      shown: p.shown,
      tabs: p.tabs.map((tab, index) => {
        const { path, sort, sizeBars, thumbnails } = index === p.shown ? p : tab;
        return { path, sort, sizeBars, thumbnails };
      }),
    }));
    try { history.replaceState({ commanderTabs: kept }, '', address); } catch (e) {}
    try { localStorage.setItem(TABS_KEY, JSON.stringify(kept)); } catch (e) {}
  }

  // The tabs both panels had, as rememberTabs kept them, or null.
  function tabsRemembered() {
    if (history.state && Array.isArray(history.state.commanderTabs)) return history.state.commanderTabs;
    try {
      const saved = JSON.parse(localStorage.getItem(TABS_KEY));
      return Array.isArray(saved) ? saved : null;
    } catch (e) { return null; }
  }

  // Draws the strip of tabs over a panel. The strip is there with one tab
  // too, so that nothing moves when a second is opened. The style sheet hides
  // it while the inspector covers the panel.
  function renderTabs(p) {
    const paths = p.tabs.map((tab, index) => index === p.shown && p.path !== null ? p.path : tab.path);
    const several = p.tabs.length > 1;
    p.el.tabs.replaceChildren(...tabLabels(paths).map((label, index) => {
      const tab = document.createElement('div');
      tab.className = 'cmd-tab' + (index === p.shown ? ' on' : '');
      tab.dataset.tab = index;
      tab.setAttribute('role', 'tab');
      tab.setAttribute('aria-selected', String(index === p.shown));
      tab.setAttribute('aria-haspopup', 'menu');
      tab.title = paths[index] || 'the home directory';
      tab.append(span('label', label));
      if (several) {
        const close = document.createElement('button');
        close.type = 'button';
        close.className = 'close';
        close.textContent = '\u00d7';
        close.title = 'Close the tab ' + label;
        close.setAttribute('aria-label', close.title);
        tab.append(close);
      }
      return tab;
    }));
    const add = document.createElement('button');
    add.type = 'button';
    add.className = 'add';
    add.textContent = '+';
    add.title = 'New tab, with this directory';
    add.setAttribute('aria-label', add.title);
    p.el.tabs.append(add);
    const shown = p.el.tabs.children[p.shown];
    if (several && shown) shown.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  // Notes in the list of tabs what the shown tab is like, before another is
  // shown. A panel that could list nothing has nothing to note.
  function putTabAway(p) {
    if (p.path === null) return;
    rememberScroll(p);
    const under = p.rows[p.cursor];
    p.tabs[p.shown] = {
      path: p.path, parent: p.parent, locked: p.locked, listed: p.listed,
      cursorName: under ? under.name : null, marks: p.marks, filter: p.filter, sizeFilter: p.sizeFilter,
      leftAt: p.leftAt, sort: p.sort, sizeBars: p.sizeBars, sizes: p.sizes, sizesSaid: p.sizesSaid,
      thumbnails: p.thumbnails,
    };
  }

  // Shows the tab of a panel that `p.shown` says: at once as it was left, and
  // then its directory is read again, for what other programs did there
  // meanwhile. A tab of an earlier visit has not been listed, and has the row
  // of the directory above until it is, so there is a way out of one whose
  // directory is gone.
  function takeTab(p) {
    const tab = p.tabs[p.shown];
    // What the tab before was waiting for is not for this one.
    [p, p.measuring].forEach(holder => { holder.asked++; stop(holder); holder.waiting = false; });
    p.path = tab.path;
    p.parent = tab.listed ? tab.parent : (tab.path === '/' ? null : tab.path.slice(0, tab.path.lastIndexOf('/')) || '/');
    p.locked = !!tab.locked;
    p.listed = tab.listed || [];
    p.leftAt = tab.leftAt || new Map();
    p.sort = tab.sort || 'name';
    p.sizeBars = !!tab.sizeBars;
    p.thumbnails = !!tab.thumbnails;
    p.sizes = tab.sizes || null;
    // A measuring that was under way has been stopped, and starts again below.
    p.sizesSaid = p.sizes ? tab.sizesSaid : '';
    // When a list is filtered is up to the panel, and may have changed.
    p.filter = p.filterUse === 'off' ? null : tab.filter || null;
    if (p.filterUse === 'on' && !p.filter) p.filter = { kind: 'all', mode: p.filterMatch, text: '' };
    if (p.filterUse === 'auto' && p.filter && p.filter.text === '') p.filter = null;
    p.sizeFilter = tab.sizeFilter || null;
    renderSizeFilter(p, true);
    p.rows = rowsInOrder(p);
    p.marks = tab.marks || new Set();
    p.gesture = null;
    p.cursor = Math.max(0, p.rows.findIndex(row => row.name === tab.cursorName));
    renderFilterBar(p);
    renderRows(p);
    scrollAsLeft(p);
    renderTabs(p);
    rememberPaths();
    rememberSort();
    rememberSizeBars();
    inspectCurrent();
    if (tab.listed) reloadPanel(p, true);
    else openDir(p, tab.path);
  }

  // Makes sure a panel shows its list, which gets the keyboard: an inspector
  // over it is hidden. False when that has an edit that is not saved, and
  // stays.
  function uncover(p) {
    if (inspecting() && panels[inspectorSide] === p) {
      toggleInspector();
      if (inspecting()) return false;
    }
    setActive(panels.indexOf(p));
    return true;
  }

  function showTab(p, index) {
    if (p.path === null || index === p.shown || !p.tabs[index]) return;
    putTabAway(p);
    p.shown = index;
    takeTab(p);
  }

  // Shift + Tab: the next tab of the panel with the keyboard, and after the
  // last the first. While the inspector has the keyboard it is a tab of the
  // list beside it, and the inspector shows what is under the cursor there.
  function showNextTab() {
    const p = panels[inspectorSide === active ? other(active) : active];
    showTab(p, (p.shown + 1) % p.tabs.length);
  }

  // Opens a tab beside the one at `index`, with the same directory, the cursor
  // where it is, and nothing selected or filtered.
  function openTab(p, index) {
    if (p.path === null) return;
    putTabAway(p);
    const from = p.tabs[index];
    p.shown = index + 1;
    p.tabs.splice(p.shown, 0, Object.assign({}, from, { marks: new Set(), filter: null, sizeFilter: null, leftAt: new Map(from.leftAt) }));
    takeTab(p);
  }

  // Closes a tab. The only one stays.
  function closeTab(p, index) {
    if (p.path === null || p.tabs.length === 1) return;
    const wasShown = index === p.shown;
    p.shown = shownAfterClosing(p.shown, index, p.tabs.length);
    p.tabs.splice(index, 1);
    if (wasShown) { takeTab(p); return; }
    renderTabs(p);
    rememberTabs();
  }

  // Moves a tab one place along its strip: `by` is -1 or 1. The tab that is
  // shown stays shown.
  function moveTab(p, index, by) {
    const to = index + by;
    if (p.path === null || !p.tabs[to]) return;
    p.tabs.splice(to, 0, ...p.tabs.splice(index, 1));
    if (p.shown === index) p.shown = to;
    else if (p.shown === to) p.shown = index;
    renderTabs(p);
    rememberTabs();
  }

  // Moves a tab to the other panel, beside the tab that is shown there. It is
  // shown, as it was left, and the keyboard goes along with it. An inspector
  // over that panel is hidden, and one with an edit that is not saved stays:
  // then the tab does too. The only tab of a panel stays.
  function moveTabAcross(p, index) {
    const to = panels[other(panels.indexOf(p))];
    if (p.path === null || to.path === null || p.tabs.length === 1 || !uncover(to)) return;
    putTabAway(p);
    putTabAway(to);
    const wasShown = index === p.shown;
    p.shown = shownAfterClosing(p.shown, index, p.tabs.length);
    to.tabs.splice(++to.shown, 0, ...p.tabs.splice(index, 1));
    if (wasShown) takeTab(p); else renderTabs(p);
    takeTab(to);
  }

  // Opens the menu of a tab, under it.
  function openTabMenu(p, index) {
    closePicker();
    const menu = p.el.tabMenu;
    menu.dataset.tab = index;
    menu.replaceChildren(...tabMenuRows(index, p.tabs.length, panels.indexOf(p)).map(({ id, label, detail, available }) => {
      const row = document.createElement('button');
      row.type = 'button';
      row.dataset.does = id;
      row.disabled = !available;
      row.setAttribute('role', 'menuitem');
      row.append(document.createElement('b'), span('', detail));
      row.firstChild.textContent = label;
      return row;
    }));
    const line = document.createElement('div');
    line.className = 'cmd-picker-line';
    menu.lastChild.before(line);
    menu.hidden = false;
    // From the left edge of the tab, as far as the panel has room for it.
    const bar = menu.parentElement.getBoundingClientRect();
    const left = p.el.tabs.children[index].getBoundingClientRect().left - bar.left;
    menu.style.left = Math.max(0, Math.min(left, bar.width - menu.offsetWidth - 6)) + 'px';
  }

  // Does what a row of the menu of a tab says, with that tab.
  function chooseForTab(p, does) {
    const index = Number(p.el.tabMenu.dataset.tab);
    if (does === 'duplicate') openTab(p, index);
    else if (does === 'left') moveTab(p, index, -1);
    else if (does === 'right') moveTab(p, index, 1);
    else if (does === 'side') moveTabAcross(p, index);
    else if (does === 'close') closeTab(p, index);
  }

  // ---- inspector ----------------------------------------------------------

  function toggleInspector() {
    if (inspecting()) {
      if (keptByUnsavedEdit()) return;
      stop(inspector);
      panels[inspectorSide].el.body.classList.remove('hexedit');
      const files = other(inspectorSide);
      panels[inspectorSide].inspectorView.hidden = true;
      // Ends what it holds: a sound, or the scripts of a running page.
      panels[inspectorSide].el.body.replaceChildren();
      panels[inspectorSide].filesView.hidden = false;
      // The strip of tabs is on the page again, and has the shown tab in sight.
      renderTabs(panels[inspectorSide]);
      inspectorSide = null;
      item = null;
      wantedKey = wantedRow = null;
      clearTimeout(itemTimer);
      setActive(files);
      return;
    }
    inspectorSide = other(active);
    panels[inspectorSide].filesView.hidden = true;
    panels[inspectorSide].inspectorView.hidden = false;
    inspectCurrent(true);
  }

  // Show the item under the cursor. While the cursor moves the inspector
  // follows, once the cursor has rested for a moment.
  function inspectCurrent(now) {
    if (!inspecting()) return;
    clearTimeout(itemTimer);
    itemTimer = setTimeout(loadItem, now ? 0 : 80);
  }

  // Shows the item under the cursor, or `again`, the row of the item to ask
  // for once more.
  async function loadItem(again) {
    const p = panels[other(inspectorSide)];
    const row = again || p.rows[p.cursor];
    const el = panels[inspectorSide].el;
    // A key remembered for another row, or for none, is not used.
    if (!row || row !== wantedRow) wantedKey = wantedRow = null;
    if (!row) return;
    // A file that is edited stays until its edit view is left: the inspector
    // does not go with the cursor meanwhile, and a list that is read again,
    // as it is after a save, does not take the text away.
    if (item && (item.edit || item.hexEdit) && !again) {
      if (row.path === item.row.path) item.row = row;
      return;
    }
    el.body.classList.remove('hexedit');
    if (scrollToCarry && scrollToCarry.path !== row.path) scrollToCarry = null;
    stop(inspector);
    const it = item = {
      row, el, mode: null, ready: false, size: 0, parts: [], loaded: 0, loading: false, decoder: null,
      // Which version of the file the parts were read from, and whether a
      // part came from another one: the file was written to while it was read.
      version: null, mixed: false,
      // The edit views: of the text, over raw, and of the bytes, over hex.
      edit: null, hexEdit: null,
      // What the Commander said when the file could not be read, or null.
      unread: null,
      // For an item that is neither a file nor a directory: why it has no
      // content to show. null for a file and for a directory.
      noContent: null,
      // The mode a file opens in by itself, known when its first part is read.
      usual: null,
      // What the Commander found when it read the file through, for insight,
      // and whether insight offers to read it.
      insight: null, insightOffered: false,
    };
    // The foot may still be marked as an error's, from a save that failed.
    el.itemFoot.classList.remove('err');
    // The sound of the item before this one ends now, not when this one shows.
    el.body.querySelectorAll('audio, video').forEach(m => m.pause());
    showPath(el.itemPath, row.path);
    el.body.scrollTop = 0;
    // Every item has the info: a directory among its own modes, and anything
    // else among those of a file.
    el.modes.hidden = isDir(row);
    el.modes.querySelectorAll('button').forEach(button => { button.hidden = false; });
    el.modes.querySelector('[data-mode=run]').hidden = !isPage(row);
    MEDIA.forEach(m => {
      el.modes.querySelector('[data-mode=' + m + ']').hidden = mediaKind(row.name) !== m;
    });
    el.dirModes.hidden = !isDir(row);
    closePicker();
    showPicker(it);
    if (isDir(row)) {
      it.ready = true;
      const wanted = takeWantedMode(it);
      if (wanted && chooseMode(wanted)) return;
      return setDirMode(dirModeToShow(keptModes.dir, row.kind));
    }
    if (row.kind !== 'file') {
      // A device, a pipe, a socket, a link that points at nothing: it is not
      // read, and raw says why there is no content to show.
      it.ready = true;
      it.noContent = whyNoContent(row);
      return showWithoutContent(it, takeWantedMode(it));
    }
    const ticket = ++inspector.asked;
    const d = await ask('file', { path: row.path, offset: 0 }, inspector, { what: row.name });
    if (ticket !== inspector.asked || item !== it) return;
    it.ready = true;
    const wanted = takeWantedMode(it);
    if (d.type === 'error') {
      it.unread = d;
      return showWithoutContent(it, wanted);
    }
    addPart(it, d);
    it.usual = defaultMode(row.name, it.parts[0]);
    // A key pressed while the file was read is a choice like any other; when
    // the file has no such mode, it opens in the kept one.
    if (wanted && chooseMode(wanted)) return;
    setMode(fileModeToShow(keptModes.file, it.usual));
  }

  // An item whose content cannot be shown keeps two views: info, which is not
  // made of its content, and raw, which says why there is no content to show.
  // It opens in `wanted`, the mode a key asked for while it was looked up,
  // when it has that mode; otherwise in info when that is the kept mode, and
  // in raw when the reader keeps a mode that shows content.
  function showWithoutContent(it, wanted) {
    it.usual = 'raw';
    // Of the picker that leaves its button and two rows: auto, which is raw
    // here, and raw.
    it.el.modes.querySelectorAll('button').forEach(button => {
      button.hidden = button !== it.el.pickerButton && !['info', 'auto', 'raw'].includes(button.dataset.mode);
    });
    if (wanted && chooseMode(wanted)) return;
    setMode(keptModes.file === 'info' ? 'info' : 'raw');
  }

  // The modes the browser keeps, as the page starts: preview for files and
  // info for directories when it keeps nothing.
  const keptModes = { file: 'preview', dir: 'info' };
  try {
    keptModes.file = keptMode(localStorage.getItem(FILE_MODE_KEY), FILE_MODES_KEPT, 'preview');
    keptModes.dir = keptMode(localStorage.getItem(DIR_MODE_KEY), DIR_MODES_KEPT, 'info');
  } catch (e) {}

  // The reader chooses `mode` for the inspected item, with its key or its
  // button: the item is shown in it, and the browser keeps the choice for the
  // items after this one, one for files and one for directories. Returns
  // whether the item has such a mode; a choice it does not have keeps nothing.
  function chooseMode(mode) {
    // Auto is the file as what it is: the mode it opens in by itself.
    if (mode === 'auto') mode = item ? item.usual : null;
    if (!mode) return false;
    if (mode === 'edit') { toggleEdit(); return false; }
    if (item && item.edit) {
      if (!keptByUnsavedEdit()) leaveEditFor(item, mode);
      return false;
    }
    if (item && item.hexEdit) {
      if (keptByUnsavedEdit()) return false;
      endHexEdit(item);
      if (mode === 'hex') return true;
    }
    setMode(mode);
    const it = item;
    if (!it || it.mode !== mode) return false;
    if (!isDir(it.row)) {
      const toKeep = fileModeToKeep(mode, it.usual);
      if (toKeep) {
        keptModes.file = toKeep;
        try { localStorage.setItem(FILE_MODE_KEY, keptModes.file); } catch (e) {}
      }
      // The picker says what is kept as well as what is shown.
      showPicker(it);
    } else {
      keptModes.dir = mode;
      try { localStorage.setItem(DIR_MODE_KEY, keptModes.dir); } catch (e) {}
    }
    return true;
  }

  // The mode a key asks for in the item `it`, or null when it has none such.
  function modeOfKey(it, key) {
    if (isDir(it.row)) return DIR_MODES[key] || null;
    if (key === AUTO_KEY) return 'auto';
    const mode = key === MEDIA_KEY ? mediaKind(it.row.name) : MODES[key];
    return !mode || (mode === 'run' && !isPage(it.row)) ? null : mode;
  }

  // The mode a key pressed for `it` before it was ready asked for, if `it` has
  // it; the key is used up either way. A key pressed for another row is kept.
  function takeWantedMode(it) {
    if (wantedRow !== it.row) return null;
    const key = wantedKey;
    wantedKey = wantedRow = null;
    // E asks for no mode: the file is edited once it is shown.
    if (key === 'e') { editWantedFor = it; return null; }
    return key === null ? null : modeOfKey(it, key);
  }

  // A mode key. Before the item under the cursor knows its modes (its first
  // answer has not come, or it is not asked for yet) the key is remembered,
  // and used when it does.
  function modeKey(key) {
    const p = panels[other(inspectorSide)];
    if (!item || !item.ready || item.row !== p.rows[p.cursor]) {
      wantedKey = key;
      wantedRow = p.rows[p.cursor];
      return;
    }
    const mode = modeOfKey(item, key);
    if (mode) chooseMode(mode);
  }

  // Whether asking once more may give another answer: the reader stopped the
  // request, or the server turned it away for now.
  const canAskAgain = answer => ['stopped', 'stuck', 'busy'].includes(answer.kind);

  // A button labelled `label` that calls `again` when it is clicked.
  function againButton(label, again) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = label;
    // A clicked button must not take the keyboard: Space would press it again.
    button.addEventListener('mousedown', event => event.preventDefault());
    button.addEventListener('click', again);
    return button;
  }

  // The inspector says why it shows nothing, with a button that asks again.
  function startAgain(it, message, again) {
    const box = document.createElement('div');
    box.className = 'cmd-scan';
    box.append(note(message), againButton('Start again', () => { if (item === it) again(); }));
    it.el.body.replaceChildren(box);
  }

  const isDir = row => row.kind === 'dir' || row.kind === 'up';
  const isPage = row => row.kind === 'file' && /\.html?$/i.test(row.name);
  const inFrame = mode => mode === 'html' || mode === 'run';
  // The browser reads the file itself, whole, rather than this page in parts.
  const MEDIA = ['image', 'audio', 'video'];
  const readByBrowser = mode => inFrame(mode) || MEDIA.includes(mode);

  function addPart(it, d) {
    const bytes = Uint8Array.from(atob(d.data), c => c.charCodeAt(0));
    it.parts.push(bytes);
    it.loaded += bytes.length;
    if (!it.version) it.version = d.version;
    else if (!sameVersion(it.version, d.version)) it.mixed = true;
    // A part shorter than asked for at the end of the file also ends it, so a
    // file cut shorter while it is read does not leave the page asking on.
    it.size = bytes.length ? d.size : it.loaded;
  }

  function note(text) {
    const n = document.createElement('div');
    n.className = 'cmd-note';
    n.textContent = text;
    return n;
  }

  // ---- the insight view ----
  //
  // Insight is made of the file's content, all of it: the Commander reads the
  // file through once and answers with its checksums, what it is by its
  // first bytes and how it reads as text, what its text is made of, and what
  // its bytes are made of. A small file is read as soon as the mode shows
  // it; a larger one when the reader presses "Analyze this file", or Enter
  // while the inspector has the keyboard. What was found is kept with the
  // item, so that going to another mode and back does not read it again.

  // Shows `it` in insight: what was found before, the reading, or the offer
  // to read.
  function showInsight(it) {
    const { row, el } = it;
    el.itemFoot.textContent = formatSize(it.size) + (row.mtime ? ' \u2014 modified ' + formatTime(row.mtime) : '');
    it.insightOffered = false;
    if (it.insight) return drawInsight(it);
    if (insightStartsAtOnce(it.size)) return analyze(it);
    const box = document.createElement('div');
    box.className = 'cmd-scan';
    box.append(
      note('Insight reads the whole file, for its checksums, what it really is, and what it is made of. ' +
        'This file is ' + formatSize(it.size) + ', so that waits until you ask for it.'),
      againButton('Analyze this file', () => { if (item === it && it.mode === 'insight') analyze(it); }));
    el.body.replaceChildren(box);
    it.insightOffered = true;
  }

  // Has the Commander read the file of `it` through, and shows what it
  // found. While it reads, the view says how far it is, with a button that
  // stops it; Esc stops it too.
  async function analyze(it) {
    const ticket = ++inspector.asked;
    // Moments of the reading, for judging how long is left: those of the last
    // seconds, so that the judging follows the speed it has now.
    const samples = [];
    let bytes = 0;
    it.insightOffered = false;
    it.el.body.replaceChildren();
    const options = {
      what: it.row.name,
      onLine: line => {
        if (line.type !== 'progress') return;
        bytes = line.bytes;
        const now = performance.now();
        samples.push({ at: now, bytes });
        while (samples.length > 2 && samples[0].at < now - 5000) samples.shift();
      },
      text: () => analyzingInWords(it.row.name, bytes, it.size, secondsLeft(samples, it.size)),
    };
    // A file the reader asked for says at once that it is read; a small one
    // that is read by itself only when that takes a moment.
    if (!insightStartsAtOnce(it.size)) options.after = 0;
    const answer = await ask('insight', { path: it.row.path }, inspector, options);
    if (ticket !== inspector.asked || item !== it || it.mode !== 'insight') return;
    if (answer.type !== 'insight') {
      startAgain(it, answer.type === 'error' ? answer.error : 'the reading ended early',
        () => { if (it.mode === 'insight') analyze(it); });
      return;
    }
    it.insight = answer;
    drawInsight(it);
  }

  // A checksum with the button that copies it. The button says for a moment
  // whether the copy is on the clipboard.
  function copyable(value) {
    const shown = span('cmd-insight-sum', value);
    const button = againButton('Copy', async () => {
      const copied = await copyToClipboard(value);
      button.textContent = copied ? 'Copied' : 'Could not copy';
      setTimeout(() => { button.textContent = 'Copy'; }, 1500);
    });
    button.title = 'Copy this checksum';
    return [shown, button];
  }

  // The drawing of how often each value of a byte occurs: 256 bars, that of
  // the value 00 at the left. The heights go by the square root of the
  // counts, so that a value that is rare beside the others still shows.
  function histogramOf(counts) {
    const most = Math.max(1, ...counts);
    const bars = document.createElement('div');
    bars.className = 'cmd-histogram';
    bars.setAttribute('role', 'img');
    bars.setAttribute('aria-label', 'How often each value of a byte occurs');
    counts.forEach((count, value) => {
      const bar = document.createElement('i');
      // A value that occurs at all is drawn at least a little.
      bar.style.height = count ? Math.max(2, Math.sqrt(count / most) * 100) + '%' : '0';
      const character = value >= 0x20 && value < 0x7f ? ' (' + String.fromCharCode(value) + ')' : '';
      bar.title = value.toString(16).padStart(2, '0') + character + ': ' + plural(count, 'time', 'times');
      bars.append(bar);
    });
    const axis = document.createElement('div');
    axis.className = 'cmd-histogram-axis';
    ['00', '40', '80', 'c0', 'ff'].forEach(value => axis.append(span('', value)));
    const says = note('How often each value of a byte occurs, from 00 at the left to ff at the right. ' +
      'The heights go by the square root of the counts, so that rare values show.');
    const box = document.createElement('div');
    box.append(bars, axis, says);
    return box;
  }

  // How many rows of hex are shown for a place in the strip.
  const ROWS_AT_A_PLACE = 12;
  // The request for the bytes at such a place: one of its own, since the
  // inspector goes on showing the insight meanwhile.
  const byteReader = { request: null, waiting: false, asked: 0, place: { inFoot: true, put: () => {} } };

  // Shows the bytes of the file of `it` from the row that holds `offset`, in
  // the element `there` under the strip.
  async function showBytesAt(it, offset, there) {
    const ticket = ++byteReader.asked;
    const from = offset - offset % 16;
    const answer = await ask('file', { path: it.row.path, offset: from }, byteReader, { after: Infinity });
    if (ticket !== byteReader.asked) return;
    if (answer.type !== 'file_part') {
      there.replaceChildren(note(answer.type === 'error' ? answer.error : 'the reading ended early'));
      return;
    }
    const bytes = Uint8Array.from(atob(answer.data).slice(0, 16 * ROWS_AT_A_PLACE), c => c.charCodeAt(0));
    const rows = document.createElement('pre');
    rows.className = 'cmd-insight-strings hex';
    rows.textContent = bytes.length ? hexRows(bytes, from).trimEnd() : 'The file ends before this place by now.';
    there.replaceChildren(rows);
  }

  // Draws what was found in the file of `it`.
  function drawInsight(it) {
    const box = document.createElement('div');
    box.className = 'cmd-insight';
    insightSections(it.row.name, it.insight.size, it.insight.insight)
      .filter(section => window.commanderCharts || !(section.timeline || section.strip)).forEach(section => {
      const title = document.createElement('h3');
      title.textContent = section.title;
      const dl = document.createElement('dl');
      dl.className = 'cmd-info';
      section.facts.forEach(([label, value, drawnAs]) => {
        const dt = document.createElement('dt'), dd = document.createElement('dd');
        dt.textContent = label;
        if (drawnAs === 'copy') {
          dd.className = 'copy';
          dd.append(...copyable(value));
        } else {
          if (drawnAs) dd.className = drawnAs;
          dd.textContent = value;
        }
        dl.append(dt, dd);
      });
      box.append(title);
      if (section.facts.length) box.append(dl);
      if (section.timeline) box.append(commanderCharts.timeline(section.timeline));
      if (section.strip) {
        box.append(commanderCharts.strip(section.strip, it.insight.size, formatSize, (offset, there) => showBytesAt(it, offset, there)));
      }
      if (section.histogram) box.append(histogramOf(section.histogram));
      if (section.strings && section.strings.length) {
        const strings = document.createElement('pre');
        strings.className = 'cmd-insight-strings';
        strings.textContent = section.strings.join('\n');
        box.append(strings);
      }
    });
    it.el.body.replaceChildren(box);
  }

  // The box that says that an item carries data out of sight.
  function drawHiddenDataWarning(warning) {
    const box = document.createElement('div');
    box.className = 'cmd-hidden-data';
    const heading = document.createElement('strong');
    heading.textContent = '\u26a0\ufe0e ' + warning.heading;
    const list = document.createElement('ul');
    warning.found.forEach(({ name, size }) => {
      const line = document.createElement('li'), code = document.createElement('code');
      code.textContent = name;
      line.append(code, ' \u2014 ' + size);
      list.append(line);
    });
    const why = document.createElement('p');
    why.textContent = warning.why;
    box.append(heading, list, why);
    return box;
  }

  // A directory, or something else that has no content to show.
  async function showInfo(it) {
    const { row, el } = it;
    el.itemFoot.textContent = '';
    const facts = [['Kind', kindInWords(row)]];
    facts.push(...linkFacts(row));
    if (row.kind === 'file' && row.size !== null && row.size !== undefined) {
      facts.push(['Size', sizeInWords(row.size)]);
    }
    // Each time is followed by how long ago it was, as it is when the info
    // is put together: "2026-12-20 06:45 (13 hours ago)". It is not counted
    // on while the info is shown.
    const now = Date.now() / 1000;
    timeFacts(row).forEach(([what, seconds]) => {
      facts.push([what, formatTime(seconds) + ' (' + timeAgo(seconds, now) + ')', 'time']);
    });
    // Who may do what with it is asked of the Commander. When the asking was
    // stopped, or the Commander is held up, the inspector offers to start
    // again; after any other failure the lines are left out, since the rest
    // of the info does not hang on them.
    const ticket = ++inspector.asked;
    const allowed = await ask('permissions', { path: row.path }, inspector, { what: 'the permissions of ' + nameOf(row.path) });
    // The answer is for the info of this item: not when another item is
    // inspected by now, or another view of this one.
    const stillShown = () => ticket === inspector.asked && item === it && it.mode === 'info';
    if (!stillShown()) return;
    if (allowed.type === 'error' && canAskAgain(allowed)) {
      startAgain(it, allowed.error, () => setMode('info'));
      return;
    }
    if (allowed.type === 'permissions') facts.push(...permissionFacts(row, allowed));
    if (row.kind === 'dir' || row.kind === 'up') {
      const d = await ask('list', { path: row.path }, inspector, { what: nameOf(row.path) });
      if (!stillShown()) return;
      if (d.type === 'error' && canAskAgain(d)) {
        startAgain(it, d.error, () => setMode('info'));
        return;
      }
      const listed = d.type !== 'error';
      const dirs = listed ? d.entries.filter(e => e.kind === 'dir').length : 0;
      facts.push(['Contains', listed
        ? plural(dirs, 'directory', 'directories') + ', ' + plural(d.entries.length - dirs, 'file', 'files')
        : d.error]);
    }
    const dl = document.createElement('dl');
    dl.className = 'cmd-info';
    // A line may say how it is drawn. Times, permission letters, and the
    // lists of flags, of entries of the access control list and of extended
    // attributes are in a font where every character is as wide as the next,
    // so that they stand under each other from line to line and from item to
    // item, and the names the system has for things read as such. In the
    // permission letters a - is drawn faint: it says that something is not
    // allowed, and the letters that say what is allowed should stand out.
    facts.forEach(([label, v, drawnAs]) => {
      const dt = document.createElement('dt'), dd = document.createElement('dd');
      dt.textContent = label;
      const inFull = labelInFull(label);
      if (inFull) dt.title = inFull;
      if (drawnAs) dd.className = 'even';
      if (drawnAs === 'permissions') {
        v.split(/(-+)/).filter(part => part !== '').forEach(part => {
          if (part[0] !== '-') return dd.append(part);
          const dashes = document.createElement('span');
          dashes.className = 'dash';
          dashes.textContent = part;
          dd.append(dashes);
        });
      } else {
        dd.textContent = v;
      }
      dl.append(dt, dd);
    });
    // Data that is out of sight is told first, over everything else.
    const warning = allowed.type === 'permissions' ? hiddenDataWarning(row, allowed) : null;
    el.body.replaceChildren(...(warning ? [drawHiddenDataWarning(warning)] : []), dl);
  }

  function setDirMode(mode) {
    const it = item;
    stop(inspector);
    it.mode = mode;
    it.treemap = null;
    it.el.dirModes.querySelectorAll('button').forEach(b => b.classList.toggle('on', b.dataset.mode === mode));
    it.el.body.classList.toggle('framed', mode === 'treemap' || mode === 'age');
    it.el.body.scrollTop = 0;
    it.el.itemFoot.textContent = '';
    if (mode === 'info') showInfo(it);
    else showMeasured(it);
  }

  // The last measuring of a directory: its path, what the Commander answered,
  // how many seconds it took, and when it was done. Treemap, age and calendar
  // are drawn from the same one, so going between them does not measure
  // again. It is used for a few minutes, since a click in a drawing goes to a
  // file and the reader comes back; a panel that is read again forgets it.
  let measured = null;
  const MEASURED_KEPT_FOR = 5 * 60 * 1000;

  // The three drawings of a measured directory. Measuring a large directory
  // takes a while, so it runs only when asked for, or when one of the three
  // is the kept mode for directories, says how far it is, and can be stopped:
  // by the button, by Esc, or by looking at anything else. Closing the
  // request is what kills the process that reads the disk.
  async function showMeasured(it) {
    const mode = it.mode, path = it.row.path;
    if (mode === 'treemap' ? !window.commanderTreemap : !window.commanderCharts) {
      it.el.body.replaceChildren(note('The ' + mode + ' could not be loaded. Reload the page to try again.'));
      return;
    }
    const kept = measured && measured.path === path && Date.now() - measured.at < MEASURED_KEPT_FOR;
    if (!kept) {
      const ticket = ++inspector.asked;
      const started = performance.now();
      const name = nameOf(path);
      let progress = null;
      it.el.body.replaceChildren();
      const now = Date.now() / 1000;
      const zone = window.commanderCharts
        ? commanderCharts.zoneInWords(seconds => -new Date(seconds * 1000).getTimezoneOffset(), now + 366 * 24 * 3600) : '';
      const answer = await ask('treemap', { path, zone }, inspector, {
        after: 0,
        onLine: line => { if (line.type === 'progress') progress = line; },
        text: seconds => progress
          ? 'Measuring ' + name + ' … ' + progress.items.toLocaleString() + ' items'
          : 'Waiting for ' + name + ' … ' + seconds + ' s',
      });
      if (ticket !== inspector.asked || item !== it) return;
      if (answer.type !== 'tree') {
        startAgain(it, answer.type === 'error' ? answer.error : 'the measuring ended early',
          () => setDirMode(mode));
        return;
      }
      measured = { path, answer, seconds: (performance.now() - started) / 1000, at: Date.now() };
    }
    drawMeasured(it, measured, kept);
  }

  function drawMeasured(it, { path, answer, seconds, at }, kept) {
    const box = document.createElement('div');
    box.className = it.mode === 'calendar' ? 'cmd-calendar' : 'cmd-tree';
    it.el.body.replaceChildren(box);
    const open = file => goToFile(joinPath(path, file.path));
    const files = answer.days.reduce((sum, day) => sum + day.files, 0);
    let which = '';
    if (it.mode === 'treemap') {
      it.treemap = commanderTreemap.show(box, answer.root, path, formatSize);
    } else if (it.mode === 'age') {
      const now = Date.now() / 1000;
      commanderCharts.age(box, answer.largest, {
        formatSize, open,
        tell: file => file.path + ' \u2014 ' + formatSize(file.bytes) + ', modified ' + formatTime(file.mtime) + ' (' + timeAgo(file.mtime, now) + ')',
      });
      if (answer.largest.length < files) {
        which = 'the ' + answer.largest.length.toLocaleString('en-US') + ' largest of ' + plural(files, 'file', 'files') + ' \u2014 ';
      }
    } else {
      commanderCharts.calendar(box, answer.days, { formatSize, open });
    }
    const again = againButton('Measure again', () => {
      measured = null;
      if (item === it) setDirMode(it.mode);
    });
    it.el.itemFoot.replaceChildren(...(kept ? [again] : []), which + measuredInWords(answer, seconds) +
      (kept ? ' \u2014 measured ' + timeAgo(at / 1000, Date.now() / 1000) : ''));
  }

  // Lists the directory a file is in, in the panel beside the inspector, with
  // the cursor on the file, which the inspector then shows.
  function goToFile(path) {
    if (!inspecting()) return;
    openDir(panels[other(inspectorSide)], path.slice(0, path.lastIndexOf('/')) || '/', nameOf(path));
  }

  function setMode(mode) {
    const it = item;
    if (it && isDir(it.row)) {
      if (DIR_MODES_KEPT.includes(mode)) setDirMode(mode);
      return;
    }
    // The info of a file is not made of its content, so a file that could not
    // be read has it too. The reading of a next part is given up: it is
    // asked for again when a view that shows the content is back.
    if (mode === 'info') {
      if (!it || !it.ready) return;
      stop(inspector);
      it.mode = mode;
      lightModes(it);
      it.el.body.scrollTop = 0;
      it.el.body.classList.remove('framed');
      showInfo(it);
      return;
    }
    if (it && (it.unread || it.noContent)) {
      if (mode !== 'raw') return;
      stop(inspector);
      it.mode = mode;
      lightModes(it);
      it.el.body.scrollTop = 0;
      it.el.body.classList.remove('framed');
      it.el.itemFoot.textContent = '';
      showUnread(it);
      return;
    }
    // Insight is made by the Commander of the whole file, not here of the
    // parts that were read, so the reading of a next part is given up as it
    // is for the info.
    if (mode === 'insight') {
      if (!it || !it.ready) return;
      stop(inspector);
      it.mode = mode;
      lightModes(it);
      it.el.body.scrollTop = 0;
      it.el.body.classList.remove('framed');
      showInsight(it);
      return;
    }
    if (!it || !it.parts.length || (mode === 'run' && !isPage(it.row))) return;
    if (MEDIA.includes(mode) && mediaKind(it.row.name) !== mode) return;
    if (mode === 'follow') return followFile(it);
    // A page asked to run is not wanted any more; the next part of the file is.
    if (!it.loading) stop(inspector);
    it.mode = mode;
    lightModes(it);
    it.el.body.scrollTop = 0;
    it.el.body.classList.toggle('framed', inFrame(mode) && it.size > 0);
    if (it.size === 0) {
      it.el.body.replaceChildren(note('The file is empty.'));
    } else if (mode === 'markdown') {
      renderMarkdown(it);
    } else if (mode === 'html') {
      renderPage(it);
    } else if (mode === 'run') {
      runPage(it);
    } else if (MEDIA.includes(mode)) {
      showMedia(it);
    } else {
      const pre = document.createElement('pre');
      pre.className = 'cmd-text ' + mode;
      it.el.body.replaceChildren(pre);
      it.decoder = new TextDecoder();
      it.lines = { breaks: 0, open: false };
      it.colors = colorsOf(it);
      let offset = 0;
      it.parts.forEach(bytes => { appendPart(it, bytes, offset); offset += bytes.length; });
    }
    afterRender(it);
  }

  // The raw view of an item whose content cannot be shown: why not. An item
  // that is neither a file nor a directory says what it is. For a file that
  // could not be read: a reading that was stopped, or that the Commander had
  // no room for, can be started again. Any other failure shows what the
  // Commander said about it. When the file may not be read, the view says so
  // first, and then asks for the file's permissions to tell which of them
  // stand in the way; when those cannot be told, what the Commander said
  // stays as it is.
  async function showUnread(it) {
    const { row, el } = it;
    // `heading` says in a sentence what is the matter, and the lines under it
    // say more; without a heading there are only lines.
    const show = (heading, lines) => {
      const box = document.createElement('div');
      box.className = 'cmd-unread';
      if (heading) {
        const says = note(heading);
        says.classList.add('heading');
        box.append(says);
      }
      lines.forEach(line => box.append(note(line)));
      el.body.replaceChildren(box);
    };
    if (it.noContent) {
      show(it.noContent.heading, it.noContent.lines);
      return;
    }
    const failure = it.unread;
    if (canAskAgain(failure)) {
      startAgain(it, failure.error, () => loadItem(row));
      return;
    }
    if (failure.kind !== 'permission_denied') {
      show(null, [failure.error]);
      return;
    }
    const denied = "You don't have permission to read this file.";
    show(denied, [failure.error]);
    const ticket = ++inspector.asked;
    const answer = await ask('permissions', { path: row.path }, inspector, { what: 'the permissions of ' + nameOf(row.path) });
    if (ticket !== inspector.asked || item !== it || it.mode !== 'raw') return;
    // Through a link it is what the link points at that is read.
    const permissions = answer.type === 'permissions' ? (row.link ? answer.target : answer.item) : null;
    const why = permissions && answer.runs_as ? whyNotReadable(permissions, answer.runs_as) : [];
    show(denied, why.concat([failure.error]));
  }

  // Raw and hex grow at the end. The decoder keeps a character that is split
  // between two parts until the second one comes. The lines of raw text are
  // counted as they come, for the foot.
  function appendPart(it, bytes, offset) {
    if (it.mode === 'hex') {
      it.el.body.firstChild.append(hexRows(bytes, offset));
      return;
    }
    const decoded = it.decoder.decode(bytes, { stream: offset + bytes.length < it.size });
    it.lines = linesCounted(it.lines, decoded);
    const node = document.createTextNode(decoded);
    it.el.body.firstChild.append(node);
    colorPart(it, node);
  }

  // ---- The colors of raw text ----
  //
  // The text is shown plain, and the colors are put in when a worker has found
  // them (commander-colors.js). The page never waits for it. The colors change
  // no letter's place, so what is seen stays where it is.

  // How many characters of a file are colored, to the end of the part that
  // reaches it: each colored stretch is an element of the page.
  const COLORED_MOST = 1024 * 1024;
  // How long the worker may take over one part, in milliseconds. It loads the
  // library in that time when it has just been started.
  const COLORING_LONGEST = 3000;

  // The worker, and the parts it has been sent and has not answered, oldest
  // first: { worker, waiting: [{ it, colors, node }], timer }. Null while
  // there is none.
  let colorer = null;

  // What is known of the coloring of the text that is shown: the grammar it
  // is read with (null for none), how many characters were sent to be read,
  // and `left`, why the rest of it stays plain ('size', 'slow' or 'library').
  function colorsOf(it) {
    if (it.mode !== 'raw') return null;
    const start = new TextDecoder().decode(it.parts[0].subarray(0, 200));
    const language = languageOf(it.row.name, start, languages);
    return { grammar: language ? language.grammar : null, sent: 0, left: null };
  }

  // Sends the text of `node`, the next part of what `it` shows, to the worker.
  function colorPart(it, node) {
    const colors = it.colors;
    if (!colors || !colors.grammar || colors.left || node.length === 0) return;
    if (colors.sent >= COLORED_MOST) { colors.left = 'size'; return; }
    const begin = colors.sent === 0;
    // A worker that is still busy with a text that was left is ended, so that
    // this one does not wait for it.
    if (begin && colorer && colorer.waiting.length) endColorer();
    if (!colorer) startColorer();
    colors.sent += node.length;
    colorer.waiting.push({ it, colors, node });
    colorer.worker.postMessage({ begin, grammar: colors.grammar, text: node.data });
    if (colorer.waiting.length === 1) watchColorer();
  }

  function startColorer() {
    const worker = new Worker(BASE + '/static/commander-colors.js');
    colorer = { worker, waiting: [], timer: null };
    worker.addEventListener('message', event => {
      const { it, colors, node } = colorer.waiting.shift();
      clearTimeout(colorer.timer);
      if (colorer.waiting.length) watchColorer();
      if (it.colors === colors && node.isConnected) putColorsIn(node, event.data);
    });
    worker.addEventListener('error', event => {
      event.preventDefault();
      giveUpColoring('library');
    });
  }

  function watchColorer() {
    colorer.timer = setTimeout(() => giveUpColoring('slow'), COLORING_LONGEST);
  }

  function endColorer() {
    clearTimeout(colorer.timer);
    colorer.worker.terminate();
    colorer = null;
  }

  // Ends the worker, and leaves the text it was reading as it is.
  function giveUpColoring(why) {
    const { it, colors } = colorer.waiting[0] || {};
    endColorer();
    if (!it) return;
    colors.left = why;
    if (item === it && it.mode === 'raw' && it.colors === colors) afterRender(it);
  }

  // Puts the colored stretches of a part in the place of its text.
  function putColorsIn(node, { spans, kinds }) {
    const text = node.data, drawn = document.createDocumentFragment();
    let at = 0;
    for (let i = 0; i < spans.length; i += 3) {
      const from = spans[i], to = spans[i + 1];
      if (from > at) drawn.append(text.slice(at, from));
      const stretch = document.createElement('span');
      stretch.className = 'hljs-' + kinds[spans[i + 2]];
      stretch.textContent = text.slice(from, to);
      drawn.append(stretch);
      at = to;
    }
    if (at === 0) return;
    if (at < text.length) drawn.append(text.slice(at));
    node.replaceWith(drawn);
  }

  // Why a text that has a language is not colored, or not to its end; '' when
  // it is.
  function coloringInWords(it) {
    const left = it.mode === 'raw' && it.colors ? it.colors.left : null;
    if (left === 'size') return ' \u2014 colored as far as its first ' + formatSize(COLORED_MOST);
    if (left === 'slow') return ' \u2014 not colored: finding the colors took too long';
    if (left === 'library') return ' \u2014 not colored: the library for it could not be loaded';
    return '';
  }

  // The modes that show a file from its top to its end, a part at a time,
  // and the class of the element each of them shows it in.
  const CLASS_OF_TEXT = { raw: 'raw', hex: 'hex', markdown: 'cmd-md' };

  // The element with the text of raw, the rows of hex or the formatted
  // markdown, or null when `it` shows none of them: in another mode, and for
  // a file that is empty or cannot be shown.
  function textOfFile(it) {
    const text = it.el.body.firstChild, name = CLASS_OF_TEXT[it.mode];
    return name && text && text.classList && text.classList.contains(name) ? text : null;
  }

  // Marks where a file ends in raw, hex and markdown, once all of it is
  // shown: a line under its last line, and grey from there to the bottom of
  // the view.
  // Without it a short file and the top of a long one look the same, and so
  // do the empty lines a file ends with and the room under it. While more
  // of the file is to come there is no mark: what is shown does not end
  // there.
  function markEndOfFile(it) {
    const body = it.el.body;
    if (!textOfFile(it) || it.loaded < it.size || body.querySelector(':scope > .cmd-end-of-file')) return;
    const end = document.createElement('div');
    end.className = 'cmd-end-of-file';
    end.setAttribute('role', 'separator');
    end.setAttribute('aria-label', 'End of file');
    // Right under the text: the layer of a hex view that is edited stays last.
    textOfFile(it).after(end);
  }

  // Says at the right of the foot how far raw, hex or markdown is scrolled:
  // 0% at the top of the file, 100% at its end, and 100% for a file that
  // fits in the view. It is said again when the view is scrolled, when more
  // of the file is shown, and when an image in markdown has come and made
  // the text taller.
  function showPlaceInFile(it) {
    const place = it.el.itemFoot.querySelector('.cmd-foot-place');
    const body = it.el.body;
    if (!place || !textOfFile(it)) return;
    place.textContent = percentInWords(shareScrolled(body.scrollTop, body.scrollHeight - body.clientHeight, it.loaded, it.size));
  }

  // When the inspector's view is scrolled or gets another size.
  function fileScrolled() {
    if (item) showPlaceInFile(item);
  }

  function afterRender(it) {
    it.el.itemFoot.classList.remove('err');
    // A hex view that is edited has a foot of its own.
    if (it.hexEdit) { showHexFoot(it); loadMoreIfNeeded(); return; }
    const paged = !readByBrowser(it.mode);
    // Raw and markdown say how many lines the file has and hex how many
    // rows, or how many so far while more of the file is to come, and all
    // three say how far they are scrolled. The lines of markdown are those
    // of the file, not of what is drawn of it.
    const shown = textOfFile(it);
    const counted = () => it.mode === 'hex'
      ? plural(rowsOfHex(it.loaded), 'row', 'rows')
      : plural(lineCount(it.lines), 'line', 'lines');
    const lines = !shown ? '' : ' — ' + counted() + (it.loaded < it.size ? ' so far' : '');
    it.el.itemFoot.textContent = formatSize(it.size) + lines +
      (it.mode === 'html' ? ' — scripts are off, and nothing is loaded from the web' : '') +
      (it.mode === 'markdown' && !window.hljs ? ' — code is not colored: its library could not be loaded' : '') +
      coloringInWords(it) +
      (paged && it.loaded < it.size ? ' — the first ' + formatSize(it.loaded) + ' is shown; scroll to the end for more' : '') +
      (it.row.mtime ? ' — modified ' + formatTime(it.row.mtime) : '');
    if (shown) {
      // Before the text of the foot, so that it keeps its place at the right
      // when that text is too long for the foot.
      const place = document.createElement('span');
      place.className = 'cmd-foot-place';
      place.title = 'How far the file is scrolled: 0% at its top, 100% at its end';
      it.el.itemFoot.prepend(place);
      markEndOfFile(it);
    }
    carryScroll(it);
    showPlaceInFile(it);
    loadMoreIfNeeded();
    if (editWantedFor === it) { editWantedFor = null; beginEdit(it); }
  }

  // Scrolls a file that is shown again after its edit view was left as far
  // down as the view was, in the mode it was edited in. A long file is shown
  // a part at a time, so the place may not be there yet: the text is then
  // scrolled to its end, which asks for the next part (loadMoreIfNeeded), and
  // this is tried again when it is shown. Any other mode is laid out in
  // another way and starts at its top.
  function carryScroll(it) {
    const carry = scrollToCarry;
    if (!carry) return;
    if (it.mode !== carry.mode || it.row.path !== carry.path) { scrollToCarry = null; return; }
    const body = it.el.body;
    body.scrollTop = carry.top;
    if (body.scrollTop >= carry.top - 1 || it.loaded >= it.size) scrollToCarry = null;
  }

  // Where raw text is scrolled to, for the edit view that takes its place:
  // { top, offset }, how far down in pixels, and which character of the
  // shown text is the first at the top of what is seen (null when the
  // browser cannot say). Null when `it` does not show raw text.
  function placeInRaw(it) {
    const body = it.el.body, pre = body.firstChild;
    if (it.mode !== 'raw' || !pre || !pre.classList || !pre.classList.contains('raw')) return null;
    const top = body.scrollTop;
    if (top === 0) return { top, offset: 0 };
    // Half a line below the top edge, at the left edge of the text.
    const place = textPlaceAt(pre.getBoundingClientRect().left + 1, body.getBoundingClientRect().top + 8);
    if (!place || place.node === pre || !pre.contains(place.node)) return { top, offset: null };
    // The text of raw is text nodes, and an element around each stretch of it
    // that has a color.
    let offset = place.offset;
    const child = place.node.parentNode === pre ? place.node : place.node.parentNode;
    for (let earlier = child.previousSibling; earlier; earlier = earlier.previousSibling) offset += earlier.textContent.length;
    return { top, offset };
  }

  // The character of the page's text at a point of the window: { node,
  // offset }, the text node and the character's place in it, or null when
  // the browser cannot say.
  function textPlaceAt(x, y) {
    if (document.caretPositionFromPoint) {
      const position = document.caretPositionFromPoint(x, y);
      return position ? { node: position.offsetNode, offset: position.offset } : null;
    }
    if (document.caretRangeFromPoint) {
      const range = document.caretRangeFromPoint(x, y);
      return range ? { node: range.startContainer, offset: range.startOffset } : null;
    }
    return null;
  }

  // ---- Edit, beside the modes ----

  // Whether the file `it` shows can be edited as it is shown: as text in
  // raw, and as bytes in hex. No other mode has an edit.
  function canEdit(it) {
    if (!it || isDir(it.row) || !it.ready || it.unread || it.noContent) return false;
    return it.mode === 'raw' || (it.mode === 'hex' && it.loaded > 0);
  }

  // Lights the button of the mode `it` shows: the one of info, or the picker
  // for a mode that is a row of it. The Edit button is lit beside it while
  // the file is edited, and grayed out in a mode that has no edit.
  function lightModes(it) {
    const editing = !!(it.edit || it.hexEdit);
    // The text is edited over raw.
    const shown = it.mode === 'edit' ? 'raw' : it.mode;
    it.el.modes.querySelectorAll(':scope > button').forEach(button => {
      const isEdit = button.dataset.mode === 'edit';
      button.classList.toggle('on', isEdit ? editing : button.dataset.mode === shown);
      if (isEdit) button.disabled = !(editing || canEdit(it));
    });
    showPicker(it);
  }

  // ---- the picker of how a file is shown ----

  // The picker stands in the inspector's head, between the buttons of info
  // and edit. It is one button, which says what is chosen, and a menu under
  // it with a row for auto and one for every way the file can be shown. A row is chosen with a click, with its key whether the
  // menu is open or not, or with the arrows and Enter while it is open.

  // Says in the picker what is chosen for `it`: on its button, which is lit
  // while a mode of the picker is what is shown, and with the mark before one
  // row of its menu.
  function showPicker(it) {
    const shown = it.mode === 'edit' ? 'raw' : it.mode;
    const choice = pickerChoice(shown, it.usual, keptModes.file);
    it.el.pickerLabel.textContent = pickerChoiceInWords(choice);
    it.el.pickerButton.classList.toggle('on', PICKER_MODES.includes(shown));
    it.el.pickerAuto.textContent = it.usual ? 'the file as what it is: ' + it.usual : 'the file as what it is';
    const marked = choice.auto ? 'auto' : choice.mode;
    it.el.pickerMenu.querySelectorAll('button').forEach(row => {
      row.classList.toggle('on', row.dataset.mode === marked);
    });
  }

  // The rows of a menu that can be chosen: a picker hides those that the
  // inspected file does not have, and the menu of a tab has some that are off.
  const pickerRows = menu => Array.from(menu.querySelectorAll('button')).filter(row => !row.hidden && !row.disabled);

  // Whether the menu of the picker is open.
  const pickerIsOpen = () => !!item && !item.el.pickerMenu.hidden;

  // Puts the cursor of the menu on `row`, and takes it off the others.
  function pointAtPickerRow(menu, row) {
    menu.querySelectorAll('button').forEach(other => other.classList.toggle('at', other === row));
  }

  // Opens the menu under the picker's button, with its cursor on the row
  // that is chosen. The menu goes to the right from the button's left edge
  // and, where the inspector has no room for that, to the left from its
  // right edge.
  function openPicker() {
    if (!item || isDir(item.row)) return;
    closePicker();
    const menu = item.el.pickerMenu;
    menu.hidden = false;
    menu.classList.remove('at-end');
    const view = menu.closest('.cmd-view').getBoundingClientRect();
    menu.classList.toggle('at-end', menu.getBoundingClientRect().right > view.right);
    item.el.pickerButton.setAttribute('aria-expanded', 'true');
    const rows = pickerRows(menu);
    pointAtPickerRow(menu, rows.find(row => row.classList.contains('on')) || rows[0]);
  }

  // Closes the menu that is open, in whichever panel: the one of how a file is
  // shown, the two of the filter, and the one of a tab.
  function closePicker() {
    panels.forEach(p => {
      p.el.tabMenu.hidden = true;
      p.el.pickerMenu.hidden = true;
      p.el.pickerButton.setAttribute('aria-expanded', 'false');
      p.el.filterUseMenu.hidden = true;
      p.el.filterUseButton.setAttribute('aria-expanded', 'false');
      p.el.filterKindMenu.hidden = true;
      p.el.filterKindButton.setAttribute('aria-expanded', 'false');
    });
  }

  // A key pressed while the `menu` of a picker is open. Returns whether the
  // menu used it: the arrows move its cursor, Enter gives the row under it
  // to `choose`, and Esc closes the menu with nothing chosen.
  function pickerKey(e, menu, choose) {
    if (e.metaKey || e.ctrlKey || e.altKey) return false;
    const rows = pickerRows(menu);
    const at = rows.findIndex(row => row.classList.contains('at'));
    if (e.key === 'Escape') closePicker();
    else if (e.key === 'ArrowDown') pointAtPickerRow(menu, rows[Math.min(at + 1, rows.length - 1)]);
    else if (e.key === 'ArrowUp') pointAtPickerRow(menu, rows[Math.max(at - 1, 0)]);
    else if (e.key === 'Enter') {
      closePicker();
      if (rows[at]) choose(rows[at]);
    } else return false;
    return true;
  }

  // Edits the file as it is shown: its text in raw, its bytes in hex.
  function beginEdit(it) {
    if (!canEdit(it) || it.edit || it.hexEdit) return;
    if (it.mode === 'raw') editFile(it);
    else editBytes(it);
  }

  // The key E. Before the item under the cursor is shown the key is
  // remembered, as a mode key is.
  function startEdit() {
    const p = panels[other(inspectorSide)];
    if (!item || !item.ready || item.row !== p.rows[p.cursor]) {
      wantedKey = 'e';
      wantedRow = p.rows[p.cursor];
      return;
    }
    beginEdit(item);
  }

  // The Edit button: it edits, and pressed while the file is edited it
  // leaves the edit as Esc does.
  function toggleEdit() {
    const it = item;
    if (it && it.edit) escapeEdit(it);
    else if (it && it.hexEdit) escapeHexEdit(it);
    else if (it) beginEdit(it);
  }

  // Read the next part of the file when the end of what is shown is near.
  async function loadMoreIfNeeded() {
    const it = item;
    if (!it || !it.mode || it.mode === 'info' || it.mode === 'insight' || it.mode === 'follow' || it.mode === 'edit' || isDir(it.row) || readByBrowser(it.mode) || it.loading || it.loaded >= it.size) return;
    const b = it.el.body;
    if (b.scrollTop + b.clientHeight < b.scrollHeight - 400) return;
    it.loading = true;
    const offset = it.loaded;
    const ticket = ++inspector.asked;
    // More of what is shown: the waiting line goes in the foot, under it.
    const d = await ask('file', { path: it.row.path, offset }, inspector, {
      what: it.row.name,
      place: { inFoot: true, put: box => it.el.itemFoot.replaceChildren(box) },
    });
    it.loading = false;
    if (ticket !== inspector.asked || item !== it) return;
    if (d.type === 'error') { it.el.itemFoot.textContent = d.error; return; }
    addPart(it, d);
    if (readByBrowser(it.mode) || it.mode === 'info' || it.mode === 'insight') return;   // switched while the part was read
    if (it.mode === 'markdown') renderMarkdown(it);
    else appendPart(it, it.parts[it.parts.length - 1], offset);
    afterRender(it);
  }

  // ---- the follow view ----

  // Shows the end of the file and then what is added to it, as it is written,
  // until another mode or another item is chosen (src/worker/follow.rs). The
  // answer is one request that stays open; closing it ends the following.
  //
  // The view stays at its end while it is scrolled to its end, so new lines
  // come into sight. Scrolled up it stays where the reader is, and the foot
  // counts the lines that came meanwhile. Text is shown as raw shows it.
  async function followFile(it) {
    const body = it.el.body;
    const pre = document.createElement('pre');
    pre.className = 'cmd-text raw follow';
    it.mode = 'follow';
    lightModes(it);
    body.classList.remove('framed');
    body.replaceChildren(pre);
    const view = it.follow = {
      pre,
      // What the view is made of, oldest first: a piece is the text of one
      // step, or a line of the view's own, with how many lines it holds.
      pieces: [],
      // A character that is cut in two between two steps waits here.
      decoder: new TextDecoder(),
      atEnd: true,
      below: 0,
      size: it.size,
      // When the last step came, by this page's clock, and for how many
      // seconds none has come since, once that is long.
      lastStep: performance.now(),
      silent: 0,
      // Whether the first step has come, and whether the following has ended
      // by itself.
      begun: false,
      ended: false,
    };
    const showFoot = () => { it.el.itemFoot.textContent = followFoot(it.row.name, view); };
    showFoot();
    const ticket = ++inspector.asked;
    const isShown = () => ticket === inspector.asked && item === it && it.mode === 'follow';

    // The steps come five times a second while the disk answers, so a while
    // without one means that it does not.
    const clock = setInterval(() => {
      if (!isShown()) return;
      const since = performance.now() - view.lastStep;
      const silent = since < FOLLOW_SILENT_AFTER ? 0 : Math.floor(since / 1000);
      if (silent !== view.silent) {
        view.silent = silent;
        showFoot();
      }
    }, 250);

    const answer = await ask('follow', { path: it.row.path }, inspector, {
      what: it.row.name,
      // The view says itself when the file does not answer, in its foot.
      after: Infinity,
      onLine: line => {
        if (isShown() && line.type === 'followed') followStep(it, line);
      },
    });
    clearInterval(clock);
    if (!isShown()) return;
    // The following ended by itself: the file cannot be read any more, or the
    // Commander's server went away.
    view.ended = true;
    addFollowLine(it, answer.error);
    it.el.itemFoot.replaceChildren(
      againButton('Follow again', () => { if (item === it && it.mode === 'follow') followFile(it); }),
      document.createTextNode('The following has ended.'));
  }

  // A step of the following (Line::Followed in src/protocol.rs): what was
  // added to the file, and what else happened to it.
  function followStep(it, step) {
    const view = it.follow;
    const first = !view.begun;
    view.begun = true;
    view.lastStep = performance.now();
    view.silent = 0;
    view.size = step.size;
    if (step.change) addFollowLine(it, followChangeInWords(step.change, it.row.name));
    // A file is begun in the first step, and again after it was emptied or
    // replaced: from its start when it is short, and otherwise near its end.
    const begins = first || step.change === 'emptied' || step.change === 'replaced';
    if (begins) {
      view.decoder = new TextDecoder();
      if (step.offset > 0) addFollowLine(it, followSkippedInWords(step.offset));
    }
    if (step.data) {
      const bytes = Uint8Array.from(atob(step.data), c => c.charCodeAt(0));
      const text = view.decoder.decode(bytes, { stream: true });
      if (text) addFollowPiece(it, document.createTextNode(text), text.split('\n').length - 1);
    }
    it.el.itemFoot.textContent = followFoot(it.row.name, view);
  }

  // A line of the view's own among the file's lines: `words` between dashes.
  function addFollowLine(it, words) {
    const line = document.createElement('span');
    line.className = 'cmd-follow-line';
    line.textContent = '— ' + words + ' —';
    addFollowPiece(it, line, 1);
  }

  // Puts `node`, which holds `lines` lines, at the end of the view, lets go
  // of the oldest pieces when the view holds more than it keeps, and stays at
  // the end when the view was there.
  function addFollowPiece(it, node, lines) {
    const view = it.follow, body = it.el.body;
    view.pre.append(node);
    view.pieces.push({ node, lines });
    if (!view.atEnd) view.below += lines;
    const letGo = piecesToLetGo(view.pieces.map(piece => piece.lines), FOLLOW_KEEPS);
    if (letGo) {
      // What is let go is above what the reader looks at, so the view is
      // moved up by its height and the lines in sight stay where they are.
      const heightBefore = body.scrollHeight;
      view.pieces.splice(0, letGo).forEach(piece => piece.node.remove());
      if (!view.atEnd) body.scrollTop -= heightBefore - body.scrollHeight;
    }
    if (view.atEnd) body.scrollTop = body.scrollHeight;
  }

  // The reader scrolled the follow view: at its end it follows again.
  function followScrolled() {
    const it = item;
    if (!it || it.mode !== 'follow') return;
    const view = it.follow, body = it.el.body;
    view.atEnd = body.scrollTop + body.clientHeight >= body.scrollHeight - 4;
    if (view.atEnd) view.below = 0;
    if (view.begun && !view.ended) it.el.itemFoot.textContent = followFoot(it.row.name, view);
  }

  // ---- the edit view ----

  const SAVE_KEY = saveKeyName(navigator.userAgent);

  // The request of a save is held apart from the inspector's own, so that
  // nothing the inspector asks for closes it: a save that is cut off may
  // leave the file half written.
  const saver = { request: null, waiting: false, place: { inFoot: true, put: () => {} } };

  // Shows the file as text that can be changed, in a text field that takes the
  // place of raw and takes the keyboard (src/worker/read_text.rs). Saving
  // writes the whole text back (src/worker/save.rs). `place` says where the
  // field opens ({ top, caret }); without it, it opens where raw is.
  //
  // The keys of the field: the save key saves, Tab types a tab, and Esc
  // leaves. With changes that are not saved, the first Esc only says so, and
  // the second discards them.
  //
  // The view is left by Esc or the Edit button, which go back to raw, by
  // another mode, or by hiding the inspector;
  // moving the cursor in the file panel does not leave it. While there are
  // changes that are not saved, another mode and hiding the inspector are
  // refused, and closing the page asks first. Leaving reads the file again,
  // so every other mode shows what is on the disk now.
  async function editFile(it, place) {
    // A text that is being edited is not read again over what was typed.
    if (it.edit) return;
    const body = it.el.body, foot = it.el.itemFoot;
    stop(inspector);
    foot.classList.remove('err');
    // Raw stays as it is shown until the text has come: the waiting line
    // goes in the foot, under it.
    const ticket = ++inspector.asked;
    const answer = await ask('text', { path: it.row.path }, inspector, {
      what: it.row.name,
      place: { inFoot: true, put: box => foot.replaceChildren(box) },
    });
    if (ticket !== inspector.asked || item !== it || it.edit || (it.mode !== 'raw' && it.mode !== 'edit')) return;
    if (answer.type === 'error') {
      // The file stays as it is shown, and the foot says why it is not edited.
      foot.classList.add('err');
      foot.textContent = withNameForPath(answer.error, it.row.path, it.row.name);
      return;
    }
    // Where raw is scrolled to now, when raw is what the field takes the
    // place of.
    if (!place) place = placeInRaw(it);
    it.mode = 'edit';
    const field = document.createElement('textarea');
    field.className = 'cmd-edit';
    field.spellcheck = false;
    field.setAttribute('autocapitalize', 'off');
    field.setAttribute('autocomplete', 'off');
    field.setAttribute('autocorrect', 'off');
    field.setAttribute('aria-label', 'The text of ' + it.row.name);
    const clean = textForEditing(answer.text);
    field.value = clean;
    it.edit = {
      field,
      // The text as it is on the disk, as the field holds it; the text is
      // changed when the field holds something else.
      clean,
      // Which version of the file that is: a save says so, and is refused
      // when the file is another one by then.
      version: answer.version,
      ending: lineEndingOf(answer.text),
      saving: false,
      saved: null,
      // What the last save was refused with, when the file had been changed
      // on the disk; null otherwise.
      conflict: null,
      // Whether Esc was pressed once with changes that are not saved.
      warned: false,
    };
    it.size = answer.version.size;
    field.addEventListener('input', () => {
      it.edit.warned = false;
      it.edit.conflict = null;
      showEditFoot(it);
    });
    body.classList.add('framed');
    body.replaceChildren(field);
    setActive(inspectorSide);
    field.focus();
    // The field opens where raw was scrolled to, with the caret in the first
    // line that is seen, so that typing does not jump to the top of the file.
    let caret = 0;
    if (place && place.caret !== undefined) caret = Math.min(place.caret, clean.length);
    else if (place && place.offset !== null) caret = offsetForEditing(answer.text, place.offset);
    field.setSelectionRange(caret, caret);
    field.scrollTop = place ? place.top : 0;
    lightModes(it);
    showEditFoot(it);
  }

  // Whether the edit view of `it` holds text that is not on the disk.
  const editIsChanged = it => !!it.edit && it.edit.field.value !== it.edit.clean;

  // The foot of the edit view: where the text stands, and a button that
  // saves. `failure` is what a save that failed said.
  function showEditFoot(it, failure) {
    const view = it.edit, foot = it.el.itemFoot;
    const save = againButton('Save', () => saveEdit(it, false));
    save.disabled = view.saving || !editIsChanged(it);
    foot.classList.toggle('err', !!failure);
    // A button of a foot stands at its right, and before its words in the
    // page, so that long words are cut off and the button is not pushed out.
    foot.replaceChildren(save, document.createTextNode(failure || editFoot({
      size: it.size,
      ending: view.ending,
      changed: editIsChanged(it),
      saving: view.saving,
      saved: view.saved,
      saveKey: SAVE_KEY,
    })));
  }

  // Whether the inspector holds text that is not saved, or a save on its
  // way. It then keeps what it shows, and says why in its foot.
  function keptByUnsavedEdit() {
    const it = item;
    if (it && it.hexEdit) {
      const view = it.hexEdit;
      if (!view.saving && !view.changes.size) return false;
      if (!view.saving) showHexFoot(it, unsavedInWords(SAVE_KEY, false));
      return true;
    }
    if (!it || !it.edit || !(it.edit.saving || editIsChanged(it))) return false;
    if (!it.edit.saving) showEditFoot(it, unsavedInWords(SAVE_KEY, true));
    return true;
  }

  // Saves the text of the edit view. With `anyway` the file is written
  // whatever version it is by now.
  async function saveEdit(it, anyway) {
    const view = it.edit;
    if (!view || view.saving || !(anyway || editIsChanged(it))) return;
    const value = view.field.value;
    view.saving = true;
    view.warned = false;
    view.field.readOnly = true;
    showEditFoot(it);
    const params = { path: it.row.path, text: textToSave(value, view.ending) };
    if (!anyway) params.expected = view.version;
    // No waiting line with a Stop button: a save is not cut off.
    const answer = await ask('save', params, saver, { what: it.row.name, after: Infinity });
    view.saving = false;
    view.field.readOnly = false;
    if (item !== it || it.edit !== view) return;
    if (answer.type === 'saved') {
      view.clean = value;
      view.version = answer.version;
      view.conflict = null;
      view.saved = { at: timeOfDay(new Date()), written: answer.written };
      it.size = answer.version.size;
      showEditFoot(it);
      // The list that shows the file shows its new size and date.
      const directory = it.row.path.replace(/\/[^/]*$/, '') || '/';
      panels.forEach((p, side) => { if (side !== inspectorSide && p.path === directory) reloadPanel(p); });
    } else if (answer.kind === 'changed_meanwhile') {
      view.conflict = answer.error;
      const foot = it.el.itemFoot;
      foot.classList.add('err');
      foot.replaceChildren(
        againButton('Save anyway', () => saveEdit(it, true)),
        againButton('Load from the disk', () => { if (item === it && it.edit === view) reopenEdit(it); }),
        document.createTextNode(withNameForPath(answer.error, it.row.path, it.row.name)));
    } else {
      showEditFoot(it, withNameForPath(answer.error, it.row.path, it.row.name));
    }
  }

  // Reads the file again into the edit view, over what was typed.
  function reopenEdit(it) {
    const field = it.edit.field;
    it.edit = null;
    editFile(it, { top: field.scrollTop, caret: field.selectionStart });
  }

  // Leaves the edit view for another mode. The file is read again first: what
  // the inspector had read of it before the edit is not what is on the disk
  // after a save. The mode is chosen once the file is read, as a mode key
  // pressed early is. The keyboard stays in the panel it is in: after Esc
  // that is the inspector, where the file is read on.
  function leaveEditFor(it, mode) {
    const key = MEDIA.includes(mode) ? MEDIA_KEY : Object.keys(MODES).find(k => MODES[k] === mode);
    const view = it.edit;
    it.edit = null;
    it.el.itemFoot.classList.remove('err');
    scrollToCarry = { path: it.row.path, mode: 'raw', top: view.field.scrollTop };
    view.field.blur();
    wantedKey = key || null;
    wantedRow = key ? it.row : null;
    loadItem(it.row);
  }

  // A key pressed in the field of the edit view. Returns whether it was
  // used; every other key is the field's.
  function editKey(e) {
    const it = item, view = it.edit;
    if (e.isComposing) return false;
    if (isSaveKey(e)) {
      saveEdit(it, false);
      return true;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return false;
    if (e.key === 'Tab' && !e.shiftKey) {
      // Typed as a character would be, so that the field's undo takes it back.
      if (!view.field.readOnly && !document.execCommand('insertText', false, '\t')) {
        view.field.setRangeText('\t', view.field.selectionStart, view.field.selectionEnd, 'end');
        view.field.dispatchEvent(new Event('input'));
      }
      return true;
    }
    if (e.key === 'Escape') {
      // A key that is held down leaves once, and discards nothing.
      if (!e.repeat) escapeEdit(it);
      return true;
    }
    return false;
  }

  // Esc in the field, or the Edit button pressed again: back to raw. With
  // changes that are not saved the first time only says so.
  function escapeEdit(it) {
    const view = it.edit;
    if (view.saving) return;
    if (editIsChanged(it) && !view.warned) {
      view.warned = true;
      showEditFoot(it, unsavedInWords(SAVE_KEY, true));
    } else {
      leaveEditFor(it, 'raw');
    }
  }

  // ---- the hex edit view ----

  // Edits the bytes of the file over its hex view: a cursor stands on a byte,
  // and what is typed is written over bytes. Nothing is put in between and
  // nothing is taken out, so the file keeps its length. The changed bytes are
  // kept beside the view and drawn over it, in a layer of their own, until
  // they are saved (src/worker/patch.rs); the hex view under them stays what
  // is on the disk, so discarding is taking the layer away.
  //
  // The keys, while the keyboard is in the inspector: the arrows, PageUp,
  // PageDown, Home and End move the cursor; Tab goes between the digits and
  // the text beside them; among the digits 0-9 and a-f write a digit, and in
  // the text a character of ASCII writes its byte; Backspace steps back and
  // takes the change of that byte back; the save key saves, Cmd/Ctrl + Z
  // takes the last change back, and Esc leaves, as it does a text that is
  // edited. A click puts the cursor on a byte.
  function editBytes(it) {
    if (it.hexEdit || it.mode !== 'hex' || !it.loaded) return;
    // Parts read from different versions of the file do not belong together:
    // the file is read again, and can be edited then.
    if (it.mixed) return showBytesAgain(it);
    const body = it.el.body;
    const layer = document.createElement('div');
    layer.className = 'cmd-hexedit';
    const box = name => {
      const element = document.createElement('div');
      element.className = name;
      layer.append(element);
      return element;
    };
    it.hexEdit = {
      layer,
      // The place of the byte under the cursor, which of its two digits is
      // written next, and whether the digits or the text take what is typed.
      cursor: firstByteSeen(it), nibble: 0, side: 'hex',
      // The bytes that differ from the disk: place -> value. And what is
      // drawn over the view for each: place -> [over the digits, over the text].
      changes: new Map(), marks: new Map(),
      // The changes in the order they were made, each { offset, before }
      // with the value before it (undefined: as on the disk).
      undo: [],
      saving: false, saved: null,
      // Whether Esc was pressed once with changes that are not saved.
      warned: false,
      overDigits: box('cmd-hexcursor'), overText: box('cmd-hexcursor'), underDigit: box('cmd-hexnibble'),
    };
    body.classList.add('hexedit');
    body.append(layer);
    setActive(inspectorSide);
    lightModes(it);
    showHexCursor(it, false);
    showHexFoot(it);
  }

  // The part of `it` that holds the byte at `offset`: { index, start }, its
  // number and the place of its first byte. Every part but the last holds a
  // whole number of rows.
  function partOf(it, offset) {
    let start = 0;
    for (let index = 0; index < it.parts.length; index++) {
      if (offset < start + it.parts[index].length) return { index, start };
      start += it.parts[index].length;
    }
    return null;
  }

  // The byte at `offset` as it is on the disk.
  function byteOnDisk(it, offset) {
    const part = partOf(it, offset);
    return it.parts[part.index][offset - part.start];
  }

  // The byte at `offset` as it would be saved.
  function byteNow(it, offset) {
    const changes = it.hexEdit.changes;
    return changes.has(offset) ? changes.get(offset) : byteOnDisk(it, offset);
  }

  // Where in the inspector's body the byte at `offset` is drawn, among the
  // digits ('hex') or in the text ('text'): { left, top, width, height } in
  // pixels from the corner of what the body scrolls. The hex view is one text
  // node for each part, so the browser is asked where those characters are.
  function cellOf(it, offset, side) {
    const body = it.el.body, pre = body.firstChild;
    const part = partOf(it, offset);
    const inPart = offset - part.start;
    const column = side === 'hex' ? hexColumnOf(inPart % 16) : textColumnOf(inPart % 16);
    const begins = Math.floor(inPart / 16) * HEX_ROW_LENGTH + column;
    const range = document.createRange();
    range.setStart(pre.childNodes[part.index], begins);
    range.setEnd(pre.childNodes[part.index], begins + (side === 'hex' ? 2 : 1));
    const drawn = range.getBoundingClientRect(), frame = body.getBoundingClientRect();
    return {
      left: drawn.left - frame.left - body.clientLeft + body.scrollLeft,
      top: drawn.top - frame.top - body.clientTop + body.scrollTop,
      width: drawn.width,
      height: drawn.height,
    };
  }

  // Puts an element of the layer where `cell` is.
  function putOver(element, cell) {
    element.style.left = cell.left + 'px';
    element.style.top = cell.top + 'px';
    element.style.width = cell.width + 'px';
    element.style.height = cell.height + 'px';
    element.style.lineHeight = cell.height + 'px';
  }

  // The place of the first byte of the first row that is seen.
  function firstByteSeen(it) {
    const body = it.el.body, pre = body.firstChild;
    if (body.scrollTop === 0) return 0;
    const place = textPlaceAt(pre.getBoundingClientRect().left + 1, body.getBoundingClientRect().top + 8);
    if (!place || place.node.parentNode !== pre) return 0;
    const index = Array.prototype.indexOf.call(pre.childNodes, place.node);
    let start = 0;
    for (let earlier = 0; earlier < index; earlier++) start += it.parts[earlier].length;
    return Math.min(it.loaded - 1, start + Math.floor(place.offset / HEX_ROW_LENGTH) * 16);
  }

  // Draws the cursor: a box over the digits of its byte and one over its
  // character, the one that takes what is typed framed, and a line under the
  // digit that is written next. With `intoView` the body is scrolled so that
  // the cursor is seen.
  function showHexCursor(it, intoView) {
    const view = it.hexEdit, body = it.el.body;
    const digits = cellOf(it, view.cursor, 'hex'), character = cellOf(it, view.cursor, 'text');
    putOver(view.overDigits, digits);
    putOver(view.overText, character);
    view.overDigits.classList.toggle('active', view.side === 'hex');
    view.overText.classList.toggle('active', view.side === 'text');
    view.underDigit.hidden = view.side !== 'hex';
    putOver(view.underDigit, {
      left: digits.left + view.nibble * digits.width / 2, top: digits.top, width: digits.width / 2, height: digits.height,
    });
    if (!intoView) return;
    const margin = 10;
    if (digits.top < body.scrollTop + margin) body.scrollTop = digits.top - margin;
    else if (digits.top + digits.height > body.scrollTop + body.clientHeight - margin) {
      body.scrollTop = digits.top + digits.height - body.clientHeight + margin;
    }
    // Sideways too, in a panel too narrow for a whole row: the side that is
    // typed into is the one to see.
    const typedInto = view.side === 'hex' ? digits : character;
    const right = typedInto.left + typedInto.width;
    // What is seen without scrolling sideways is shown so: the row's place
    // at its left is seen then too.
    if (right <= body.clientWidth - margin) body.scrollLeft = 0;
    else if (right > body.scrollLeft + body.clientWidth - margin) body.scrollLeft = right - body.clientWidth + margin;
    else if (typedInto.left < body.scrollLeft + margin) body.scrollLeft = typedInto.left - margin;
  }

  // Draws the byte at `offset` over the view as it would be saved, or takes
  // that away when the byte is as on the disk.
  function markByte(it, offset) {
    const view = it.hexEdit;
    (view.marks.get(offset) || []).forEach(element => element.remove());
    view.marks.delete(offset);
    if (!view.changes.has(offset)) return;
    const value = view.changes.get(offset);
    const over = (side, text) => {
      const element = document.createElement('div');
      element.className = 'cmd-hexmark';
      element.textContent = text;
      putOver(element, cellOf(it, offset, side));
      // Under the cursor's boxes, which are the first of the layer's.
      view.layer.prepend(element);
      return element;
    };
    view.marks.set(offset, [over('hex', value.toString(16).padStart(2, '0')), over('text', byteAsCharacter(value))]);
  }

  // Gives the byte at `offset` the value `value`. `remembered` says whether
  // Cmd/Ctrl + Z can take it back.
  function setByte(it, offset, value, remembered) {
    const view = it.hexEdit;
    const before = view.changes.get(offset);
    if (value === byteNow(it, offset)) return;
    if (remembered) view.undo.push({ offset, before });
    if (value === byteOnDisk(it, offset)) view.changes.delete(offset);
    else view.changes.set(offset, value);
    view.warned = false;
    markByte(it, offset);
  }

  // Takes the last change back, and puts the cursor on its byte.
  function undoByte(it) {
    const view = it.hexEdit;
    const last = view.undo.pop();
    if (!last) return;
    setByte(it, last.offset, last.before === undefined ? byteOnDisk(it, last.offset) : last.before, false);
    view.cursor = last.offset;
    view.nibble = 0;
  }

  // The foot of the hex edit view: the byte under the cursor, where the
  // changes stand, and a button that saves. `failure` is what a save that
  // failed said.
  function showHexFoot(it, failure) {
    const view = it.hexEdit, foot = it.el.itemFoot;
    const save = againButton('Save', () => saveBytes(it, false));
    save.disabled = view.saving || !view.changes.size;
    foot.classList.toggle('err', !!failure);
    foot.replaceChildren(save, document.createTextNode(failure || hexEditFoot({
      offset: view.cursor,
      value: byteNow(it, view.cursor),
      changed: view.changes.size,
      saving: view.saving,
      saved: view.saved,
      saveKey: SAVE_KEY,
    })));
  }

  // A key pressed while the bytes are edited. Returns whether it was used;
  // a key with a modifier that is not used is the browser's.
  function hexEditKey(e) {
    const it = item, view = it.hexEdit;
    if (isSaveKey(e)) { saveBytes(it, false); return true; }
    const withCommand = (e.metaKey || e.ctrlKey) && !e.altKey;
    if (withCommand && !e.shiftKey && e.key.toLowerCase() === 'z') {
      if (!view.saving) { undoByte(it); showHexCursor(it, true); showHexFoot(it); }
      return true;
    }
    // The first byte, and the last one of what is read: more is read when the
    // cursor comes there, so in a long file the key is pressed again.
    const end = endOfKey(e);
    if (end && !e.isComposing) {
      if (!view.saving) {
        view.cursor = end === 'top' ? 0 : it.loaded - 1;
        view.nibble = 0;
        showHexCursor(it, true);
        showHexFoot(it);
      }
      return true;
    }
    // A page up or down is PageUp or PageDown, whichever keys ask for it.
    const paged = pageOfKey(e);
    const moveKey = paged === 'up' ? 'PageUp' : paged === 'down' ? 'PageDown' : e.key;
    if (e.metaKey || e.ctrlKey || (e.altKey && !paged) || e.isComposing) return false;
    // A key that is held down leaves once, and discards nothing.
    if (e.key === 'Escape') { if (!e.repeat) escapeHexEdit(it); return true; }
    // Nothing moves and nothing is written while a save is on its way.
    if (view.saving) return true;
    const last = it.loaded - 1;
    // How many rows are seen, less one, for PageUp and PageDown.
    const rowHeight = it.el.body.firstChild.getBoundingClientRect().height / Math.ceil(it.loaded / 16);
    const page = Math.max(1, Math.floor(it.el.body.clientHeight / rowHeight) - 1) * 16;
    const rowStart = view.cursor - view.cursor % 16;
    const moves = {
      ArrowLeft: view.cursor - 1, ArrowRight: view.cursor + 1, ArrowUp: view.cursor - 16, ArrowDown: view.cursor + 16,
      PageUp: view.cursor - page, PageDown: view.cursor + page, Home: rowStart, End: rowStart + 15,
    };
    const digit = view.side === 'hex' && /^[0-9a-fA-F]$/.test(e.key) ? parseInt(e.key, 16) : null;
    const character = view.side === 'text' && e.key.length === 1 ? e.key.charCodeAt(0) : null;
    if (moveKey in moves) {
      // A move past either end of what is read stays on the row it is on.
      let to = moves[moveKey];
      if (to < 0) to = moveKey === 'ArrowLeft' ? 0 : view.cursor % 16;
      if (to > last) to = moveKey === 'ArrowRight' || moveKey === 'End' ? last : view.cursor;
      view.cursor = to;
      view.nibble = 0;
    } else if (e.key === 'Tab') {
      view.side = view.side === 'hex' ? 'text' : 'hex';
      view.nibble = 0;
    } else if (e.key === 'Backspace') {
      // Half a byte that was typed is taken back where it is; otherwise the
      // byte before the cursor.
      if (view.nibble === 0 && view.cursor > 0) view.cursor -= 1;
      view.nibble = 0;
      setByte(it, view.cursor, byteOnDisk(it, view.cursor), true);
    } else if (digit !== null) {
      setByte(it, view.cursor, withNibble(byteNow(it, view.cursor), digit, view.nibble), true);
      if (view.nibble === 0) view.nibble = 1;
      else { view.nibble = 0; view.cursor = Math.min(last, view.cursor + 1); }
    } else if (character !== null && character >= 0x20 && character < 0x7f) {
      setByte(it, view.cursor, character, true);
      view.cursor = Math.min(last, view.cursor + 1);
    } else {
      // A character that writes nothing is not the page's either: Space
      // would hide the inspector.
      return e.key.length === 1;
    }
    showHexCursor(it, true);
    showHexFoot(it);
    return true;
  }

  // A click in the body puts the cursor on the byte that is clicked, among
  // the digits or in the text.
  function hexEditMouseDown(e) {
    const it = item;
    if (!it || !it.hexEdit || e.button !== 0 || e.currentTarget !== it.el.body || it.hexEdit.saving) return;
    const pre = it.el.body.firstChild;
    const place = textPlaceAt(e.clientX, e.clientY);
    if (!place || place.node.parentNode !== pre) return;
    const hit = byteAtHexColumn(place.offset % HEX_ROW_LENGTH);
    if (!hit) return;
    const index = Array.prototype.indexOf.call(pre.childNodes, place.node);
    let start = 0;
    for (let earlier = 0; earlier < index; earlier++) start += it.parts[earlier].length;
    const offset = start + Math.floor(place.offset / HEX_ROW_LENGTH) * 16 + hit.index;
    if (offset >= it.loaded) return;
    const view = it.hexEdit;
    view.cursor = offset;
    view.side = hit.side;
    view.nibble = hit.nibble;
    showHexCursor(it, false);
    showHexFoot(it);
  }

  // Saves the changed bytes. With `anyway` they are written whatever version
  // the file is by now.
  async function saveBytes(it, anyway) {
    const view = it.hexEdit;
    if (!view || view.saving || !view.changes.size) return;
    // Nothing is typed while the save is on its way, so these are the changes.
    const changes = new Map(view.changes);
    view.saving = true;
    view.warned = false;
    showHexFoot(it);
    const params = { path: it.row.path, changes: runsOfBytes(changes) };
    if (!anyway) params.expected = it.version;
    // No waiting line with a Stop button: a save is not cut off.
    const answer = await ask('patch', params, saver, { what: it.row.name, after: Infinity });
    view.saving = false;
    if (item !== it || it.hexEdit !== view) return;
    if (answer.type === 'saved') {
      it.version = answer.version;
      takeAsSaved(it, changes);
      view.saved = { at: timeOfDay(new Date()) };
      showHexFoot(it);
      // The list that shows the file shows its new date.
      const directory = it.row.path.replace(/\/[^/]*$/, '') || '/';
      panels.forEach((p, side) => { if (side !== inspectorSide && p.path === directory) reloadPanel(p); });
    } else if (answer.kind === 'changed_meanwhile') {
      const foot = it.el.itemFoot;
      foot.classList.add('err');
      foot.replaceChildren(
        againButton('Save anyway', () => saveBytes(it, true)),
        againButton('Load from the disk', () => { if (item === it && it.hexEdit === view) { endHexEdit(it); showBytesAgain(it); } }),
        document.createTextNode(withNameForPath(answer.error, it.row.path, it.row.name)));
    } else {
      showHexFoot(it, withNameForPath(answer.error, it.row.path, it.row.name));
    }
  }

  // The changes that were saved are what is on the disk now: they go into
  // the bytes that were read and into the hex view, a part at a time, and
  // out of the layer over it.
  function takeAsSaved(it, changes) {
    const view = it.hexEdit, pre = it.el.body.firstChild;
    const touched = new Map();
    changes.forEach((value, offset) => {
      const part = partOf(it, offset);
      it.parts[part.index][offset - part.start] = value;
      touched.set(part.index, part.start);
    });
    touched.forEach((start, index) => { pre.childNodes[index].data = hexRows(it.parts[index], start); });
    view.changes.clear();
    view.marks.forEach(elements => elements.forEach(element => element.remove()));
    view.marks.clear();
    view.undo = [];
    showHexCursor(it, false);
  }

  // Esc, or the Edit button pressed again: back to the hex view. With
  // changes that are not saved the first time only says so.
  function escapeHexEdit(it) {
    const view = it.hexEdit;
    if (view.saving) return;
    if (view.changes.size && !view.warned) {
      view.warned = true;
      showHexFoot(it, unsavedInWords(SAVE_KEY, false));
    } else {
      endHexEdit(it);
    }
  }

  // Ends the editing of the bytes: the layer goes, with the changes that
  // were not saved. The hex view stays, and holds what was saved, and the
  // keyboard stays in the panel it is in.
  function endHexEdit(it) {
    const view = it.hexEdit;
    it.hexEdit = null;
    view.layer.remove();
    it.el.body.classList.remove('hexedit');
    lightModes(it);
    afterRender(it);
  }

  // Reads the file again and shows it in hex, scrolled to where it is now.
  function showBytesAgain(it) {
    scrollToCarry = { path: it.row.path, mode: 'hex', top: it.el.body.scrollTop };
    wantedKey = Object.keys(MODES).find(key => MODES[key] === 'hex');
    wantedRow = it.row;
    loadItem(it.row);
  }

  // Closing the page, or loading it again, asks first while text is not saved.
  window.addEventListener('beforeunload', event => {
    const hexView = item && item.hexEdit;
    if ((item && item.edit && (item.edit.saving || editIsChanged(item))) || (hexView && (hexView.saving || hexView.changes.size))) {
      event.preventDefault();
      event.returnValue = '';
    }
  });

  // The settings at the top of some files, between two lines of '---', are no
  // markdown: they are shown as the code they are.
  function frontMatterAsCode(text) {
    return text.replace(/^---\r?\n([\s\S]*?)\r?\n---[ \t]*(\r?\n|$)/, '~~~~yaml\n$1\n~~~~\n\n');
  }

  // The address of an image on this disk that a markdown file refers to, or
  // null for one that is elsewhere.
  function localImage(file, src) {
    if (/^data:image\//i.test(src)) return src;
    const base = 'http://disk' + file.split('/').map(encodeURIComponent).join('/');
    let url;
    try { url = new URL(src, base); } catch (e) { return null; }
    return src && url.origin === 'http://disk' ? BASE + '/files' + url.pathname : null;
  }

  // A file may come from anyone's repository, so showing it must not reach
  // out: no remote image is fetched (its name is shown), and only web links
  // can be followed.
  function renderMarkdown(it) {
    const decoder = new TextDecoder();
    const text = it.parts.map(b => decoder.decode(b, { stream: true })).join('') + decoder.decode();
    // The lines of the file, for the foot.
    it.lines = linesCounted({ breaks: 0, open: false }, text);
    if (!window.marked || !window.DOMPurify) {
      it.el.body.replaceChildren(note('The markdown viewer could not be loaded. Use raw.'));
      return;
    }
    const html = DOMPurify.sanitize(marked.parse(frontMatterAsCode(text), { gfm: true }), {
      FORBID_TAGS: ['style', 'form', 'button', 'svg', 'math', 'video', 'audio', 'picture', 'source', 'track'],
      FORBID_ATTR: ['style', 'id', 'name', 'background', 'srcset', 'poster'],
    });
    // Changed in a document that is never shown, which loads nothing: in this
    // one an <img> starts loading when it is made.
    const doc = new DOMParser().parseFromString(html, 'text/html');
    doc.querySelectorAll('img').forEach(img => {
      const src = localImage(it.row.path, img.getAttribute('src') || '');
      const name = '[image: ' + (img.getAttribute('alt') || img.getAttribute('src') || '') + ']';
      if (src) {
        img.setAttribute('src', src);
        img.addEventListener('error', () => img.replaceWith(span('cmd-note', name)));
        // An image that has come makes the text taller.
        img.addEventListener('load', fileScrolled);
      } else {
        img.replaceWith(span('cmd-note', name));
      }
    });
    doc.querySelectorAll('a').forEach(a => {
      const href = a.getAttribute('href') || '';
      if (/^https?:\/\//i.test(href)) { a.target = '_blank'; a.rel = 'noopener noreferrer'; }
      else { a.removeAttribute('href'); if (href) a.title = href; }
    });
    // Of the classes only a code block's language is used: the others would
    // pick up this page's own styles.
    doc.querySelectorAll('[class]').forEach(e => {
      const language = e.matches('pre > code') && (/(?:^|\s)language-(\S+)/.exec(e.className) || [])[1];
      if (!e.matches('.cmd-note')) e.removeAttribute('class');
      if (language && window.hljs && hljs.getLanguage(language)) {
        e.innerHTML = hljs.highlight(e.textContent, { language }).value;
      }
    });
    const div = document.createElement('div');
    div.className = 'cmd-md';
    div.append(...doc.body.childNodes);
    it.el.body.replaceChildren(div);
  }

  function fileUrl(path) {
    return BASE + '/files' + path.split('/').map(encodeURIComponent).join('/');
  }

  function showMedia(it) {
    const { mode, el } = it;
    const media = document.createElement(mode === 'image' ? 'img' : mode);
    const current = () => item === it && it.mode === mode && media.isConnected;
    media.addEventListener(mode === 'image' ? 'load' : 'loadedmetadata', () => {
      if (!current()) return;
      const width = media.naturalWidth || media.videoWidth, height = media.naturalHeight || media.videoHeight;
      el.itemFoot.textContent += (width ? ' — ' + width + ' × ' + height + ' pixels' : '') +
        (Number.isFinite(media.duration) ? ' — ' + formatDuration(media.duration) : '');
    });
    media.addEventListener('error', async () => {
      if (!current()) return;
      const why = await whyNotRead(it);
      // The waiting line may have taken the player's place, so `current` no longer holds.
      if (item === it && it.mode === mode) el.body.replaceChildren(note(why || 'This browser cannot show the file as ' + mode + '. Raw and hex show its bytes.'));
    });
    if (mode === 'image') {
      media.alt = it.row.name;
      media.title = 'Show on the full screen';
      media.addEventListener('click', () => openViewer(panels[other(inspectorSide)], it.row));
    }
    else { media.controls = true; media.preload = 'metadata'; }
    media.src = fileUrl(it.row.path);
    const div = document.createElement('div');
    div.className = 'cmd-media';
    div.append(media);
    if (mode !== 'image') div.append(autoplaySwitch(), playKeyHint());
    el.body.replaceChildren(div);
    if (mode !== 'image' && autoplay()) media.play().catch(() => {});
  }

  // Why the inspected file cannot be read, by asking for its first part once,
  // as the inspector's request: the error the answer gives, or null when there
  // is none (the file reads, and it is the browser that cannot show it), when
  // the reader stopped the request, or when the inspector moved on.
  async function whyNotRead(it) {
    const ticket = ++inspector.asked;
    const answer = await ask('file', { path: it.row.path, offset: 0 }, inspector, { what: it.row.name });
    if (ticket !== inspector.asked || answer.kind === 'stopped') return null;
    return answer.type === 'error' ? answer.error : null;
  }

  function formatDuration(seconds) {
    const s = Math.round(seconds), p = n => String(n).padStart(2, '0');
    const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60;
    return (h ? h + ':' + p(m) : m) + ':' + p(s % 60);
  }

  // Whether a sound or a video starts when it is inspected. On until it is
  // turned off; remembered in this browser.
  function autoplay() {
    try { return localStorage.getItem(AUTOPLAY_KEY) !== '0'; } catch (e) { return true; }
  }

  function autoplaySwitch() {
    const label = document.createElement('label'), box = document.createElement('input');
    label.title = 'Start a sound or a video when it is inspected';
    box.type = 'checkbox';
    box.checked = autoplay();
    box.addEventListener('change', () => {
      try { localStorage.setItem(AUTOPLAY_KEY, box.checked ? '1' : '0'); } catch (e) {}
      box.blur();   // the keyboard stays with the panels
    });
    label.append(box, 'auto-play');
    return label;
  }

  // The line under a player that tells the key for it.
  function playKeyHint() {
    const hint = document.createElement('span'), key = document.createElement('kbd');
    hint.className = 'cmd-key-hint';
    key.textContent = 'P';
    hint.append(key, ' play, pause');
    return hint;
  }

  function playPause() {
    const media = inspecting() && panels[inspectorSide].el.body.querySelector('audio, video');
    if (!media) return;
    if (media.paused) media.play().catch(() => {});   // 'error' says why
    else media.pause();
  }

  // The file as a web page. The server's answer turns its scripts off and
  // keeps it from loading anything remote (`/files/` with `?page=1`). Keys
  // and clicks inside a frame do not reach this page, so they are handled
  // from here.
  function renderPage(it) {
    const frame = document.createElement('iframe');
    frame.setAttribute('sandbox', 'allow-same-origin');
    frame.title = it.row.name;
    frame.src = fileUrl(it.row.path) + '?page=1';
    frame.addEventListener('load', () => {
      const doc = frame.contentDocument;
      if (!doc) return;
      doc.addEventListener('keydown', onKey);
      doc.addEventListener('mousedown', () => { closePicker(); if (inspecting()) setActive(inspectorSide); });
      doc.addEventListener('click', e => {
        const a = e.target.closest && e.target.closest('a, area');
        const href = a && (a.getAttribute('href') || a.getAttribute('xlink:href'));
        if (!href || href.startsWith('#')) return;
        e.preventDefault();
        if (/^https?:\/\//i.test(href)) window.open(href, '_blank', 'noopener,noreferrer');
      });
    });
    it.el.body.replaceChildren(frame);
  }

  // The file as a web page with its scripts on. The server gives it an address
  // that is another site to the browser, so it can reach neither this page nor
  // the app. Nor can this page reach into it: a click gives it the keyboard,
  // and a click on the files takes it back.
  async function runPage(it) {
    it.el.body.replaceChildren(note('Starting…'));
    const ticket = ++inspector.asked;
    const d = await ask('run', { path: it.row.path }, inspector, { what: it.row.name });
    if (ticket !== inspector.asked || item !== it || it.mode !== 'run') return;
    if (d.type === 'error') {
      it.el.body.classList.remove('framed');
      it.el.body.replaceChildren(note(d.error));
      return;
    }
    const frame = document.createElement('iframe');
    // No camera or microphone here: in a frame the browser would go by what
    // the host's page itself was allowed. In a tab of its own the page has to ask.
    frame.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-forms');
    frame.title = it.row.name;
    frame.src = d.url;
    it.el.body.replaceChildren(frame);
    const tab = document.createElement('a');
    tab.href = d.url;
    tab.target = '_blank';
    tab.rel = 'noopener noreferrer';
    tab.textContent = 'open in a tab';
    tab.title = 'For a page that needs the camera, the microphone or the whole window';
    it.el.itemFoot.replaceChildren('Scripts are on — ', tab);
  }

  // What the keys scroll: the page in the frame, or the inspector itself.
  function scroller() {
    const body = panels[inspectorSide].el.body;
    const frame = body.querySelector('iframe');
    const doc = frame && frame.contentDocument;
    return doc ? doc.scrollingElement || doc.documentElement : body;
  }

  // ---- the Action wizard --------------------------------------------------

  // Shift+Space opens a small box in the middle of the page, with up to three
  // pages: choose what to do with the selected items, read what that would
  // do, and the page where it is started. Its title says where in that path
  // the reader is: "Action", "Action → Copy", "Action → Copy → Confirm".
  // Reveal changes nothing on the disk, so it has no third page: it is started
  // from the second. Delete moves the items to the Trash: its second page
  // counts what would go and says what stands in the way, and only when that
  // is done and nothing does, Next leads to the third, where Enter deletes.
  // Rename has a field for the new name on its second page, and Enter there
  // renames: the name that was typed is what is confirmed. Duplicate has the
  // same page, with a name for the copy in the field already. Swap exchanges the
  // panels, which is undone by doing it again, so it is started from the list,
  // and so is Reload, which only lists a panel again.
  // So is Copy path, which changes only the clipboard; when the browser does
  // not let it, the list says so. Copy and Move take the items to the
  // directory of the other panel: their second page looks at everything that
  // would go and says what it found, and only when nothing stands in the way,
  // Next leads to the third, where Enter starts and a bar shows how far it is.

  // The wizard's pages, in the order Enter goes through them and Esc goes
  // back. Nothing on the first two changes the disk, so they can be stepped
  // through without care; only the last has the button that starts an action
  // that does.
  const WIZARD_STEPS = ['choose', 'review', 'confirm'];

  // The pages the wizard has for a choice.
  function stepsOf(choice) {
    if (choice.atOnce) return WIZARD_STEPS.slice(0, 1);
    return choice.asksFirst ? WIZARD_STEPS : WIZARD_STEPS.slice(0, 2);
  }

  // The names a browser on the Commander's own machine addresses it by.
  const THIS_MACHINE = ['localhost', '127.0.0.1', '[::1]'];

  // The open wizard, or null: what it was opened on (`subject`, the rows, in
  // the directory `origin`), its choices, the one chosen, the step it shows
  // (one of WIZARD_STEPS) and its elements. It holds one request, as a panel
  // holds its own, and `asked` counts them so that a late answer is dropped.
  //   assessing   while the items of a delete are counted
  //   assessment  what the counting found
  //   surveying   while the items of a copy or a move are looked at
  //   survey      what the looking found
  //   running     while an action is done: Reveal, Rename, Duplicate, the move
  //               to the Trash, a copy or a move
  //   total       how many items and bytes a running copy or move has to do,
  //               once it has said so; `progress` is how many are done, and
  //               `samples` are the last moments of it, for the time left
  //   bar         the bar that shows how far a copy or a move is
  //   field, hint the field for the new name of Rename, the name of
  //               Duplicate's copy or the path of Go to, which has the
  //               keyboard while its page shows, and the line under it that
  //               says why what is in it cannot be used
  //   siblings    the names of the items in `origin`, which a new name must
  //               not be one of
  //   symlink     what the page of Create symlink keeps: the places the link
  //               can be put in, the one that is chosen (`into`), how it says
  //               where the item is (`target`), and the name that was offered
  //   failure     what went wrong with the counting or the action
  //   result      what the Trash, the copy or the move answered, when some
  //               items stayed
  //   finished    after a delete, a copy or a move that did not do
  //               everything: the wizard can only be closed, because what it
  //               lists has changed
  //   listing     the panel whose list Sort orders and Reload lists again:
  //               the one with the keyboard, or the one beside the inspector
  //   sortChosen  which of SORT_ORDERS is chosen on the page of Sort
  //   typed       the letters typed on the first page: its list shows only
  //               the actions whose name has them, in that order
  //   asking      while the Commander is asked which apps open the item
  //   openers     what it answered: the app the system has for the item, and
  //               every app there is for it; `openersFailure` when the asking
  //               failed
  //   openChosen  which of the two rows of Open's page is chosen
  //   appChosen   which app is chosen on the page of Open With…
  //   favorites   what the host answered when it was asked for the favorites
  //               (favoritesOf): null while that is asked, and when the asking
  //               failed, which `favoritesFailure` then says
  //   favoriteChosen  which of them is chosen on the page of Favorites, -1
  //               when none is
  //   favoriteTyped   the letters typed on that page, which narrow its list
  //               as `typed` narrows the first page's
  //   favoriteKeysAhead  the keys pressed on that page while the favorites
  //               were still read, in their order; they are done once the
  //               favorites are there, so that keys typed quickly choose
  //               what they would have chosen slowly
  let wizard = null;

  // The text of the last search of this page and its two choices, which the
  // page of Search opens with. Before any search: no text, inside files, as
  // the very characters.
  let lastSearch = { text: '', looksIn: SEARCH_PLACES[0].id, readsAs: SEARCH_READINGS[0].id };
  // How many names the review page lists before it says "and N more".
  const WIZARD_NAMES_SHOWN = 8;

  // What the wizard acts on. In the inspector: the inspected item. In a
  // listing: the selected items, or the one under the cursor when nothing is
  // selected. Never '..'.
  function actionSubject() {
    if (inspectorSide === active) return item && item.row.kind !== 'up' ? [item.row] : [];
    const panel = panels[active];
    const marked = panel.rows.filter(row => row.kind !== 'up' && panel.marks.has(row.name));
    if (marked.length) return marked;
    const underCursor = panel.rows[panel.cursor];
    return underCursor && underCursor.kind !== 'up' ? [underCursor] : [];
  }

  function openWizard() {
    const fromInspector = inspectorSide === active;
    const subject = actionSubject();
    // The directory the items are in, and the one the other panel lists.
    const originPanel = panels[fromInspector ? other(active) : active];
    const origin = originPanel.path;
    let destination = panels[other(active)].path;
    if (inspecting() && !fromInspector) destination = null;   // the inspector is there
    const situation = {
      where: fromInspector ? 'inspector' : 'files',
      count: subject.length,
      files: downloadable(subject).length,
      archive: subject.length === 1 && isArchive(subject[0]),
      destination,
      sameDirectory: destination !== null && destination === origin,
      originLocked: !!originPanel.locked,
      destinationLocked: destination !== null && !!panels[other(active)].locked,
      fileManager: fileManagerName(navigator.userAgent),
      onThisMachine: THIS_MACHINE.includes(location.hostname),
      favorites: FAVORITES_URL !== null,
      sizeBars: originPanel.sizeBars,
      thumbnails: originPanel.thumbnails,
      unlisted: panels.some(panel => panel.path === null),
      sameInBoth: panels[0].path === panels[1].path,
      onlyTab: originPanel.tabs.length === 1,
    };
    const choices = actionChoices(situation);
    // The blocker lies over both panels and takes the mouse, so the panels
    // stay as they were when the wizard opened; the box lies in its middle.
    const blocker = document.createElement('div');
    blocker.className = 'cmd-wizard-blocker';
    const box = document.createElement('div');
    box.className = 'cmd-wizard';
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-label', 'Action');
    // A click must not take the keyboard: the wizard's keys are read by onKey.
    // Only the field for a new name takes a click, to put the caret.
    [blocker, box].forEach(element => element.addEventListener('mousedown', event => {
      if (event.target !== wizard.field) event.preventDefault();
    }));
    blocker.append(box);
    root.append(blocker);
    // Where a running action says that it waits, and what went wrong with it.
    const outcome = wizardPart('div', 'cmd-wizard-outcome');
    const field = wizardPart('input', '');
    field.type = 'text';
    field.spellcheck = false;
    field.autocomplete = 'off';
    field.setAttribute('autocapitalize', 'off');
    field.addEventListener('input', fieldTyped);
    const hint = wizardPart('div', 'cmd-wizard-hint');
    const bar = wizardPart('div', 'cmd-wizard-bar');
    bar.setAttribute('role', 'progressbar');
    bar.setAttribute('aria-valuemin', '0');
    bar.setAttribute('aria-valuemax', '100');
    bar.append(wizardPart('div', ''));
    // What a search found, a row for each find. It is kept over the drawing
    // of the page, so that the finds are added to it as they come.
    const results = wizardPart('div', 'cmd-wizard-results');
    const listing = panels[fromInspector ? other(active) : active];
    // Every item of the directory, also one a filter keeps from showing.
    const siblings = listing.listed.map(entry => entry.name);
    wizard = {
      fromInspector, subject, origin, destination, choices, blocker, box, outcome, field, hint, bar, siblings,
      results, search: newSearch(),
      symlink: { places: symlinkPlaces(situation), into: null, target: lastSymlinkTarget, offered: '' },
      comparing: { by: COMPARE_WAYS[0].id, found: null, group: null, shown: [], chosen: 0, list: wizardPart('div', 'cmd-wizard-results cmd-compare-list') },
      listing, sortChosen: Math.max(0, SORT_ORDERS.findIndex(order => order.id === listing.sort)),
      chosen: choices.findIndex(choice => choice.available),   // -1 when none is
      step: 'choose',
      request: null, waiting: false, asked: 0,
      assessing: false, assessment: null, running: false, failure: null, result: null, finished: false,
      sent: null,   // what an upload, a download, a copy or a move says once it is over
      surveying: false, survey: null, total: null, progress: { items: 0, bytes: 0 }, samples: [],
      typed: '', asking: false, openers: null, openersFailure: null, openChosen: 0, appChosen: 0,
      favorites: null, favoritesFailure: null, favoriteChosen: -1, favoriteTyped: '', favoriteKeysAhead: [],
      place: { inFoot: false, put: waitingBox => outcome.replaceChildren(waitingBox) },
    };
    renderWizard();
  }

  function closeWizard() {
    wizard.asked++;            // an answer that comes now is nobody's
    stop(wizard);              // an action that is still asked for
    wizard.blocker.remove();   // the box is inside it
    wizard = null;
  }

  // An element of the wizard with a class and, when given, a text.
  function wizardPart(tag, className, text) {
    const element = document.createElement(tag);
    element.className = className;
    if (text !== undefined) element.textContent = text;
    return element;
  }

  // A button of the wizard's last row, with the key that does the same before
  // its label; `press` is left out for a button that is off.
  function wizardButton(keyName, label, press) {
    const button = wizardPart('button', '');
    button.type = 'button';
    if (keyName) button.append(wizardPart('kbd', '', keyName));
    button.append(label);
    button.disabled = !press;
    if (press) button.addEventListener('click', () => { press(); if (wizard) renderWizard(); });
    return button;
  }

  // The button that closes the page of an action that is over, with the key
  // that does the same on it: any key when the action ended well, Esc when
  // the page says what went wrong.
  function closeButton() {
    return wizardButton(endedWell(wizard) ? 'Any key' : 'Esc', 'Close', closeWizard);
  }

  // "notes.txt", or "3 items" for more than one.
  function subjectInShort() {
    const subject = wizard.subject;
    return subject.length === 1 ? subject[0].name : plural(subject.length, 'item', 'items');
  }

  // The line under the title: what the wizard acts on.
  function subjectLine() {
    const subject = wizard.subject;
    if (subject.length === 0) return wizard.fromInspector ? 'Nothing is inspected.' : 'Nothing is selected.';
    if (subject.length === 1) return (wizard.fromInspector ? 'Inspected: ' : '') + subject[0].name;
    return plural(subject.length, 'item', 'items') + ': ' + summaryOf(subject);
  }

  // The title: the path through the wizard down to the page that is shown.
  function wizardTitle() {
    const chosen = wizard.choices[wizard.chosen];
    const path = ['Action'];
    if (wizard.step !== 'choose') path.push(chosen.label);
    // The last page of Open is not asked to confirm anything: it is the list
    // of apps.
    if (wizard.step === 'confirm') path.push(chosen.id === 'open' ? 'Open With…' : 'Confirm');
    return path.join(' \u2192 ');
  }

  // Whether the first page's list shows the choice at `index`: every choice
  // when no letters are typed, and else those whose name has the letters.
  function choiceIsShown(index) {
    return hasLettersInOrder(wizard.choices[index].label, wizard.typed);
  }

  // After the typed letters changed: the choice goes to the first row that
  // can be chosen whose name begins with the letters, so that "do" is
  // Download though New directory has the letters too. When no name begins
  // with them, the choice stays where it is while its row is still shown,
  // and else goes to the first row that is shown and can be chosen. There is
  // none chosen when no such row is left.
  function typedChanged() {
    const canBeChosen = index => index >= 0 && choiceIsShown(index) && wizard.choices[index].available;
    const beginsWithTyped = index => wizard.typed !== '' && canBeChosen(index) &&
      wizard.choices[index].label.toLowerCase().startsWith(wizard.typed);
    if (beginsWithTyped(wizard.chosen)) return;
    const beginning = wizard.choices.findIndex((choice, index) => beginsWithTyped(index));
    if (beginning >= 0) chooseAction(beginning);
    else if (!canBeChosen(wizard.chosen)) {
      chooseAction(wizard.choices.findIndex((choice, index) => canBeChosen(index)));
    }
  }

  // Under the first page's list: the letters that are typed and how to take
  // them back, or that letters can be typed.
  function typedLine() {
    const line = wizardPart('div', 'cmd-wizard-keys');
    if (wizard.typed === '') {
      line.append('Type letters of a name to narrow the list');
      return line;
    }
    line.append('Narrowed to names with ', wizardPart('kbd', 'typed', wizard.typed),
      ' — ', wizardPart('kbd', '', 'Backspace'), ' takes a letter back, ', wizardPart('kbd', '', 'Esc'), ' all');
    return line;
  }

  // The first page: the actions that are shown, one to a row. A row keeps its
  // key while the list is narrowed.
  function choicesOfWizard() {
    const rows = rowsOfChoices().filter((row, index) => choiceIsShown(index));
    if (rows.length > 0) return rows;
    return [wizardPart('div', 'cmd-wizard-what', 'No action has the letters “' + wizard.typed + '” in its name, in that order.')];
  }

  // A row for each of the wizard's actions.
  function rowsOfChoices() {
    return wizard.choices.map((choice, index) => {
      const row = wizardPart('div', 'cmd-wizard-choice');
      row.setAttribute('role', 'radio');
      row.setAttribute('aria-checked', String(index === wizard.chosen));
      row.setAttribute('aria-disabled', String(!choice.available));
      row.classList.toggle('chosen', index === wizard.chosen);
      row.classList.toggle('off', !choice.available);
      // What an available choice does stays on one line, cut at its start
      // like a panel's path; why another is off may take several lines.
      const detail = wizardPart('span', choice.available ? 'detail one-line' : 'detail');
      detail.append(wizardPart('bdi', '', choice.available ? choice.detail : choice.why));
      if (choice.available) detail.title = choice.detail;
      row.append(wizardPart('kbd', '', keyOfChoice(index)), wizardPart('span', 'label', choice.label), detail);
      if (choice.available) row.addEventListener('click', () => { chooseAction(index); renderWizard(); });
      return row;
    });
  }

  // Whether the page that is shown is the one of Sort. It is about a panel's
  // list, not about the selected items, and has a list of its own to choose in.
  function onSortPage() {
    const chosen = wizard.choices[wizard.chosen];
    return wizard.step === 'review' && !!chosen && chosen.id === 'sort';
  }

  // Whether the page that is shown is about the directory a panel lists, and
  // not about the selected items: the pages of Sort, Go to, Search and
  // Favorites, and those of New directory and New file. Such a page names the
  // directory under its title.
  function onPanelPage() {
    const chosen = wizard.choices[wizard.chosen];
    if (wizard.step === 'choose' || !chosen) return false;
    const named = NAME_ACTIONS[chosen.id];
    return ['sort', 'goto', 'search', 'upload', 'favorites', 'compare'].includes(chosen.id) || (!!named && !!named.makes);
  }

  // Whether the page that is shown is the one of Favorites, which has a list
  // of its own to choose in: the directories the host keeps as favorites.
  function onFavoritesPage() {
    const chosen = wizard.choices[wizard.chosen];
    return wizard.step === 'review' && !!chosen && chosen.id === 'favorites';
  }

  // The page of Favorites: the favorites that are shown, one to a row, with
  // the path each leads to. A row keeps its key while the list is narrowed:
  // the key is the favorite's place in the host's order.
  function favoritesOfWizard() {
    const favorites = wizard.favorites.favorites;
    return favoritesShown(favorites, wizard.favoriteTyped).map(index => {
      const favorite = favorites[index];
      const row = wizardPart('div', 'cmd-wizard-choice favorite');
      row.setAttribute('role', 'radio');
      row.setAttribute('aria-checked', String(index === wizard.favoriteChosen));
      row.classList.toggle('chosen', index === wizard.favoriteChosen);
      const label = wizardPart('span', 'label', favorite.name);
      label.title = favorite.name;
      const detail = wizardPart('span', 'detail one-line');
      detail.append(wizardPart('bdi', '', favorite.path));
      detail.title = favorite.path;
      row.append(wizardPart('kbd', '', keyOfChoice(index)), label, detail);
      if (!wizard.running) row.addEventListener('click', () => { chooseFavorite(index); renderWizard(); });
      return row;
    });
  }

  // Chooses the favorite at `index` in the host's list, -1 for none. What the
  // page said about the one chosen before is not about this one.
  function chooseFavorite(index) {
    if (index !== wizard.favoriteChosen) wizard.failure = null;
    wizard.favoriteChosen = index;
  }

  // Under the list of Favorites: the letters that are typed and how to take
  // them back, or how a favorite is chosen.
  function favoritesKeysLine() {
    const line = wizardPart('div', 'cmd-wizard-keys');
    if (wizard.favoriteTyped === '') {
      line.append(wizardPart('kbd', '', '\u2191 \u2193'), ' or ', wizardPart('kbd', '', '1 \u2026 9 0'),
        ' choose, and letters of a name narrow the list');
      return line;
    }
    line.append('Narrowed to names with ', wizardPart('kbd', 'typed', wizard.favoriteTyped),
      ' \u2014 ', wizardPart('kbd', '', 'Backspace'), ' takes a letter back, ', wizardPart('kbd', '', 'Esc'), ' all');
    return line;
  }

  // Where the favorites are edited, as a line with a link that opens beside
  // this page; nothing when the host names no such place.
  function favoritesSettingsLine() {
    const line = wizardPart('div', 'cmd-wizard-keys');
    if (!wizard.favorites.settings) return line;
    const link = wizardPart('a', '', wizard.favorites.settings);
    link.href = wizard.favorites.settings;
    link.target = '_blank';
    link.rel = 'noopener';
    line.append('Favorites are added, ordered and removed at ', link);
    return line;
  }

  // Whether the page that is shown is the one of Search.
  function onSearchPage() {
    const chosen = wizard.choices[wizard.chosen];
    return wizard.step === 'review' && !!chosen && chosen.id === 'search';
  }

  // Whether the page that is shown is the one of Compare.
  function onComparePage() {
    const chosen = wizard.choices[wizard.chosen];
    return wizard.step === 'review' && !!chosen && chosen.id === 'compare';
  }

  // The page of Sort: the orders, one to a row.
  function ordersOfWizard() {
    return SORT_ORDERS.map((order, index) => {
      const row = wizardPart('div', 'cmd-wizard-choice');
      row.setAttribute('role', 'radio');
      row.setAttribute('aria-checked', String(index === wizard.sortChosen));
      row.classList.toggle('chosen', index === wizard.sortChosen);
      const detail = wizardPart('span', 'detail one-line');
      detail.append(wizardPart('bdi', '', order.detail));
      row.append(wizardPart('kbd', '', String(index + 1)), wizardPart('span', 'label', order.label), detail);
      row.addEventListener('click', () => { wizard.sortChosen = index; renderWizard(); });
      return row;
    });
  }

  // Whether the page that is shown is Open's own, with its two ways to open
  // the item.
  function onOpenPage() {
    const chosen = wizard.choices[wizard.chosen];
    return wizard.step === 'review' && !!chosen && chosen.id === 'open';
  }

  // Whether the page that is shown is the one of Open With…, with the apps.
  function onAppsPage() {
    const chosen = wizard.choices[wizard.chosen];
    return wizard.step === 'confirm' && !!chosen && chosen.id === 'open';
  }

  // The two rows of Open's page, as they stand now.
  function rowsOfOpen() {
    return openRows(wizard.openers, wizard.openersFailure);
  }

  // Open's page: the two ways to open the item, one to a row.
  function waysOfWizard() {
    return rowsOfOpen().map((way, index) => {
      const row = wizardPart('div', 'cmd-wizard-choice wide');
      row.setAttribute('role', 'radio');
      row.setAttribute('aria-checked', String(index === wizard.openChosen));
      row.setAttribute('aria-disabled', String(!way.available));
      row.classList.toggle('chosen', index === wizard.openChosen);
      row.classList.toggle('off', !way.available);
      const detail = wizardPart('span', 'detail');
      detail.append(wizardPart('bdi', '', way.available ? way.detail : way.why));
      row.append(wizardPart('kbd', '', String(index + 1)), wizardPart('span', 'label', way.label), detail);
      if (way.available && !wizard.running) row.addEventListener('click', () => { wizard.openChosen = index; renderWizard(); });
      return row;
    });
  }

  // The page of Open With…: the apps, one to a row, each with where it is,
  // which tells apart two apps of one name. The one the system has for the
  // item says so.
  function appsOfWizard() {
    const usual = wizard.openers.default_app;
    return wizard.openers.apps.map((app, index) => {
      const row = wizardPart('div', 'cmd-wizard-choice app');
      row.setAttribute('role', 'radio');
      row.setAttribute('aria-checked', String(index === wizard.appChosen));
      row.classList.toggle('chosen', index === wizard.appChosen);
      const detail = wizardPart('span', 'detail one-line');
      detail.append(wizardPart('bdi', '', app.id));
      detail.title = app.id;
      const isUsual = !!usual && usual.id === app.id;
      row.append(wizardPart('span', 'label', app.name + (isUsual ? ' (default)' : '')), detail);
      if (!wizard.running) row.addEventListener('click', () => { wizard.appChosen = index; renderWizard(); });
      return row;
    });
  }

  // "Copy 3 items to /Users/you/other.", for the chosen action.
  function whatWouldBeDone() {
    const chosen = wizard.choices[wizard.chosen];
    return wizardPart('div', 'cmd-wizard-what',
      chosen.label + ' ' + subjectInShort() + (chosen.id === 'delete' ? ': ' : ' ') + chosen.detail + '.');
  }

  // The names the action is for, when there are several.
  function namesOfSubject() {
    const names = wizard.subject.map(row => row.name);
    const more = names.length - WIZARD_NAMES_SHOWN;
    const list = wizardPart('ul', 'cmd-wizard-names');
    names.slice(0, WIZARD_NAMES_SHOWN).forEach(name => list.append(wizardPart('li', '', name)));
    if (more > 0) list.append(wizardPart('li', 'more', 'and ' + more + ' more'));
    return list;
  }

  // Items that stay where they are, each with the reason, under a `heading`.
  function keptList(heading, kept) {
    const box = wizardPart('div', 'cmd-wizard-kept');
    const list = wizardPart('ul', '');
    kept.slice(0, WIZARD_NAMES_SHOWN).forEach(one => {
      const line = wizardPart('li', '');
      line.append(wizardPart('b', '', one.name), ' \u2014 ' + one.reason);
      list.append(line);
    });
    const more = kept.length - WIZARD_NAMES_SHOWN;
    if (more > 0) list.append(wizardPart('li', 'more', 'and ' + more + ' more'));
    box.append(wizardPart('div', '', heading), list);
    return box;
  }

  // What the counting for a delete found: the totals, and what stands in the
  // way. Nothing while it still counts.
  function assessmentParts() {
    const found = wizard.assessment;
    if (!found) return [];
    const parts = [wizardPart('div', 'cmd-wizard-total', 'In all: ' + assessmentInWords(found) + '.')];
    const cloud = cloudInWords(found);
    if (cloud) parts.push(wizardPart('div', 'cmd-wizard-total', cloud));
    if (found.unread) {
      parts.push(wizardPart('div', 'cmd-wizard-total',
        plural(found.unread, 'directory was', 'directories were') + ' not read, so there is more than this.'));
    }
    if (found.closed) {
      const closed = wizardPart('div', 'cmd-wizard-kept');
      closed.append('Nothing can be deleted from ', wizardPart('b', '', wizard.origin), ': ' + found.closed + '.');
      parts.push(closed);
    } else if (found.kept.length) {
      parts.push(keptList(found.kept.length === 1 ? 'This cannot be deleted:' : 'These cannot be deleted:', found.kept));
    }
    return parts;
  }

  // Whether the chosen action is Copy or Move.
  function isTransfer(choice) {
    return !!choice && (choice.id === 'copy' || choice.id === 'move');
  }

  // Findings of a survey under a `heading`, each with the first of the items
  // it is about; `className` says whether they stand in the way or are told.
  function findingsList(className, heading, findings) {
    const box = wizardPart('div', className);
    const list = wizardPart('ul', '');
    findings.forEach(finding => {
      const line = wizardPart('li', '', finding.what);
      if (finding.examples.length) {
        const more = finding.count - finding.examples.length;
        line.append(wizardPart('div', 'examples',
          finding.examples.join(', ') + (more > 0 ? ', and ' + more.toLocaleString('en-US') + ' more' : '')));
      }
      list.append(line);
    });
    box.append(wizardPart('div', '', heading), list);
    return box;
  }

  // What the looking for a copy or a move found: how much there is and how it
  // would go, what the user is told, and what stands in the way. Nothing
  // while it still looks.
  function surveyParts() {
    const found = wizard.survey;
    if (!found) return [];
    const moving = wizard.choices[wizard.chosen].id === 'move';
    const parts = [];
    const tell = text => parts.push(wizardPart('div', 'cmd-wizard-total', text));
    if (found.by_renaming) {
      tell('Both directories are on the same disk, so nothing is copied: the items get their new place at once.');
    } else {
      tell('In all: ' + surveyInWords(found) + '.');
      if (!found.same_disk && moving) {
        tell('The destination is on another disk: the items are copied there, and each original is removed when its copy is whole.');
      }
      if (found.available !== null) {
        tell('Takes about ' + formatSize(found.needed) + '; the destination\u2019s disk has ' + formatSize(found.available) + ' free.');
      }
    }
    if (found.warned.length) parts.push(findingsList('cmd-wizard-warned', 'To know before it starts:', found.warned));
    if (found.refused.length) {
      const verb = moving ? 'moved' : 'copied';
      parts.push(findingsList('cmd-wizard-kept', 'Nothing can be ' + verb + ' while this stands in the way:', found.refused));
    }
    return parts;
  }

  // What a request that is open says while it waits (put there by `ask`), or
  // what went wrong with the last one.
  function outcomeOfWizard() {
    const waits = wizard.assessing || wizard.surveying || wizard.asking || wizard.running;
    if (!waits) wizard.outcome.textContent = wizard.failure || '';
    wizard.outcome.classList.toggle('failed', !waits && !!wizard.failure);
    return wizard.outcome;
  }

  function renderWizard() {
    const chosen = wizard.choices[wizard.chosen];
    // How far the finds of a search are scrolled, read before the list is
    // taken off the page to be put on it again, which scrolls it to its top.
    const findsScrolled = wizard.results.scrollTop;
    const differencesScrolled = wizard.comparing.list.scrollTop;
    const body = wizardPart('div', 'cmd-wizard-body');
    // The last row: the way back at its left, the way on at its right.
    const buttons = wizardPart('div', 'cmd-wizard-buttons');
    const back = () => wizardButton('Esc', 'Back', wizardBack);
    const stopIt = () => wizardButton('Esc', 'Stop', () => stop(wizard));
    if (wizard.step === 'choose') {
      const keys = wizardPart('div', 'cmd-wizard-keys');
      const numbers = wizard.choices.map((choice, index) => keyOfChoice(index)).join(' ').trim();
      keys.append(wizardPart('kbd', '', '\u2191 \u2193'), ' or ', wizardPart('kbd', '', numbers), ' choose');
      // Under the list: what went wrong with an action that is done from it.
      body.append(...choicesOfWizard(), keys, typedLine(), outcomeOfWizard());
      // Enter goes to the chosen action's page, or does the action when it
      // has none.
      buttons.append(
        wizardButton('Esc', 'Cancel', closeWizard),
        wizardButton('Enter', chosen && chosen.atOnce ? chosen.label : 'Next', chosen ? wizardNext : null));
    } else if (chosen.id === 'upload') {
      // The page of an upload, which is there once files were chosen. While
      // it runs, the bar and the line under it say how far it is, and Esc
      // stops it. Once it is over, the page stays and says what went, how
      // long it took and how fast it was, and which files stayed behind.
      body.append(wizardPart('div', 'cmd-wizard-what',
        'Upload ' + plural(wizard.sending, 'file', 'files') + ' into this directory. No item there is replaced.'));
      if (wizard.result && wizard.result.kept.length) {
        const done = wizard.result.done, all = wizard.result.chosen;
        body.append(keptList(done + ' of ' + all + (done === 1 ? ' was' : ' were') + ' uploaded. Not uploaded:', wizard.result.kept));
      }
      if (wizard.sent) body.append(wizardPart('div', 'cmd-wizard-sent', wizard.sent));
      if (wizard.running && wizard.total.bytes) body.append(wizard.bar);
      body.append(outcomeOfWizard());
      buttons.append(wizard.running ? stopIt() : closeButton());
    } else if (chosen.id === 'download') {
      // The page of a download. The browser does the saving; the bar and the
      // line under it say how much the Commander has sent it. Esc closes the
      // page at any time, and the browser goes on. Once every download is
      // over, the page says what went, how long it took and how fast it was.
      body.append(wizardPart('div', 'cmd-wizard-what', wizard.saving));
      if (wizard.result && wizard.result.kept.length) {
        const done = wizard.result.done, all = wizard.result.chosen;
        body.append(keptList(done + ' of ' + all + (done === 1 ? ' was' : ' were') + ' downloaded. Not downloaded:', wizard.result.kept));
      }
      if (wizard.sent) body.append(wizardPart('div', 'cmd-wizard-sent', wizard.sent));
      if (wizard.running && wizard.total.bytes) body.append(wizard.bar);
      body.append(outcomeOfWizard());
      if (wizard.running) {
        body.append(wizardPart('div', 'cmd-wizard-note',
          'The browser saves on when this page is closed. A download is stopped in the browser\'s own list of downloads.'));
      }
      buttons.append(closeButton());
    } else if (wizard.step === 'review' && chosen.id === 'delete') {
      // What would go is counted here. Next is off until the counting is done
      // and nothing stands in the way; after a counting that failed, the
      // button counts again.
      body.append(whatWouldBeDone());
      if (wizard.subject.length > 1) body.append(namesOfSubject());
      body.append(...assessmentParts(), outcomeOfWizard());
      buttons.append(back(), wizard.failure
        ? wizardButton('Enter', 'Count again', wizardAssess)
        : wizardButton('Enter', 'Next', mayDelete(wizard.assessment) ? wizardNext : null));
    } else if (wizard.step === 'review' && NAME_ACTIONS[chosen.id]) {
      // The field has the keyboard, and Enter renames, duplicates, makes the
      // new item, unpacks or packs once the name in it can be used. While
      // that runs, Esc stops it. What the field asks for names the item,
      // unless the action makes one. The page of Extract and of Compress
      // stays when that is done: a bar shows how far an unpacking is, and
      // once it is over the page says what was done, how long it took and how
      // fast it was, and can only be closed.
      const action = NAME_ACTIONS[chosen.id];
      const asks = action.makes ? action.asks : action.asks + ' ' + subjectInShort();
      const label = wizardPart('label', 'cmd-wizard-field');
      label.append(wizardPart('span', '', asks + ':'), wizard.field);
      body.append(label, wizard.hint);
      if (action.options) body.append(...action.options());
      if (action.stays && wizard.sent) body.append(wizardPart('div', 'cmd-wizard-sent', wizard.sent));
      if (action.stays && wizard.running && wizard.total) body.append(wizard.bar);
      body.append(outcomeOfWizard());
      if (wizard.finished) {
        wizard.nameButton = null;
        wizard.hint.textContent = '';
        buttons.append(closeButton());
      } else {
        wizard.nameButton = wizardButton('Enter', chosen.label, wizardRun);
        buttons.append(wizard.running ? stopIt() : back(), wizard.nameButton);
        nameTyped();
      }
    } else if (wizard.step === 'review' && chosen.id === 'goto') {
      // The field has the keyboard, and Enter goes to the path in it. While
      // the Commander is asked for it, Esc stops that.
      const label = wizardPart('label', 'cmd-wizard-field');
      label.append(wizardPart('span', '', 'Path:'), wizard.field);
      const about = wizardPart('div', 'cmd-wizard-keys',
        'A directory is listed in the panel. For a file, its directory is listed, with the cursor on the file. ' +
        '~ is the home directory, and a path that does not begin with / starts in the directory the panel lists.');
      body.append(label, wizard.hint, about, outcomeOfWizard());
      wizard.nameButton = wizardButton('Enter', chosen.label, wizardRun);
      buttons.append(wizard.running ? stopIt() : back(), wizard.nameButton);
      pathFieldTyped();
    } else if (wizard.step === 'review' && chosen.id === 'search') {
      // The field has the keyboard, and Enter searches for the text in it.
      // While the search runs, the line under the finds says how far it is
      // and Esc stops it; what was found by then stays.
      const search = wizard.search;
      const label = wizardPart('label', 'cmd-wizard-field');
      label.append(wizardPart('span', '', 'Search for:'), wizard.field);
      let about = 'Everything under this directory is looked through, hidden items too, and no link is followed. ' +
        'Capital and small letters are different letters.';
      if (search.readsAs === 'regex') {
        about += ' The expression is read by ripgrep when it is installed, and by grep otherwise.';
      }
      const keys = wizardPart('div', 'cmd-wizard-keys');
      keys.append(wizardPart('kbd', '', '\u2191 \u2193 Page Up Page Down'), ' scroll what was found');
      body.append(label,
        searchOption('Look in', SEARCH_PLACES, search.looksIn, 'Tab', id => { search.looksIn = id; }),
        searchOption('Read as', SEARCH_READINGS, search.readsAs, 'Shift Tab', id => { search.readsAs = id; }),
        wizardPart('div', 'cmd-wizard-keys', about), wizard.results);
      if (search.found) {
        body.append(wizardPart('div', 'cmd-wizard-total', searchInWords(search.ranIn, search.found, search.files)));
      }
      body.append(keys, outcomeOfWizard());
      wizard.nameButton = wizardButton('Enter', chosen.label, wizardRun);
      buttons.append(wizard.running ? stopIt() : back(), wizard.nameButton);
      searchFieldTyped();
    } else if (wizard.step === 'review' && chosen.id === 'compare') {
      // How the directories of the two panels differ: a bar with a segment
      // for each group, the groups with their counts, and the differences.
      // Enter shows the chosen one in both panels. While the comparing runs,
      // Esc stops it.
      const comparing = wizard.comparing;
      body.append(searchOption('Go by', COMPARE_WAYS, comparing.by, 'Tab', wizardCompare),
        ...comparisonParts(), outcomeOfWizard());
      buttons.append(wizard.running ? stopIt() : back());
      if (!wizard.running) buttons.append(wizardButton('R', 'Compare again', () => { wizardCompare(comparing.by); }));
      buttons.append(wizardButton('Enter', 'Show in both panels',
        !wizard.running && comparing.shown[comparing.chosen] ? wizardRun : null));
    } else if (wizard.step === 'review' && chosen.id === 'sort') {
      // The orders, with the one the panel is in chosen. Enter sorts.
      const keys = wizardPart('div', 'cmd-wizard-keys');
      const numbers = SORT_ORDERS.map((order, index) => index + 1).join(' ');
      keys.append(wizardPart('kbd', '', '\u2191 \u2193'), ' or ', wizardPart('kbd', '', numbers), ' choose');
      body.append(...ordersOfWizard(), keys);
      buttons.append(back(), wizardButton('Enter', chosen.label, wizardRun));
    } else if (wizard.step === 'review' && chosen.id === 'favorites') {
      // The favorites, as the host has them now. Enter lists the chosen one
      // in the panel; while the Commander is asked for it, Esc stops that.
      // When the favorites could not be read, Enter reads them again.
      if (wizard.favorites) {
        const favorites = wizard.favorites.favorites;
        const list = wizardPart('div', 'cmd-wizard-apps favorites');
        list.append(...favoritesOfWizard());
        if (favorites.length === 0) {
          body.append(wizardPart('div', 'cmd-wizard-what', 'There are no favorites yet.'));
        } else if (list.childElementCount === 0) {
          body.append(wizardPart('div', 'cmd-wizard-what',
            'No favorite has the letters \u201C' + wizard.favoriteTyped + '\u201D in its name, in that order.'));
        } else {
          body.append(list);
        }
        if (favorites.length > 0) body.append(favoritesKeysLine());
        body.append(favoritesSettingsLine());
      } else if (wizard.asking) {
        body.append(wizardPart('div', 'cmd-wizard-what', 'Reading the favorites \u2026'));
      }
      body.append(outcomeOfWizard());
      const canGo = !!wizard.favorites && wizard.favoriteChosen >= 0 && !wizard.running;
      buttons.append(wizard.running ? stopIt() : back(), wizard.favoritesFailure
        ? wizardButton('Enter', 'Read again', wizardFavorites)
        : wizardButton('Enter', 'Go', canGo ? wizardRun : null));
    } else if (wizard.step === 'review' && chosen.id === 'open') {
      // The two ways to open the item. Enter opens it with the app the system
      // has for it, or goes on to the apps there are to choose among; where
      // the system has a window of its own for that, Enter opens that window.
      const way = rowsOfOpen()[wizard.openChosen];
      const goesOn = way.id === 'with' && !(wizard.openers && wizard.openers.system_chooser);
      const keys = wizardPart('div', 'cmd-wizard-keys');
      keys.append(wizardPart('kbd', '', '↑ ↓'), ' or ', wizardPart('kbd', '', '1 2'), ' choose');
      body.append(...waysOfWizard(), keys, outcomeOfWizard());
      buttons.append(
        wizard.running ? stopIt() : back(),
        wizardButton('Enter', goesOn ? 'Next' : 'Open', way.available && !wizard.running ? wizardNext : null));
    } else if (wizard.step === 'review' && isTransfer(chosen)) {
      // Everything that would go is looked at here. Next is off until the
      // looking is done and nothing stands in the way; after a looking that
      // failed, the button looks again.
      body.append(whatWouldBeDone());
      if (wizard.subject.length > 1) body.append(namesOfSubject());
      body.append(...surveyParts(), outcomeOfWizard());
      buttons.append(back(), wizard.failure
        ? wizardButton('Enter', 'Look again', wizardSurvey)
        : wizardButton('Enter', 'Next', mayTransfer(wizard.survey) ? wizardNext : null));
    } else if (wizard.step === 'review') {
      // An action that changes nothing on the disk is started here, with Enter.
      // While it runs, the waiting line is in `outcome` and Esc stops it.
      body.append(whatWouldBeDone(), outcomeOfWizard());
      buttons.append(
        wizard.running ? stopIt() : back(),
        wizardButton('Enter', chosen.label, wizard.running ? null : wizardRun));
    } else if (chosen.id === 'open') {
      // The apps there are for the item. Enter opens it with the chosen one.
      const apps = wizardPart('div', 'cmd-wizard-apps');
      apps.append(...appsOfWizard());
      const keys = wizardPart('div', 'cmd-wizard-keys');
      keys.append(wizardPart('kbd', '', '↑ ↓'), ' choose');
      body.append(apps, keys, outcomeOfWizard());
      buttons.append(
        wizard.running ? stopIt() : back(),
        wizardButton('Enter', 'Open', wizard.running ? null : wizardRun));
    } else if (chosen.id === 'delete') {
      // The page where the delete is started, with Enter. Once it has run and
      // items stayed, the page says which, and can only be closed.
      body.append(whatWouldBeDone(), ...assessmentParts());
      if (wizard.result) {
        const moved = wizard.result.moved, all = wizard.subject.length;
        body.append(keptList(moved + ' of ' + all + (moved === 1 ? ' is' : ' are') + ' in the Trash. Still here:', wizard.result.kept));
      }
      body.append(outcomeOfWizard());
      let left = back();
      if (wizard.running) left = stopIt();
      else if (wizard.finished) left = closeButton();
      buttons.append(left, startButton(chosen.label));
    } else {
      // The page where a copy or a move is started, with Enter. While it runs,
      // the bar and the line under it say how far it is, and Esc stops it.
      // Once it has run, the page stays and can only be closed: it says what
      // went, how long it took and how fast it was, and which items stayed.
      body.append(whatWouldBeDone(), ...surveyParts());
      if (wizard.result && wizard.result.kept.length) {
        const done = wizard.result.done, all = wizard.subject.length;
        const verb = chosen.id === 'move' ? 'moved' : 'copied';
        body.append(keptList(done + ' of ' + all + (done === 1 ? ' was ' : ' were ') + verb + '. Not ' + verb + ':', wizard.result.kept));
      }
      if (wizard.sent) body.append(wizardPart('div', 'cmd-wizard-sent', wizard.sent));
      if (wizard.running && wizard.total) body.append(wizard.bar);
      body.append(outcomeOfWizard());
      let left = back();
      if (wizard.running) left = stopIt();
      else if (wizard.finished) left = closeButton();
      buttons.append(left, startButton(chosen.label));
    }
    // Putting the field on the page again takes the keyboard from it, and in
    // some browsers the caret too, so both are given back.
    const caret = [wizard.field.selectionStart, wizard.field.selectionEnd];
    // The list of apps is made again like everything else, so it is put back
    // to where it was scrolled, and then far enough to show the chosen app.
    const appsBefore = wizard.box.querySelector('.cmd-wizard-apps');
    const scrolled = appsBefore ? appsBefore.scrollTop : 0;
    // The rows of the box scroll where the page is too low for them all. They
    // are put back to where they were scrolled while the wizard stays on the
    // same page, and a new page starts at its top.
    const bodyBefore = wizard.box.querySelector('.cmd-wizard-body');
    const bodyScrolled = bodyBefore && bodyBefore.dataset.step === wizard.step ? bodyBefore.scrollTop : 0;
    body.dataset.step = wizard.step;
    // The page of Search is wider, for the lines that were found, and so is
    // the page of Favorites, for the paths.
    wizard.box.classList.toggle('wide', onSearchPage() || onFavoritesPage() || onComparePage());
    wizard.box.replaceChildren(
      wizardPart('div', 'cmd-wizard-title', wizardTitle()),
      wizardPart('div', 'cmd-wizard-about', onComparePage()
        ? pairInWords(wizard.comparing.found || { left: panels[0].path, right: panels[1].path })
        : onPanelPage() ? wizard.listing.path : subjectLine()),
      body, buttons);
    body.scrollTop = bodyScrolled;
    // The chosen action is scrolled to, so the arrows never leave what is seen.
    const chosenRow = wizard.step === 'choose' ? body.querySelector('.cmd-wizard-choice.chosen') : null;
    if (chosenRow) chosenRow.scrollIntoView({ block: 'nearest' });
    const apps = wizard.box.querySelector('.cmd-wizard-apps');
    if (apps) {
      apps.scrollTop = scrolled;
      const chosenApp = apps.querySelector('.chosen');
      if (chosenApp) chosenApp.scrollIntoView({ block: 'nearest' });
    }
    // The finds of a search are scrolled as they were.
    wizard.results.scrollTop = findsScrolled;
    if (wizard.comparing.list.isConnected) {
      wizard.comparing.list.scrollTop = differencesScrolled;
      const row = wizard.comparing.list.querySelector('.chosen');
      if (row) row.scrollIntoView({ block: 'nearest' });
    }
    if (wizard.field.isConnected) {
      wizard.field.focus();
      wizard.field.setSelectionRange(caret[0], caret[1]);
    }
  }

  // The button of a Confirm page that starts a delete, a copy or a move, with
  // Enter. It is red, because what it starts changes the disk; it is off
  // while the action runs and once it is over.
  function startButton(label) {
    const button = wizardButton('Enter', label, wizard.running || wizard.finished ? null : wizardRun);
    button.classList.add('danger');
    return button;
  }

  // How the last symlink of this page was made to say where its item is,
  // which the next one starts with.
  let lastSymlinkTarget = SYMLINK_TARGETS[0].id;

  // The panel that lists the directory the symlink is put in, and the names
  // that are taken there.
  function symlinkPanel() {
    return wizard.symlink.into === 'other' ? panels[other(active)] : wizard.listing;
  }
  const namesBesideSymlink = () => symlinkPanel().listed.map(entry => entry.name);

  // Chooses where the symlink is put. The name in the field is offered anew
  // for that place, unless it was changed.
  function putSymlink(into) {
    const untouched = wizard.field.value === wizard.symlink.offered;
    wizard.symlink.into = into;
    if (untouched) nameFieldFilled();
  }

  // The keys of the page of Create symlink, where the field has no use for
  // them: Tab goes to the other place, when the link can be put there, and
  // Shift + Tab to the other way to say where the item is.
  function symlinkKey(event) {
    if (event.key !== 'Tab') return false;
    if (wizard.running) return true;
    const symlink = wizard.symlink;
    if (event.shiftKey) symlink.target = choiceAfter(SYMLINK_TARGETS, symlink.target);
    else putSymlink(choiceAfter(symlink.places.filter(place => !place.why), symlink.into));
    renderWizard();
    return true;
  }

  // Whether the page that is shown is the one of Create symlink.
  function onSymlinkPage() {
    const chosen = wizard.choices[wizard.chosen];
    return wizard.step === 'review' && !!chosen && chosen.id === 'symlink';
  }

  // The seven actions whose page is the field for a name. Rename asks for the
  // item's new name; Duplicate for the name of the copy, and offers one; New
  // directory and New file for the name of what they make, and offer none.
  // Extract asks for the name of what the archive is unpacked as, Compress
  // for the name of the archive, and Create symlink for the name of the link,
  // and all three offer one.
  //   asks      what the field is for, before the item's name
  //   makes     for an action that makes a new item: what it is, 'directory'
  //             or 'file'. Such an action is about the panel's directory and
  //             has no item, so `row` is not given to it.
  //   request   what is asked of the Commander, and `answer`, the type of the
  //             line that says it was done
  //   offered   the name the field opens with, from the first item, the
  //             names that are taken, and all the items
  //   selected  how much of that name is selected, where it is not what
  //             stemLength says
  //   own       the name that needs no saying that it is taken: the item's
  //             own for Rename, none for Duplicate
  //   check     whether the name in the field can be used, where that is more
  //             than renameCheck
  //   options   what the page has under the field besides, as elements
  //   panel     for an action that does not work in the directory of the
  //             items: the panel that lists the one it does
  //   asked     what is sent of it to the Commander, where that is more than
  //             the item and the name
  //   stays     for an action whose page stays when it is done, and shows how
  //             far it is while it runs (wizardArchive); the others close
  //   waiting   what the page says while the Commander works on it
  //   stopped   what it says after that was stopped
  const NAME_ACTIONS = {
    rename: {
      asks: 'New name for',
      request: 'rename', answer: 'renamed',
      offered: row => row.name,
      own: row => row.name,
      waiting: row => ({ what: 'the new name of ' + row.name }),
      stopped: () => 'Stopped.',
    },
    duplicate: {
      asks: 'Name of the copy of',
      request: 'duplicate', answer: 'duplicated',
      offered: (row, taken) => duplicateName(row.name, row.kind === 'dir', taken),
      own: () => '',
      // How much is copied, once the Commander says; how long it takes, until then.
      waiting: row => {
        let copied = { items: 0, bytes: 0 };
        return {
          onLine: line => { if (line.type === 'progress') copied = line; },
          text: seconds => copied.items
            ? 'Copying \u2026 ' + plural(copied.items, 'item', 'items') + ', ' + formatSize(copied.bytes)
            : 'Copying ' + row.name + ' \u2026 ' + seconds + ' s',
        };
      },
      stopped: to => 'Stopped. What was copied by then may be left as ' + to + '.partial.',
    },
    newdir: {
      asks: 'Name of the new directory',
      makes: 'directory',
      request: 'create', answer: 'created',
      offered: () => '',
      own: () => '',
      waiting: () => ({ what: 'the new directory' }),
      stopped: to => 'Stopped. ' + to + ' may have been made by then.',
    },
    newfile: {
      asks: 'Name of the new file',
      makes: 'file',
      request: 'create', answer: 'created',
      offered: () => '',
      own: () => '',
      waiting: () => ({ what: 'the new file' }),
      stopped: to => 'Stopped. ' + to + ' may have been made by then.',
    },
    symlink: {
      asks: 'Name of the symlink to',
      request: 'symlink', answer: 'created',
      offered: row => symlinkName(row.name, row.kind === 'dir', namesBesideSymlink()),
      own: () => '',
      check: typed => {
        const check = renameCheck('', typed, namesBesideSymlink());
        if (check.why && wizard.symlink.into === 'other') check.why = check.why.replace(/ here\.$/, ' in the other panel.');
        return check;
      },
      options: () => {
        const symlink = wizard.symlink;
        return [
          searchOption('Put it', symlink.places, symlink.into, 'Tab', putSymlink),
          searchOption('Target', SYMLINK_TARGETS, symlink.target, 'Shift Tab', id => { symlink.target = id; }),
          wizardPart('div', 'cmd-wizard-keys', SYMLINK_TARGETS.find(target => target.id === symlink.target).about),
        ];
      },
      panel: symlinkPanel,
      asked: (row, to) => ({
        directory: wizard.origin, name: row.name, in: symlinkPanel().path, to, target: wizard.symlink.target,
      }),
      waiting: () => ({ what: 'the symlink' }),
      stopped: to => 'Stopped. ' + to + ' may have been made by then.',
    },
    extract: {
      asks: 'Name for what is in',
      request: 'extract', answer: 'extracted',
      stays: true,
      offered: (row, taken) => extractName(row.name, taken),
      // The whole name of a directory, and a file's name up to its ending.
      selected: (offered, row) => archiveOf(row.name).kind === 'gz' ? stemLength(offered, false) : offered.length,
      own: () => '',
      stopped: to => 'Stopped. What was unpacked by then may be left as ' + to + '.partial, to be deleted.',
    },
    compress: {
      asks: 'Name of the archive of',
      request: 'compress', answer: 'compressed',
      stays: true,
      offered: (row, taken, rows) => archiveName(rows.map(one => one.name), taken),
      // Up to the ending that says the kind, so that typing keeps it.
      selected: offered => archiveOf(offered).stem.length,
      own: () => '',
      check: (typed, rows, taken) => archiveNameCheck(typed, rows, taken),
      stopped: to => 'Stopped. An unfinished archive may be left as ' + to + '.partial, to be deleted.',
    },
  };

  // The name action that is chosen, and whether the name in the field can be
  // used for it (renameCheck).
  function nameAction() { return NAME_ACTIONS[wizard.choices[wizard.chosen].id]; }
  function nameCheck() {
    const action = nameAction();
    if (action.check) return action.check(wizard.field.value, wizard.subject, wizard.siblings);
    return renameCheck(action.own(wizard.subject[0]), wizard.field.value, wizard.siblings);
  }

  // After the name in the field changed: says why it cannot be used, and has
  // the button that starts the action follow. What the last try said goes
  // when the name is another; while it stands, it is the one thing said.
  function nameTyped() {
    const check = nameCheck();
    if (wizard.failure && !wizard.running && wizard.field.value !== wizard.triedName) {
      wizard.failure = null;
      outcomeOfWizard();
    }
    wizard.hint.textContent = wizard.failure ? '' : (check.why || '');
    if (wizard.nameButton) wizard.nameButton.disabled = !check.ok || wizard.running;
  }

  // After what is in the field changed: the page of Go to reads it as a path,
  // the page of Search as a text to search for, and the pages that ask for a
  // name as a name.
  function fieldTyped() {
    const id = wizard.choices[wizard.chosen].id;
    if (id === 'goto') pathFieldTyped();
    else if (id === 'search') searchFieldTyped();
    else nameTyped();
  }

  // After the path in the field of Go to changed: says why it cannot be read
  // as one, and has the button that goes there follow. What the last try said
  // goes when the path is another; while it stands, it is the one thing said.
  function pathFieldTyped() {
    const typed = pathTyped(wizard.field.value);
    if (wizard.failure && !wizard.running && wizard.field.value !== wizard.triedName) {
      wizard.failure = null;
      outcomeOfWizard();
    }
    wizard.hint.textContent = wizard.failure ? '' : (typed.why || '');
    if (wizard.nameButton) wizard.nameButton.disabled = typed.why !== null || wizard.running;
  }

  // Puts the path of the panel's directory in the field of Go to as its page
  // opens, all of it selected: a paste takes its place, and typing can start
  // from it.
  function pathFieldOpens() {
    wizard.field.value = wizard.listing.path || '';
    wizard.field.readOnly = false;
    wizard.field.select();
    wizard.triedName = null;
  }

  // Goes to the path in the field of Go to: the panel the wizard was opened
  // on lists it, and the wizard closes. A path that leads to a file, or to
  // anything else that is no directory, has its directory listed, with the
  // cursor on the item. A path that cannot be opened stays in the field, with
  // what the Commander said about it, and the panel stays where it was.
  async function wizardGoTo() {
    const mine = wizard;
    const typed = pathTyped(mine.field.value);
    if (typed.why !== null) return;
    const ticket = ++mine.asked;
    mine.running = true;
    mine.failure = null;
    mine.triedName = mine.field.value;
    mine.field.readOnly = true;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const stillOpen = () => wizard === mine && ticket === mine.asked;
    const failed = answer => {
      mine.running = false;
      mine.field.readOnly = false;
      mine.failure = answer.kind === 'stopped' ? 'Stopped.' : answer.error;
      renderWizard();
    };
    // Where the path starts. The home directory is the Commander's to tell:
    // it lists it when it is asked for no path.
    let base = '/';
    if (typed.from === 'here') base = mine.listing.path || '/';
    if (typed.from === 'home') {
      const home = await ask('list', { path: '' }, mine, { what: 'the home directory' });
      if (!stillOpen()) return;
      if (home.type === 'error') return failed(home);
      base = home.path;
    }
    const path = pathFrom(base, typed.rest);
    let answer = await ask('list', { path }, mine, { what: nameOf(path) });
    if (!stillOpen()) return;
    let cursorName = null;
    if (answer.type === 'error' && answer.kind === 'not_a_directory' && path !== '/') {
      cursorName = nameOf(path);
      answer = await ask('list', { path: pathFrom(path, '..') }, mine, { what: nameOf(path) });
      if (!stillOpen()) return;
    }
    if (answer.type === 'error') return failed(answer);
    const panel = mine.listing;
    closeWizard();
    panel.asked++;   // an answer the panel still waits for is not shown over this one
    showListing(panel, answer, cursorName);
    // From the inspector, the item under the cursor of the new listing is shown.
    inspectCurrent(true);
  }

  // Reads the favorites from the host, for the page of Favorites, each time
  // the page opens: they may have been edited since. The first one is chosen.
  // The request is the wizard's one request, so Esc and closing the wizard
  // end it.
  async function wizardFavorites() {
    const mine = wizard;
    const ticket = ++mine.asked;
    if (mine.request) mine.request.abort();
    const request = mine.request = new AbortController();
    mine.asking = true;
    mine.favorites = null;
    mine.favoritesFailure = null;
    mine.favoriteTyped = '';
    mine.favoriteKeysAhead = [];
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    let read = null;
    try {
      const response = await fetch(FAVORITES_URL, { signal: request.signal, cache: 'no-store' });
      if (response.ok) read = favoritesOf(await response.json());
    } catch (error) {
      // No answer, or one that is no JSON: `read` stays null.
    }
    if (mine.request === request) mine.request = null;
    if (wizard !== mine || ticket !== mine.asked) return;   // closed, or left
    mine.asking = false;
    if (!read) {
      mine.favoritesFailure = 'The favorites could not be read from the page this Commander is on.';
      mine.failure = mine.favoritesFailure;
      renderWizard();
      return;
    }
    mine.favorites = read;
    chooseFavorite(read.favorites.length ? 0 : -1);
    // The keys that were pressed meanwhile, up to the Enter that goes.
    const ahead = mine.favoriteKeysAhead;
    mine.favoriteKeysAhead = [];
    const goes = ahead.indexOf('Enter');
    (goes < 0 ? ahead : ahead.slice(0, goes)).forEach(favoriteKeyPressed);
    renderWizard();
    if (goes >= 0) wizardGoToFavorite();
  }

  // Goes to the chosen favorite: the panel the wizard was opened on lists
  // its directory, and the wizard closes. A favorite that cannot be listed
  // stays chosen, with what the Commander said about its path, and the panel
  // stays where it was.
  async function wizardGoToFavorite() {
    const mine = wizard;
    const favorite = mine.favorites ? mine.favorites.favorites[mine.favoriteChosen] : null;
    if (!favorite) return;
    const ticket = ++mine.asked;
    mine.running = true;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const answer = await ask('list', { path: favorite.path }, mine, { what: favorite.name });
    if (wizard !== mine || ticket !== mine.asked) return;   // closed while it ran
    if (answer.type === 'error') {
      mine.running = false;
      mine.failure = answer.kind === 'stopped' ? 'Stopped.' : answer.error;
      renderWizard();
      return;
    }
    const panel = mine.listing;
    closeWizard();
    panel.asked++;   // an answer the panel still waits for is not shown over this one
    showListing(panel, answer, null);
    // From the inspector, the item under the cursor of the new listing is shown.
    inspectCurrent(true);
  }

  // What the page of Search keeps: where the search looks and how it reads
  // its text, and of the search that ran last what the Commander said at its
  // end (`found`, nothing while it runs and after it was stopped), where it
  // ran (`directory`, `ranIn`), how many finds and files the list has, and
  // the file of the last find, which the next find may be in too. A wizard
  // starts with the choices of the search before.
  function newSearch() {
    return {
      looksIn: lastSearch.looksIn, readsAs: lastSearch.readsAs,
      found: null, directory: '', ranIn: lastSearch.looksIn, hits: 0, files: 0, lastPath: null,
    };
  }

  // Puts the text of the search before in the field of Search as its page
  // opens, all of it selected, and empties the list of finds.
  function searchFieldOpens() {
    wizard.search = newSearch();
    wizard.results.replaceChildren();
    wizard.field.value = lastSearch.text;
    wizard.field.readOnly = false;
    wizard.field.select();
    wizard.triedName = null;
  }

  // After the text in the field of Search changed: the button that searches
  // is off while there is no text. What the last try said goes when the text
  // is another.
  function searchFieldTyped() {
    if (wizard.failure && !wizard.running && wizard.field.value !== wizard.triedName) {
      wizard.failure = null;
      outcomeOfWizard();
    }
    if (wizard.nameButton) wizard.nameButton.disabled = wizard.field.value === '' || wizard.running;
  }

  // One of the two choices of the page of Search, as a row: what is chosen
  // (`what`), a button for each of `choices` with the one whose id is
  // `chosenId` marked, and the key that goes to the next of them. `choose`
  // takes the id of a button that is clicked. Nothing is chosen while a
  // search runs, and a choice that says `why` is off. The page of Create
  // symlink has such rows too.
  function searchOption(what, choices, chosenId, keyName, choose) {
    const row = wizardPart('div', 'cmd-wizard-options');
    const buttons = wizardPart('span', 'set');
    buttons.setAttribute('role', 'radiogroup');
    buttons.setAttribute('aria-label', what);
    choices.forEach(choice => {
      const button = wizardPart('button', choice.id === chosenId ? 'on' : '', choice.label);
      button.type = 'button';
      button.setAttribute('role', 'radio');
      button.setAttribute('aria-checked', String(choice.id === chosenId));
      button.disabled = wizard.running || !!choice.why;
      if (choice.why) button.title = choice.why;
      button.addEventListener('click', () => { choose(choice.id); renderWizard(); });
      buttons.append(button);
    });
    row.append(wizardPart('span', 'what', what), buttons, wizardPart('kbd', '', keyName));
    return row;
  }

  // How far one press of an arrow key scrolls the list of finds, in pixels.
  const FINDS_SCROLLED_BY_ARROW = 40;

  // The keys the page of Search reads before its field does: Tab goes to the
  // next place to look in, and Shift + Tab to the next way to read the text;
  // the arrows and the page keys scroll the list of finds, since the field
  // has one line and no use for them. Returns whether the key was one of these.
  function searchKey(event) {
    const search = wizard.search;
    if (event.key === 'Tab') {
      if (wizard.running) return true;
      if (event.shiftKey) search.readsAs = choiceAfter(SEARCH_READINGS, search.readsAs);
      else search.looksIn = choiceAfter(SEARCH_PLACES, search.looksIn);
      renderWizard();
      return true;
    }
    const page = wizard.results.clientHeight - FINDS_SCROLLED_BY_ARROW;
    const scrolls = {
      ArrowDown: FINDS_SCROLLED_BY_ARROW, ArrowUp: -FINDS_SCROLLED_BY_ARROW, PageDown: page, PageUp: -page,
    }[event.key];
    if (scrolls === undefined) return false;
    wizard.results.scrollTop += scrolls;
    return true;
  }

  // Adds a find to the list of finds of the wizard `ofWizard`. A name that
  // was found is a row with its path, from the directory that was searched
  // on, and a directory has a slash at its end. A line that was found is a
  // row with its number and the text around the find, the find itself
  // marked; the file it is in is named once, in a row over its lines.
  function showFind(ofWizard, hit) {
    const search = ofWizard.search;
    const below = pathBelow(search.directory, hit.path);
    search.hits++;
    if (!hit.place) {
      const row = wizardPart('div', 'name', hit.kind === 'dir' ? below + '/' : below);
      row.title = hit.path;
      ofWizard.results.append(row);
      return;
    }
    if (hit.path !== search.lastPath) {
      search.lastPath = hit.path;
      search.files++;
      const file = wizardPart('div', 'file', below);
      file.title = hit.path;
      ofWizard.results.append(file);
    }
    const text = wizardPart('span', 'text');
    text.append(hit.place.before, wizardPart('mark', '', hit.place.matched), hit.place.after);
    const row = wizardPart('div', 'line');
    row.append(wizardPart('span', 'number', String(hit.place.line)), text);
    ofWizard.results.append(row);
  }

  // Searches for the text in the field of Search, below the directory of the
  // panel the wizard was opened on. The finds are listed as the Commander
  // sends them, and the wizard stays open on them. A search that is stopped,
  // or that the Commander refuses, as for a regular expression the matching
  // program does not take, says so on the page; what was found by then stays.
  async function wizardSearch() {
    const mine = wizard;
    const text = mine.field.value;
    if (text === '') return;
    const ticket = ++mine.asked;
    const stillOpen = () => wizard === mine && ticket === mine.asked;
    const search = mine.search;
    lastSearch = { text, looksIn: search.looksIn, readsAs: search.readsAs };
    Object.assign(search, {
      found: null, directory: mine.listing.path || '/', ranIn: search.looksIn, hits: 0, files: 0, lastPath: null,
    });
    mine.running = true;
    mine.failure = null;
    mine.triedName = text;
    mine.field.readOnly = true;
    mine.results.replaceChildren();
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    let searched = 0;
    const answer = await ask('search',
      { path: search.directory, text, in: search.looksIn, as: search.readsAs }, mine, {
        after: 0,
        onLine: line => {
          if (!stillOpen()) return;
          if (line.type === 'progress') searched = line.items;
          else if (line.type === 'hit') showFind(mine, line);
        },
        text: () => searchingInWords(search.ranIn, searched, search.hits),
      });
    if (!stillOpen()) return;   // closed, left, or searched again
    mine.running = false;
    mine.field.readOnly = false;
    if (answer.type === 'searched') search.found = answer;
    else if (answer.type === 'error') mine.failure = answer.kind === 'stopped' ? 'Stopped.' : answer.error;
    else mine.failure = 'The search ended early.';
    renderWizard();
  }

  // ---- Compare ----

  // The last comparison: the directories, the way they were compared, what
  // was found, and when. The page of Compare opens with it while the panels
  // still list those directories, or one place below both, so that the reader
  // can go from difference to difference.
  let lastComparison = null;
  const COMPARISON_KEPT_FOR = 30 * 60 * 1000;

  // The page of Compare opens: with the last comparison, or with a new one.
  function comparePageOpens() {
    const last = lastComparison;
    if (last && Date.now() - last.at < COMPARISON_KEPT_FOR && isComparisonOf(last, panels[0].path, panels[1].path)) {
      showComparison(last, last.group, last.chosen);
    } else {
      wizardCompare(wizard.comparing.by);
    }
  }

  // Compares the directories of the two panels. It starts as the page opens,
  // since it only reads, and can be stopped. After a difference was shown in
  // the panels, it is the directories that were compared that are compared
  // again, not the place below them that the panels list since.
  async function wizardCompare(by) {
    const mine = wizard;
    if (mine.running) return;
    const ticket = ++mine.asked;
    const last = mine.comparing.found;
    const [left, right] = last ? [last.left, last.right] : panels.map(panel => panel.path);
    Object.assign(mine.comparing, { by, shown: [], chosen: 0, group: null, stale: true });
    mine.running = true;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    let far = { items: 0, bytes: 0 };
    renderWizard();
    const answer = await ask('compare', { left, right, by }, mine, {
      after: 0,
      onLine: line => { if (line.type === 'progress') far = line; },
      text: () => 'Comparing \u2026 ' + plural(far.items, 'item', 'items') + (far.bytes ? ', ' + formatSize(far.bytes) + ' read' : ''),
    });
    if (wizard !== mine || ticket !== mine.asked) return;   // closed, or left
    mine.running = false;
    if (answer.type === 'compared') {
      lastComparison = { left: answer.left, right: answer.right, by, comparison: answer.comparison, at: Date.now(), group: null, chosen: 0 };
      showComparison(lastComparison, null, 0);
    } else if (answer.type === 'error') {
      mine.failure = answer.kind === 'stopped' ? 'Stopped.' : answer.error;
    } else {
      mine.failure = 'The comparing ended early.';
    }
    renderWizard();
  }

  // Puts a comparison on the page, with the differences of `group` listed, or
  // all of them for null, and the one at `chosen` chosen.
  function showComparison(found, group, chosen) {
    const comparing = wizard.comparing;
    const shown = found.comparison.differences.filter(difference => !group || difference.how === group);
    Object.assign(comparing, { by: found.by, found, group, shown, stale: false });
    comparing.list.replaceChildren(...shown.map((difference, index) => {
      const row = wizardPart('div', 'difference');
      const path = wizardPart('span', 'path');
      path.append(wizardPart('bdi', '', difference.path + (difference.kind === 'dir' ? '/' : '')));
      if (difference.items > 1) path.append(wizardPart('span', 'items', plural(difference.items, 'item', 'items')));
      const side = one => wizardPart('span', 'side', one ? formatSize(one.bytes) : '\u2014');
      row.title = difference.path + ['left', 'right'].map(name => difference[name]
        ? '\n' + name + ': ' + formatSize(difference[name].bytes) + ', modified ' + formatTime(difference[name].mtime) : '').join('');
      row.append(wizardPart('i', 'cc-' + difference.how), path, side(difference.left), side(difference.right));
      row.addEventListener('click', () => chooseDifference(index));
      row.addEventListener('dblclick', () => { chooseDifference(index); wizardShowDifference(); });
      return row;
    }));
    comparing.list.scrollTop = 0;
    chooseDifference(chosen);
  }

  function chooseDifference(index) {
    const comparing = wizard.comparing, rows = comparing.list.children;
    comparing.chosen = Math.max(0, Math.min(rows.length - 1, index));
    [...rows].forEach((row, at) => row.classList.toggle('chosen', at === comparing.chosen));
    if (rows[comparing.chosen] && comparing.list.isConnected) rows[comparing.chosen].scrollIntoView({ block: 'nearest' });
    Object.assign(comparing.found, { group: comparing.group, chosen: comparing.chosen });
  }

  // What the page of Compare shows of the comparison.
  function comparisonParts() {
    const comparing = wizard.comparing;
    if (!comparing.found || comparing.stale) return [];
    const { comparison, by, at } = comparing.found, groups = groupsFound(comparison);
    const parts = [];
    if (groups.length) {
      const bar = wizardPart('div', 'cmd-compare-bar');
      bar.setAttribute('aria-hidden', 'true');   // the counts under it say the same
      const table = wizardPart('div', 'cmd-compare-groups');
      groups.forEach(group => {
        const { items, bytes } = comparison.groups[group.id];
        const segment = wizardPart('i', 'cc-' + group.id);
        segment.style.flexGrow = items;
        bar.append(segment);
        const row = wizardPart('button', comparing.group === group.id ? 'on' : '');
        row.type = 'button';
        row.disabled = group.id === 'same';
        row.append(wizardPart('i', 'cc-' + group.id), wizardPart('span', 'label', group.label),
          wizardPart('span', 'number', plural(items, 'item', 'items')), wizardPart('span', 'number', formatSize(bytes)));
        row.addEventListener('click', () => {
          showComparison(comparing.found, comparing.group === group.id ? null : group.id, 0);
          renderWizard();
        });
        table.append(row);
      });
      parts.push(bar, table);
    }
    const old = Date.now() - at > 60000 ? ' Compared ' + timeAgo(at / 1000, Date.now() / 1000) + '.' : '';
    parts.push(wizardPart('div', 'cmd-wizard-total', comparisonInWords(comparison, by) + old));
    if (comparison.differences.length) {
      const head = wizardPart('div', 'cmd-compare-head difference');
      head.append(wizardPart('i', ''), wizardPart('span', 'path', ''), wizardPart('span', 'side', 'Left'), wizardPart('span', 'side', 'Right'));
      const keys = wizardPart('div', 'cmd-wizard-keys');
      keys.append(wizardPart('kbd', '', '\u2191 \u2193'), ' choose  ', wizardPart('kbd', '', '\u2190 \u2192'), ' which differences are listed');
      parts.push(head, comparing.list, keys);
    }
    return parts;
  }

  // The keys the page of Compare has beside Enter and Esc. Returns whether
  // the key was one of these.
  function compareKey(event) {
    const comparing = wizard.comparing;
    if (event.key === 'Tab' || event.key === 'r' || event.key === 'R') {
      if (event.repeat || event.metaKey || event.ctrlKey) return true;
      wizardCompare(event.key === 'Tab' ? choiceAfter(COMPARE_WAYS, comparing.by) : comparing.by);
      return true;
    }
    if (wizard.running || !comparing.found || comparing.stale) return false;
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      showComparison(comparing.found, groupAfter(comparing.found.comparison, comparing.group, event.key === 'ArrowRight' ? 1 : -1), 0);
      renderWizard();
      return true;
    }
    const last = comparing.shown.length, end = endOfKey(event), page = pageOfKey(event);
    let steps = { ArrowUp: -1, ArrowDown: 1, PageUp: -8, PageDown: 8, Home: -last, End: last }[event.key];
    if (end) steps = end === 'top' ? -last : last;
    else if (page) steps = page === 'up' ? -8 : 8;
    if (steps === undefined) return false;
    chooseDifference(comparing.chosen + steps);
    return true;
  }

  // Shows the chosen difference in both panels: each lists the directory it
  // is in, with the cursor on it where that side has it. An inspector over a
  // panel is hidden first.
  function wizardShowDifference() {
    const { found, shown, chosen } = wizard.comparing;
    const difference = shown[chosen];
    if (!difference || wizard.running || keptByUnsavedEdit()) return;
    closeWizard();
    if (inspecting()) toggleInspector();
    ['left', 'right'].forEach((side, index) => {
      const place = placeOfDifference(found[side], difference.path);
      openDir(panels[index], place.directory, difference[side] ? place.name : null);
    });
    // The keyboard goes to a panel that has the item.
    setActive(difference[active === 0 ? 'left' : 'right'] ? active : other(active));
  }

  // Puts a name in the field as its page opens: the item's own for Rename,
  // one for the copy for Duplicate, with the part before the ending selected;
  // none for a new item.
  function nameFieldOpens() {
    if (onSymlinkPage()) wizard.symlink.into = wizard.symlink.places.find(place => !place.why).id;
    nameFieldFilled();
  }

  function nameFieldFilled() {
    const row = wizard.subject[0];
    const action = nameAction();
    const offered = action.offered(row, wizard.siblings, wizard.subject);
    wizard.symlink.offered = wizard.field.value = offered;
    wizard.field.readOnly = false;
    wizard.field.setSelectionRange(0, action.selected
      ? action.selected(offered, row)
      : stemLength(offered, !!row && row.kind === 'dir'));
    wizard.triedName = null;
  }

  // What Enter does. On the list of actions and on a page that only tells,
  // it goes to the next page; the second page of a delete, a copy or a move
  // lets it through only when the counting or the looking is done and nothing
  // stands in the way, and counts or looks again after one that failed. On an
  // action's last page, it starts the action.
  function wizardNext() {
    const chosen = wizard.choices[wizard.chosen];
    if (!chosen) return;
    const steps = stepsOf(chosen);
    const at = steps.indexOf(wizard.step);
    // The page of an upload or a download is the last one, and Enter starts
    // nothing on it.
    if (['upload', 'download'].includes(chosen.id) && wizard.step !== 'choose') return;
    if (at === steps.length - 1) return wizardRun();
    if (chosen.id === 'delete' && wizard.step === 'review') {
      if (wizard.failure) return wizardAssess();
      if (!mayDelete(wizard.assessment)) return;
    }
    if (isTransfer(chosen) && wizard.step === 'review') {
      if (wizard.failure) return wizardSurvey();
      if (!mayTransfer(wizard.survey)) return;
    }
    if (chosen.id === 'open' && wizard.step === 'review') {
      // Open's page starts the app itself, unless the chosen row is the way
      // on to the apps.
      const way = rowsOfOpen()[wizard.openChosen];
      if (!way.available) return;
      if (way.id === 'default') return wizardOpen({});
      if (wizard.openers.system_chooser) return wizardOpen({ chooser: true });
      wizard.appChosen = 0;
    }
    wizard.failure = null;
    wizard.step = steps[at + 1];
    if (chosen.id === 'open' && wizard.step === 'review') wizardOpeners();
    if (chosen.id === 'delete' && wizard.step === 'review') wizardAssess();
    if (isTransfer(chosen) && wizard.step === 'review') wizardSurvey();
    if (NAME_ACTIONS[chosen.id] && wizard.step === 'review') nameFieldOpens();
    if (chosen.id === 'goto' && wizard.step === 'review') pathFieldOpens();
    if (chosen.id === 'search' && wizard.step === 'review') searchFieldOpens();
    if (chosen.id === 'favorites' && wizard.step === 'review') wizardFavorites();
    if (chosen.id === 'compare' && wizard.step === 'review') comparePageOpens();
  }

  // What Esc does: to the page before, and out of the wizard from its first
  // page. An action that runs is stopped instead, and the page stays; a
  // counting or a looking is given up, because its page is left. On the
  // page of an action that is over, it closes the wizard, as any key does
  // when the action ended well (wizardKey).
  function wizardBack() {
    const chosen = wizard.choices[wizard.chosen];
    // A download is the browser's and goes on without its page, so the page
    // is closed whether the download runs or is over.
    if (chosen && chosen.id === 'download' && wizard.step !== 'choose') return closeWizard();
    if (wizard.running) return stop(wizard);
    if (wizard.finished) return closeWizard();
    const at = WIZARD_STEPS.indexOf(wizard.step);
    if (at === 0) return closeWizard();
    wizard.step = WIZARD_STEPS[at - 1];
    wizard.failure = null;
    if (wizard.step === 'choose') {
      wizard.asked++;
      stop(wizard);
      wizard.assessing = false;
      wizard.assessment = null;
      wizard.surveying = false;
      wizard.survey = null;
      wizard.asking = false;
      wizard.openers = null;
      wizard.openersFailure = null;
      wizard.favorites = null;
      wizard.favoritesFailure = null;
      wizard.favoriteTyped = '';
    }
  }

  // The items the wizard acts on, as a request names them.
  function itemsOfWizard(ofWizard) {
    return { directory: ofWizard.origin, names: ofWizard.subject.map(row => row.name) };
  }

  // Counts what the delete would take with it, and asks what stands in the
  // way. The line that says how far the counting is has a Stop button.
  async function wizardAssess() {
    const mine = wizard;
    const ticket = ++mine.asked;
    let counted = { items: 0, bytes: 0 };
    mine.assessing = true;
    mine.assessment = null;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const answer = await ask('assess', itemsOfWizard(mine), mine, {
      after: 0,
      onLine: line => { if (line.type === 'progress') counted = line; },
      text: () => 'Counting \u2026 ' + plural(counted.items, 'item', 'items') + ', ' + formatSize(counted.bytes),
    });
    if (wizard !== mine || ticket !== mine.asked) return;   // closed, left, or asked again
    mine.assessing = false;
    if (answer.type === 'assessment') mine.assessment = answer;
    else mine.failure = answer.type === 'error' ? answer.error : 'The counting ended early.';
    renderWizard();
  }

  // Starts the chosen action on its last page: Reveal, Rename, Duplicate,
  // Sort, Delete, Copy, Move, Extract, Compress, Open with a chosen app, or
  // Swap, Copy path, Reload, Size bars, Thumbnails, Download and Upload, whose
  // last page is the list.
  function wizardRun() {
    const chosen = wizard.choices[wizard.chosen];
    if (wizard.running || wizard.finished) return;
    if (chosen.id === 'swap') { closeWizard(); swapPanels(); }
    else if (chosen.id === 'compare') wizardShowDifference();
    else if (chosen.id === 'sizes') {
      const listing = wizard.listing;
      closeWizard();
      toggleSizeBars(listing);
    }
    else if (chosen.id === 'thumbnails') {
      const listing = wizard.listing;
      closeWizard();
      toggleThumbnails(listing);
    }
    else if (chosen.id === 'sort') {
      const listing = wizard.listing, order = SORT_ORDERS[wizard.sortChosen].id;
      closeWizard();
      sortPanel(listing, order);
    }
    else if (chosen.id === 'reload') {
      const listing = wizard.listing;
      closeWizard();
      reloadPanel(listing);
    }
    else if (chosen.id === 'newtab') {
      const listing = wizard.listing;
      closeWizard();
      openTab(listing, listing.shown);
    }
    else if (chosen.id === 'closetab') {
      const listing = wizard.listing;
      closeWizard();
      closeTab(listing, listing.shown);
    }
    else if (chosen.id === 'goto') wizardGoTo();
    else if (chosen.id === 'favorites') {
      if (wizard.favoritesFailure) wizardFavorites();
      else if (wizard.asking) wizard.favoriteKeysAhead.push('Enter');   // done once they are read
      else wizardGoToFavorite();
    }
    else if (chosen.id === 'search') wizardSearch();
    else if (chosen.id === 'paths') wizardCopyPaths();
    else if (chosen.id === 'download') wizardDownload();
    else if (chosen.id === 'upload') wizardUpload();
    else if (chosen.id === 'reveal') wizardReveal();
    else if (chosen.id === 'open') wizardOpen({ app: wizard.openers.apps[wizard.appChosen].id });
    else if (NAME_ACTIONS[chosen.id] && NAME_ACTIONS[chosen.id].stays) wizardArchive();
    else if (NAME_ACTIONS[chosen.id]) wizardWithName();
    else if (chosen.id === 'delete' && mayDelete(wizard.assessment)) wizardDelete();
    else if (isTransfer(chosen) && mayTransfer(wizard.survey)) wizardTransfer();
  }

  // Renames the item to the name in the field, makes a copy of it or a
  // symlink to it under that name, or makes a new directory or file of that
  // name. The wizard closes
  // when that is done, and the panels that list the directory list it again,
  // with the cursor on the item under its new name, on the copy, or on the
  // new item. A refusal stays on the page, in the Commander's
  // words, with the name still in the field. The directory is listed again
  // then too: what was stopped may have been done, or have left something.
  async function wizardWithName() {
    const mine = wizard;
    const action = nameAction();
    const row = mine.subject[0];
    const to = mine.field.value;
    if (!nameCheck().ok) return;
    const ticket = ++mine.asked;
    mine.running = true;
    mine.failure = null;
    mine.triedName = to;
    mine.field.readOnly = true;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    // What is asked: a new item of a kind under the name, or the item under
    // its name and the name it or its copy is to have.
    let asked = { directory: mine.origin, name: row && row.name, to };
    if (action.makes) asked = { directory: mine.origin, name: to, kind: action.makes };
    else if (action.asked) asked = action.asked(row, to);
    const madeIn = action.panel ? action.panel() : null;
    const directory = madeIn ? madeIn.path : mine.origin;
    if (mine.choices[mine.chosen].id === 'symlink') lastSymlinkTarget = mine.symlink.target;
    const answer = await ask(action.request, asked, mine, action.waiting(row));
    const done = answer.type === action.answer;
    const stillOpen = wizard === mine && ticket === mine.asked;
    if (stillOpen && done) closeWizard();
    // The cursor goes to the item under its new name or to the copy, where it
    // was on the item; to a new item in the panel the wizard was opened on; and
    // to a symlink in the panel that lists the directory it was put in.
    let cursorGoes = null;
    if (done && madeIn) cursorGoes = { on: madeIn, to };
    else if (done) cursorGoes = action.makes ? { on: mine.listing, to } : { from: row.name, to };
    await listAgain(directory, cursorGoes);
    if (!stillOpen || done || wizard !== mine || ticket !== mine.asked) return;   // done, closed, or left
    mine.running = false;
    mine.field.readOnly = false;
    mine.failure = answer.kind === 'stopped' ? action.stopped(to) : answer.error;
    const listing = panels.find(panel => panel.path === mine.origin);
    if (listing) mine.siblings = listing.listed.map(one => one.name);
    renderWizard();
  }

  // Unpacks the archive as the name in the field, or packs the items into an
  // archive of that name. Once that is done the page stays and can only be
  // closed: it says what was done, how long it took and how fast it was. The
  // panels that list the directory list it again, with the cursor on what
  // was made. A refusal stays on the page, in the Commander's words, with the
  // name still in the field, and the directory is listed again then too:
  // what was stopped may have left something.
  async function wizardArchive() {
    const mine = wizard;
    const action = nameAction();
    const unpacking = mine.choices[mine.chosen].id === 'extract';
    const row = mine.subject[0];
    const names = mine.subject.map(one => one.name);
    const to = mine.field.value;
    if (!nameCheck().ok) return;
    const ticket = ++mine.asked;
    mine.running = true;
    mine.failure = null;
    mine.sent = null;
    mine.triedName = to;
    mine.field.readOnly = true;
    mine.total = null;
    mine.progress = { items: 0, bytes: 0 };
    mine.samples = [];
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const started = performance.now();
    const asked = unpacking
      ? { directory: mine.origin, name: row.name, to }
      : { directory: mine.origin, names, to };
    const answer = await ask(action.request, asked, mine, {
      after: 0,
      // The lines say how much there is and how far it is, as those of a copy
      // do, which brings the bar onto the page and moves it.
      onLine: line => { if (wizard === mine && ticket === mine.asked) transferLine(mine, line); },
      text: seconds => {
        // Until the Commander says how much there is, it looks at the archive,
        // or counts what there is to pack.
        if (!mine.total) {
          return (unpacking ? 'Unpacking ' + row.name : 'Counting what there is to pack') + ' \u2026 ' + seconds + ' s';
        }
        const left = secondsLeft(mine.samples, mine.total.bytes);
        return unpacking
          ? unpackingInWords(mine.progress, mine.total, left)
          : packingInWords(mine.progress, mine.total, left);
      },
    });
    const took = performance.now() - started;
    const done = answer.type === action.answer;
    const stillOpen = () => wizard === mine && ticket === mine.asked;
    if (stillOpen()) {
      mine.running = false;
      if (done && unpacking) {
        // How fast it was is told by the size of the archive, which its
        // listing gave; a link to an archive has none there.
        const bytes = row.kind === 'file' && typeof row.size === 'number' ? row.size : null;
        mine.sent = extractedInWords(row.name, to, archiveOf(row.name).kind === 'gz', bytes, took);
      } else if (done) {
        mine.sent = compressedInWords(names, to, answer.bytes, took);
      } else if (answer.kind === 'stopped') {
        mine.failure = action.stopped(to);
      } else {
        mine.failure = answer.type === 'error' ? answer.error : 'It ended early.';
      }
      mine.finished = done;
      mine.field.readOnly = done;
      renderWizard();
    }
    // The cursor of the panel the wizard was opened on goes to what was made.
    await listAgain(mine.origin, done ? { on: mine.listing, to } : null);
    if (done || !stillOpen()) return;
    const listing = panels.find(panel => panel.path === mine.origin);
    if (listing) mine.siblings = listing.listed.map(one => one.name);
    renderWizard();
  }

  // Puts the paths of the items on the clipboard, one to a line. When they
  // are there the wizard closes, and the foot of the panel that lists the
  // items says so until the cursor moves. When the browser did not copy, the
  // wizard stays and says that.
  async function wizardCopyPaths() {
    const mine = wizard;
    const ticket = ++mine.asked;
    const paths = mine.subject.map(row => row.path);
    const listing = panels[mine.fromInspector ? other(active) : active];
    const copied = await copyToClipboard(paths.join('\n'));
    if (wizard !== mine || ticket !== mine.asked) return;   // closed meanwhile
    if (copied) {
      closeWizard();
      showFoot(listing, null, copiedInWords(mine.subject.map(row => row.name)));
    } else {
      mine.failure = 'The browser did not copy to the clipboard. An extension that guards the clipboard can be the reason.';
      renderWizard();
    }
  }

  // How long the browser is given between two downloads it is handed: some
  // browsers take only the last of several that come in the same moment.
  const DOWNLOADS_APART = 300;

  // How often the Commander is asked how far the downloads are, and how long
  // the browser is given to ask for a file before the page says that it has
  // not: a browser may first ask the user whether the page may download
  // several files, and hold the others back until then.
  const DOWNLOADS_ASKED_EVERY = 250;
  const DOWNLOAD_AWAITED = 3000;

  // Resolves after `milliseconds`.
  function pause(milliseconds) {
    return new Promise(resolve => setTimeout(resolve, milliseconds));
  }

  // Shows how far the running upload or download of `ofWizard` is, once
  // `bytes` of its files have gone: on the bar, and in the line under it,
  // which begins with `verb` and ends with `also` when that is given.
  function filesMoved(ofWizard, verb, bytes, also) {
    ofWizard.progress.bytes = bytes;
    const now = performance.now();
    ofWizard.samples.push({ at: now, bytes });
    while (ofWizard.samples.length > 2 && now - ofWizard.samples[0].at > SPEED_JUDGED_OVER) ofWizard.samples.shift();
    const percent = Math.round(100 * transferFraction(ofWizard.progress, ofWizard.total));
    ofWizard.bar.firstChild.style.width = percent + '%';
    ofWizard.bar.setAttribute('aria-valuenow', String(percent));
    ofWizard.outcome.textContent =
      filesInWords(verb, ofWizard.progress, ofWizard.total, secondsLeft(ofWizard.samples, ofWizard.total.bytes)) + (also || '');
  }

  // Has the browser save the files among the items, one download each, and
  // shows how far they are on the page of the download. Where they land is
  // the browser's to decide: the page can neither choose that folder nor
  // learn which it is. Nor does a browser tell a page how far a download is,
  // so each download gets a token, the Commander counts what it sends under
  // it, and the page asks the Commander several times a second. The page
  // stays until it is closed, also once every download is over: it then says
  // what went, how long it took and how fast it was. Closing it stops
  // nothing: the browser saves on. For several files a browser may first ask
  // whether this page may download more than one.
  async function wizardDownload() {
    const mine = wizard;
    const ticket = ++mine.asked;
    const stillMine = () => wizard === mine && ticket === mine.asked;
    const files = downloadable(mine.subject).map(row => ({
      name: row.name, path: row.path, size: row.size || 0, token: downloadToken(),
    }));
    mine.step = 'review';
    mine.running = true;
    mine.failure = null;
    mine.result = null;
    mine.sent = null;
    mine.saving = downloadedInWords(files.map(file => file.name), mine.subject.length - files.length);
    mine.total = { items: files.length, bytes: files.reduce((sum, file) => sum + file.size, 0) };
    mine.progress = { items: 0, bytes: 0 };
    mine.samples = [];
    mine.outcome.replaceChildren();   // what a request before left there
    renderWizard();
    filesMoved(mine, 'Downloaded', 0);
    // Every file is handed to the browser, also when the page is closed
    // before the last one's turn: Enter asked for all of them.
    files.forEach((file, index) => {
      setTimeout(() => saveThroughBrowser(file.path, file.name, file.token), index * DOWNLOADS_APART);
    });
    const started = performance.now();
    const tokens = files.map(file => file.token).join(',');
    let so = downloadsSoFar(files, []);
    let failure = null;
    while (so.whole.length + so.kept.length < files.length) {
      await pause(DOWNLOADS_ASKED_EVERY);
      if (!stillMine()) return;
      // No waiting line: the line under the bar is the page's own.
      const answer = await ask('downloads', { tokens }, mine, { after: Infinity });
      if (!stillMine()) return;
      if (answer.type !== 'downloads') {
        failure = 'How far the browser is can no longer be told: ' +
          (answer.type === 'error' ? answer.error : 'the answer ended early') + '. It may still be saving.';
        break;
      }
      so = downloadsSoFar(files, answer.downloads);
      mine.total = { items: files.length - so.kept.length, bytes: so.total };
      mine.progress.items = so.whole.length;
      const awaited = so.notAsked > 0 && performance.now() - started > DOWNLOAD_AWAITED;
      filesMoved(mine, 'Downloaded', so.bytes, awaited
        ? ' · the browser has not asked for ' + plural(so.notAsked, 'file', 'files') + ' yet'
        : '');
    }
    mine.running = false;
    mine.finished = true;
    mine.failure = failure;
    mine.result = { done: so.whole.length, chosen: files.length, kept: so.kept };
    if (so.whole.length) mine.sent = sentInWords('Downloaded', so.whole, so.bytes, performance.now() - started);
    renderWizard();
  }

  // Opens the browser's window for choosing files, and uploads the chosen
  // ones into the directory the wizard was opened on. The wizard stays on
  // its list while the window is open, and goes to the page of the upload
  // once files are chosen.
  async function wizardUpload() {
    const mine = wizard;
    const ticket = ++mine.asked;
    const files = await chooseFiles();
    // Closed or left meanwhile, or nothing chosen.
    if (wizard !== mine || ticket !== mine.asked || files.length === 0) return;
    await uploadFiles(mine, files, []);
  }

  // Uploads `files` into the directory the wizard `mine` was opened on, one
  // after another, on the page of the upload. A file whose name an item has
  // there is not sent. `leftOut` are things that were asked for and cannot
  // be sent at all, each with its name and the reason. The page stays until
  // it is closed, also when every file went: it then says what went, how
  // long it took and how fast it was, and which files stayed behind.
  // Whatever happened, the panels that list the directory list it again,
  // with the cursor on the last file that went.
  async function uploadFiles(mine, files, leftOut) {
    const ticket = ++mine.asked;
    const stillMine = () => wizard === mine && ticket === mine.asked;
    const plan = uploadPlan(files.map(file => file.name), mine.siblings);
    const sent = plan.goes.map(index => files[index]);
    const kept = leftOut.concat(plan.kept);
    const went = [];
    let stopped = false;
    mine.step = 'review';
    mine.running = true;
    mine.failure = null;
    mine.result = null;
    mine.sent = null;
    mine.sending = sent.length;
    mine.total = { items: sent.length, bytes: sent.reduce((sum, file) => sum + file.size, 0) };
    mine.progress = { items: 0, bytes: 0 };
    mine.samples = [];
    mine.outcome.replaceChildren();   // what a request before left there
    renderWizard();
    filesMoved(mine, 'Uploaded', 0);
    const started = performance.now();
    // The bytes of the files that went.
    let before = 0;
    for (const file of sent) {
      const bytesBefore = before;
      const answer = await sendFile(file, mine.origin, mine, bytes => {
        if (stillMine()) filesMoved(mine, 'Uploaded', bytesBefore + bytes);
      });
      if (answer.kind === 'stopped') stopped = true;
      // A wizard that was closed has stopped the request, and sends no more.
      if (stopped || !stillMine()) break;
      if (answer.type === 'received') {
        went.push(file.name);
        before += file.size;
        mine.progress.items += 1;
      } else {
        kept.push({ name: file.name, reason: answer.type === 'error' ? answer.error : 'it ended early' });
        // A file that did not go is not to go any more, so the line and the
        // bar count the others alone.
        mine.total = { items: mine.total.items - 1, bytes: mine.total.bytes - file.size };
      }
      filesMoved(mine, 'Uploaded', before);
    }
    const took = performance.now() - started;
    if (stillMine()) {
      mine.running = false;
      mine.finished = true;
      mine.result = { done: went.length, chosen: files.length + leftOut.length, kept };
      if (went.length) mine.sent = sentInWords('Uploaded', went, before, took);
      if (stopped) {
        mine.failure = 'Stopped. The files uploaded by then are in the directory, and nothing is kept of the one it was at.';
      }
      renderWizard();
    }
    const last = went[went.length - 1];
    await listAgain(mine.origin, last === undefined ? undefined : { on: mine.listing, to: last });
  }

  // Shows the item in the file manager. The wizard closes when it is done,
  // because the file manager's window is the answer; when it fails, the page
  // says why and the action can be started again.
  async function wizardReveal() {
    const mine = wizard;
    const ticket = ++mine.asked;
    const revealed = mine.subject[0];
    mine.running = true;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const answer = await ask('reveal', { path: revealed.path }, mine, { what: 'the window with ' + revealed.name });
    if (wizard !== mine || ticket !== mine.asked) return;   // closed while it ran
    mine.running = false;
    if (answer.type === 'revealed') return closeWizard();
    mine.failure = answer.error;
    renderWizard();
  }

  // Asks which apps open the item, for Open's page. While that is asked both
  // rows of the page are off. When the asking fails, the item can still be
  // opened with the app the system has for it, whichever that is.
  async function wizardOpeners() {
    const mine = wizard;
    const ticket = ++mine.asked;
    const opened = mine.subject[0];
    mine.asking = true;
    mine.openers = null;
    mine.openersFailure = null;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const answer = await ask('openers', { path: opened.path }, mine, { what: 'the apps that open ' + opened.name });
    if (wizard !== mine || ticket !== mine.asked) return;   // closed, or left
    mine.asking = false;
    if (answer.type === 'openers') mine.openers = answer;
    else mine.openersFailure = answer.type === 'error' ? answer.error : 'The asking ended early.';
    // The row that is chosen may be one that is off now.
    const ways = rowsOfOpen();
    if (!ways[mine.openChosen].available) mine.openChosen = Math.max(0, ways.findIndex(way => way.available));
    renderWizard();
  }

  // Opens the item: with the app the system has for it when `how` is empty,
  // with the app whose id is `how.app`, or with the one picked in the
  // system's own window when `how.chooser`. The wizard closes once the app
  // was asked to open the item; a refusal stays on the page.
  async function wizardOpen(how) {
    const mine = wizard;
    const ticket = ++mine.asked;
    const opened = mine.subject[0];
    mine.running = true;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const answer = await ask('open', Object.assign({ path: opened.path }, how), mine,
      { what: 'the app that opens ' + opened.name });
    if (wizard !== mine || ticket !== mine.asked) return;   // closed while it ran
    mine.running = false;
    if (answer.type === 'opened') return closeWizard();
    mine.failure = answer.error;
    renderWizard();
  }

  // Moves the items to the Trash. When all of them went, the wizard closes;
  // when some stayed, or the moving was stopped or failed, the page says so
  // and can only be closed, because what it lists is no longer what is there.
  // Whatever happened, the panels that list the directory list it again: a
  // delete that was stopped has still moved what it got to.
  async function wizardDelete() {
    const mine = wizard;
    const ticket = ++mine.asked;
    const all = mine.subject.length;
    let done = 0;
    mine.running = true;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const answer = await ask('trash', itemsOfWizard(mine), mine, {
      after: 0,
      onLine: line => { if (line.type === 'progress') done = line.items; },
      text: () => 'Moving to the Trash \u2026 ' + done + ' of ' + all,
    });
    if (wizard === mine && ticket === mine.asked) {
      mine.running = false;
      if (answer.type === 'trashed' && answer.kept.length === 0) {
        closeWizard();
      } else {
        mine.finished = true;
        if (answer.type === 'trashed') mine.result = answer;
        else mine.failure = answer.type === 'error' ? answer.error : 'The moving ended early.';
        renderWizard();
      }
    }
    listAgain(mine.origin);
  }

  // The items the wizard copies or moves, as a request names them: where they
  // are, where they go, and whether they are moved there.
  function transferOfWizard(ofWizard) {
    const items = itemsOfWizard(ofWizard);
    return {
      directory: items.directory, names: items.names,
      to: ofWizard.destination, move: ofWizard.choices[ofWizard.chosen].id === 'move',
    };
  }

  // Looks at everything a copy or a move would take, and asks what stands in
  // the way. The line that says how far the looking is has a Stop button.
  async function wizardSurvey() {
    const mine = wizard;
    const ticket = ++mine.asked;
    let seen = { items: 0, bytes: 0 };
    mine.surveying = true;
    mine.survey = null;
    mine.failure = null;
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const answer = await ask('survey', transferOfWizard(mine), mine, {
      after: 0,
      onLine: line => { if (line.type === 'progress') seen = line; },
      text: () => 'Looking at ' + plural(seen.items, 'item', 'items') + ' \u2026 ' + formatSize(seen.bytes),
    });
    if (wizard !== mine || ticket !== mine.asked) return;   // closed, left, or asked again
    mine.surveying = false;
    if (answer.type === 'survey') mine.survey = answer;
    else mine.failure = answer.type === 'error' ? answer.error : 'The looking ended early.';
    renderWizard();
  }

  // For how long back the speed of a copying is judged for the time left, in
  // milliseconds: long enough to even out one slow file, short enough to
  // follow a disk that gets slower.
  const SPEED_JUDGED_OVER = 10000;

  // Takes in a line of a running copy or move: how much there is in all, or
  // how much is done, which also moves the bar.
  function transferLine(ofWizard, line) {
    if (line.type === 'total') {
      ofWizard.total = line;
      renderWizard();   // the bar comes onto the page
    } else if (line.type === 'progress' && ofWizard.total) {
      ofWizard.progress = line;
      const now = performance.now();
      ofWizard.samples.push({ at: now, bytes: line.bytes });
      while (ofWizard.samples.length > 2 && now - ofWizard.samples[0].at > SPEED_JUDGED_OVER) ofWizard.samples.shift();
    } else {
      return;
    }
    const percent = Math.round(100 * transferFraction(ofWizard.progress, ofWizard.total));
    ofWizard.bar.firstChild.style.width = percent + '%';
    ofWizard.bar.setAttribute('aria-valuenow', String(percent));
  }

  // Copies or moves the items to the other panel's directory. Once it is
  // over the page stays and can only be closed, because what it lists is no
  // longer what is there: it says what went, how long it took and how fast
  // it was, which items stayed, and that it was stopped or why it failed.
  // Whatever happened, the panels that list either directory list it again:
  // what was stopped has still done what it got to.
  async function wizardTransfer() {
    const mine = wizard;
    const ticket = ++mine.asked;
    const moving = mine.choices[mine.chosen].id === 'move';
    mine.running = true;
    mine.failure = null;
    mine.sent = null;
    mine.total = null;
    mine.progress = { items: 0, bytes: 0 };
    mine.samples = [];
    mine.outcome.replaceChildren();   // what the request before left there
    renderWizard();
    const started = performance.now();
    const answer = await ask('transfer', transferOfWizard(mine), mine, {
      after: 0,
      onLine: line => { if (wizard === mine && ticket === mine.asked) transferLine(mine, line); },
      // Until it says how much there is, it looks at the items once more.
      text: () => mine.total
        ? transferInWords(moving, mine.progress, mine.total, secondsLeft(mine.samples, mine.total.bytes))
        : 'Looking at the items once more \u2026',
    });
    const took = performance.now() - started;
    if (wizard === mine && ticket === mine.asked) {
      mine.running = false;
      mine.finished = true;
      if (answer.type === 'transferred') {
        mine.result = answer;
        // The items that went: those of the wizard that did not stay.
        const stayed = answer.kept.map(one => one.name);
        const went = mine.subject.map(row => row.name).filter(name => !stayed.includes(name));
        // When every item went, all the bytes there were have been copied.
        // The last line that says how far it is may come before the last
        // bytes, so it is the word on the bytes only when items stayed.
        const everything = answer.kept.length === 0 && mine.total;
        const bytes = everything ? mine.total.bytes : mine.progress.bytes;
        if (went.length) mine.sent = transferredInWords(moving, went, bytes, took);
      } else if (answer.kind === 'stopped') {
        mine.failure = 'Stopped. The items ' + (moving ? 'moved' : 'copied') + ' by then are in the destination. '
          + 'Of the one it was at, an unfinished copy may be left there, with .partial after its name, to be deleted.';
      }
      else mine.failure = answer.type === 'error' ? answer.error : 'It ended early.';
      renderWizard();
    }
    await listAgain(mine.origin);
    if (mine.destination !== mine.origin) listAgain(mine.destination);
  }

  // Lists again every panel that shows `directory`, and has the inspector
  // show what is under the cursor then. The cursor stays on the item it was
  // on, and on the row where it was when that item is gone. With `cursorGoes`
  // ({from, to}) a cursor on the item called `from` goes to the one called
  // `to`: an item under its new name, or the copy that was made of it. With
  // ({on, to}) the cursor of the panel `on` goes to `to`, wherever it was: an
  // item that was made.
  async function listAgain(directory, cursorGoes) {
    measured = null;
    await Promise.all(panels.filter(panel => panel.path === directory).map(async panel => {
      const cursor = panel.cursor;
      const under = panel.rows[cursor];
      let name = under ? under.name : null;
      if (cursorGoes && (panel === cursorGoes.on || (cursorGoes.from !== undefined && name === cursorGoes.from))) {
        name = cursorGoes.to;
      }
      const answer = await openDir(panel, panel.path, name);
      if (!answer || answer.type === 'error') return;
      if (!panel.rows.some(row => row.name === name)) {
        panel.cursor = Math.max(0, Math.min(cursor, panel.rows.length - 1));
      }
      renderState(panel);
    }));
    inspectCurrent(true);
  }

  // Moves the choice to the next one in a direction (1 or -1) that is shown
  // and available; it stays where it is when there is none that way.
  function chooseTowards(direction) {
    for (let index = wizard.chosen + direction; wizard.choices[index]; index += direction) {
      if (wizard.choices[index].available && choiceIsShown(index)) return chooseAction(index);
    }
  }

  // Chooses the action at `index` in the list. What the list said about the
  // one chosen before is not about this one.
  function chooseAction(index) {
    wizard.chosen = index;
    wizard.failure = null;
  }

  // While the wizard is open every key is its own. Enter goes to the next
  // page and Esc to the one before, out of the wizard from its first page.
  // Shift+Space closes it from any page. What they do on the last page of an
  // action, and while one runs, is in wizardNext and wizardBack: Esc stops an
  // action that runs. Once an action is over and ended well, its page is
  // only there to be read, and any key closes it.
  //
  // The field for a new name takes the keys that are typed into it, Shift +
  // Space among them, which is a space there; the wizard reads only Enter and
  // Esc from it, and Tab, which stays in the field. For a key the field
  // takes, this returns false.
  function wizardKey(event) {
    if (endedWell(wizard)) {
      if (isKeyThatCloses(event)) closeWizard();
      return true;
    }
    // The page of Search reads some keys of its own, also from its field.
    if (onSearchPage() && searchKey(event)) return true;
    if (onComparePage() && compareKey(event)) return true;
    if (onSymlinkPage() && symlinkKey(event)) return true;
    const inField = event.target === wizard.field;
    if (inField && !['Enter', 'Escape', 'Tab'].includes(event.key)) return false;
    const numbered = wizard.choices[choiceOfKey(event.key)];
    if (inField && event.key === 'Tab') return true;
    if (event.key === ' ' && event.shiftKey) { if (!event.repeat) closeWizard(); }
    else if (event.key === 'Escape' && wizard.step === 'choose' && wizard.typed !== '') {
      // The first Esc takes the typed letters back; the next one closes.
      wizard.typed = '';
      typedChanged();
    }
    else if (event.key === 'Escape' && onFavoritesPage() && wizard.favoriteTyped !== '' && !wizard.running) {
      // On the page of Favorites too, the first Esc takes the letters back.
      wizard.favoriteTyped = '';
      favoriteTypedChanged();
    }
    else if (event.key === 'Escape') wizardBack();
    else if (event.key === 'Enter') { if (!event.repeat) wizardNext(); }
    else if (onFavoritesPage()) favoritesKey(event);
    else if (onSortPage()) {
      // The page of Sort has a list of its own: the orders.
      const last = SORT_ORDERS.length - 1;
      if (event.key === 'ArrowDown') wizard.sortChosen = Math.min(last, wizard.sortChosen + 1);
      else if (event.key === 'ArrowUp') wizard.sortChosen = Math.max(0, wizard.sortChosen - 1);
      else if (SORT_ORDERS[Number(event.key) - 1]) wizard.sortChosen = Number(event.key) - 1;
    }
    else if (onOpenPage()) {
      // Open's page has a list of its own: the two ways to open. A way that
      // is off is not chosen, and nothing is while the app is started.
      const towards = { ArrowUp: 0, 1: 0, ArrowDown: 1, 2: 1 }[event.key];
      if (towards !== undefined && !wizard.running && rowsOfOpen()[towards].available) wizard.openChosen = towards;
    }
    else if (onAppsPage()) {
      // So has the page of Open With…: the apps.
      const last = wizard.openers.apps.length - 1;
      const steps = { ArrowUp: -1, ArrowDown: 1, PageUp: -8, PageDown: 8, Home: -last, End: last }[event.key];
      if (steps !== undefined && !wizard.running) {
        wizard.appChosen = Math.min(last, Math.max(0, wizard.appChosen + steps));
      }
    }
    else if (wizard.step !== 'choose') return true;
    else if (event.key === 'ArrowDown') chooseTowards(1);
    else if (event.key === 'ArrowUp') chooseTowards(-1);
    else if (numbered && numbered.available && choiceIsShown(choiceOfKey(event.key))) chooseAction(choiceOfKey(event.key));
    else if (isLetterKey(event.key)) {
      // A letter narrows the list to the names that have it after the
      // letters typed before.
      wizard.typed += event.key.toLowerCase();
      typedChanged();
    }
    else if (event.key === 'Backspace') {
      wizard.typed = wizard.typed.slice(0, -1);
      typedChanged();
    }
    if (wizard) renderWizard();
    return true;
  }

  // After the letters typed on the page of Favorites changed: the choice
  // goes where favoriteAfterTyping says.
  function favoriteTypedChanged() {
    chooseFavorite(favoriteAfterTyping(wizard.favorites.favorites, wizard.favoriteTyped, wizard.favoriteChosen));
  }

  // The keys of the page of Favorites, which has a list of its own. While
  // the favorites are still read, a key is kept and done once they are
  // there. Nothing is chosen while a favorite is gone to.
  function favoritesKey(event) {
    if (wizard.running) return;
    if (wizard.asking) wizard.favoriteKeysAhead.push(event.key);
    else if (wizard.favorites) favoriteKeyPressed(event.key);
  }

  // What a key does to the list of favorites, which is there: the arrows
  // move the choice among the favorites that are shown, a digit chooses the
  // favorite it stands before, a letter narrows the list to the names that
  // have it after the letters typed before, and Backspace takes a letter
  // back. Any other key does nothing.
  function favoriteKeyPressed(key) {
    const favorites = wizard.favorites.favorites;
    const typed = wizard.favoriteTyped;
    const last = favorites.length;
    const steps = { ArrowUp: -1, ArrowDown: 1, PageUp: -8, PageDown: 8, Home: -last, End: last }[key];
    const numbered = choiceOfKey(key);
    if (steps !== undefined) {
      chooseFavorite(favoriteAfterMoving(favorites, typed, wizard.favoriteChosen, steps));
    } else if (numbered >= 0) {
      if (favoritesShown(favorites, typed).includes(numbered)) chooseFavorite(numbered);
    } else if (isLetterKey(key)) {
      wizard.favoriteTyped += key.toLowerCase();
      favoriteTypedChanged();
    } else if (key === 'Backspace') {
      wizard.favoriteTyped = typed.slice(0, -1);
      favoriteTypedChanged();
    }
  }

  // ---- keyboard and mouse -------------------------------------------------

  // The keys of a file's views. Info has the key it has for a directory. Key
  // 7 is the one of image, audio or video, whichever the file is.
  const MODES = { 1: 'info', 2: 'raw', 3: 'hex', 4: 'markdown', 5: 'html', 6: 'run', 8: 'follow', 9: 'insight' };
  const MEDIA_KEY = '7';
  // The key of auto: the file as what it is, whichever mode that is.
  const AUTO_KEY = '0';
  const DIR_MODES = { 1: 'info', 2: 'treemap', 3: 'age', 4: 'calendar' };

  // Which end of a panel a key goes to: the keys of `endOfKey`, and Home and
  // End by themselves.
  function endOfPanelKey(e) {
    return endOfKey(e) || { Home: 'top', End: 'bottom' }[e.key] || null;
  }

  function inspectorKey(e) {
    const b = scroller();
    const page = b.clientHeight - 40;
    const end = endOfPanelKey(e);
    const paged = pageOfKey(e);
    const by = paged ? (paged === 'up' ? -page : page) : { ArrowUp: -40, ArrowDown: 40 }[e.key];
    if (end) b.scrollTop = end === 'top' ? 0 : b.scrollHeight;
    else if (by) b.scrollTop += by;
    else if (e.key === 'ArrowLeft') b.scrollLeft -= 40;
    else if (e.key === 'ArrowRight') b.scrollLeft += 40;
    // Esc stops a wait and nothing else: Space is the key that hides the
    // inspector. Not while the key is held down: the Esc that left an edit
    // would stop the reading of the file that follows.
    else if (e.key === 'Escape' && inspector.waiting) { if (!e.repeat) stop(inspector); }
    else if (e.key === 'Backspace') { if (item && item.treemap) item.treemap.zoomOut(); }
    // Enter is the button "Analyze this file", while insight offers it.
    else if (e.key === 'Enter' && item && item.mode === 'image') { if (!e.repeat) openViewer(panels[other(inspectorSide)], item.row); }
    else if (e.key === 'Enter' && item && item.mode === 'insight' && item.insightOffered) { if (!e.repeat) analyze(item); }
    else return false;
    return true;
  }

  // How tall a row of a list is, in pixels, as the stylesheet draws it: a
  // page of a list is as many rows as are seen, less one.
  const ROW_HEIGHT = 30;

  function filesKey(e) {
    const p = panels[active];
    // A list of rows is a list of tiles with one in each line.
    const columns = p.thumbnails ? tilesInLine(p) : 1;
    const line = p.thumbnails && p.el.list.children[0] ? p.el.list.children[0].offsetHeight : ROW_HEIGHT;
    const page = Math.max(1, Math.floor(p.el.list.clientHeight / line) - 1) * columns;
    const end = endOfPanelKey(e);
    const paged = pageOfKey(e);
    const step = p.thumbnails || !['ArrowLeft', 'ArrowRight'].includes(e.key) ? stepAmongTiles(e.key, p.cursor, columns) : null;
    const to = paged ? p.cursor + (paged === 'up' ? -page : page) : step;
    if (end) moveCursor(p, end === 'top' ? 0 : p.rows.length - 1, e.shiftKey ? 'through' : false);
    // The field of the filter bar is the row over the list.
    else if (e.key === 'ArrowUp' && !paged && !e.shiftKey && p.cursor < columns && p.filter) p.el.filterField.focus();
    else if (to !== null) moveCursor(p, to, e.shiftKey ? 'passed' : false);
    else if (e.key === 'Enter' && e.shiftKey) enterDirInOther(p);
    else if (e.key === 'Enter') { if (!e.repeat || p.rows[p.cursor].kind !== 'file') enterDir(p); }
    else if (e.key === 'Backspace' && e.shiftKey) goUp(p);
    // Backspace by itself takes back a letter typed in the list, which is
    // done before the key gets here, and does nothing else.
    else if (e.key === 'Backspace') { /* nothing to take back */ }
    else if (e.key === 'Escape' && p.waiting) stop(p);
    else if (e.key === 'Escape' && p.measuring.request) stop(p.measuring);
    // Esc clears the name typed in the list.
    else if (e.key === 'Escape' && p.filterUse === 'auto' && p.filter) hideFilter(p);
    else if (e.key === 'Escape') { p.marks = new Set(); p.gesture = null; renderState(p); }
    else return false;
    return true;
  }

  // ---- the help sheet ----

  // The sheet that explains the keys, while it is shown: its blocker, its
  // tab buttons, the element its rows are in, and which tab is shown.
  let help = null;

  // An element with a class and, when given, a text.
  function helpPart(tag, className, text) {
    const element = document.createElement(tag);
    element.className = className;
    if (text !== undefined) element.textContent = text;
    return element;
  }

  // Shows the sheet over both panels, on its first tab. A blocker takes the
  // mouse, so the panels stay as they are, and a click beside the sheet
  // closes it.
  function openHelp() {
    const blocker = helpPart('div', 'cmd-help-blocker');
    const box = helpPart('div', 'cmd-help');
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-label', 'Keybindings');
    // A click must not take the keyboard: the sheet's keys are read by onKey.
    // Among the rows the mouse is the browser's, so that their text can be
    // selected and copied.
    let pressedBeside = false;
    blocker.addEventListener('mousedown', event => {
      pressedBeside = event.target === blocker;
      if (!event.target.closest('.cmd-help-body')) event.preventDefault();
    });
    // A click beside the sheet closes it; a selection that is dragged out of
    // the sheet and let go there is no such click.
    blocker.addEventListener('click', event => { if (event.target === blocker && pressedBeside) closeHelp(); });

    const head = helpPart('div', 'cmd-help-head');
    head.append(helpPart('span', 'cmd-help-title', 'Keybindings'));
    const tabs = helpPart('span', 'cmd-help-tabs');
    const tabButtons = KEY_HELP.map((tab, index) => {
      const button = helpPart('button', '');
      button.type = 'button';
      button.append(helpPart('kbd', '', tab.key), tab.name);
      button.addEventListener('click', () => showHelpTab(index));
      tabs.append(button);
      return button;
    });
    head.append(tabs);

    const body = helpPart('div', 'cmd-help-body');
    const foot = helpPart('div', 'cmd-help-foot');
    const hint = helpPart('span', '');
    const digits = KEY_HELP.map(tab => tab.key).join(' ');
    hint.append(helpPart('kbd', '', digits), ' or ', helpPart('kbd', '', '← →'), ' choose a tab, ',
      helpPart('kbd', '', '↑ ↓'), ' scroll');
    // The key that closes stands on the button that closes.
    const close = helpPart('button', '');
    close.type = 'button';
    close.append(helpPart('kbd', '', 'Esc'), 'Close');
    close.addEventListener('click', closeHelp);
    foot.append(hint, close);

    box.append(head, body, foot);
    blocker.append(box);
    root.append(blocker);
    // Where the keyboard is now: selecting text in the sheet takes it from
    // a field, and closing gives it back.
    help = { blocker, tabButtons, body, shown: 0, keyboardWasIn: document.activeElement };
    showHelpTab(0);
  }

  function closeHelp() {
    const field = help.keyboardWasIn;
    help.blocker.remove();
    help = null;
    if (field && field !== document.body && field.isConnected && document.activeElement !== field) field.focus();
  }

  // Fills the sheet with the rows of one tab, from its top.
  function showHelpTab(index) {
    const tab = KEY_HELP[index];
    help.shown = index;
    help.tabButtons.forEach((button, at) => button.classList.toggle('on', at === index));
    help.body.replaceChildren(helpPart('p', 'cmd-help-about', tab.about));
    for (const section of tab.sections) {
      if (section.title) help.body.append(helpPart('h3', '', section.title));
      const rows = helpPart('dl', '');
      for (const row of section.rows) {
        const keys = helpPart('dt', '');
        row.keys.forEach(key => keys.append(helpPart('kbd', '', key)));
        rows.append(keys, helpPart('dd', '', row.does));
      }
      help.body.append(rows);
    }
    help.body.scrollTop = 0;
  }

  // A key pressed while the sheet is shown. Returns whether it was used:
  // every key is, so that nothing happens behind the sheet, but for the keys
  // with a modifier and the function keys, which are the browser's.
  function helpKey(e) {
    const paged = pageOfKey(e);
    if (e.metaKey || e.ctrlKey || (e.altKey && !paged) || e.isComposing || /^F\d+$/.test(e.key)) return false;
    const tab = paged ? null : helpTabOfKey(e.key, help.shown);
    const page = help.body.clientHeight - 40;
    const by = paged ? (paged === 'up' ? -page : page) : { ArrowUp: -40, ArrowDown: 40 }[e.key];
    if (e.key === 'Escape' || e.key === '?') { if (!e.repeat) closeHelp(); }
    else if (tab !== null) showHelpTab(tab);
    else if (by) help.body.scrollTop += by;
    else if (e.key === 'Home') help.body.scrollTop = 0;
    else if (e.key === 'End') help.body.scrollTop = help.body.scrollHeight;
    return true;
  }

  // Whether a key belongs to the host's page: the keyboard is in a link, a
  // button or a field of its own, outside the Commander.
  function keyIsTheHosts(event) {
    const target = event.target;
    if (!target || target.ownerDocument !== document || root.contains(target)) return false;
    return target.isContentEditable ||
      (target.matches && target.matches('a[href], area[href], button, input, select, textarea'));
  }

  function onKey(e) {
    // The viewer covers everything, and takes every key.
    if (viewer) {
      if (viewerKey(e)) e.preventDefault();
      return;
    }
    // The help sheet takes every key while it is shown, wherever the
    // keyboard is behind it.
    if (help) {
      if (!keyIsTheHosts(e) && helpKey(e)) e.preventDefault();
      return;
    }
    // The menu of the picker takes the keys that move in it, choose from it
    // and close it. Any other key closes it and then does what it does
    // without the menu, so the key of a mode chooses that mode. A modifier
    // that is pressed by itself is no key yet, and leaves the menu open.
    const modifierAlone = ['Shift', 'Control', 'Alt', 'Meta'].includes(e.key);
    if (pickerIsOpen() && !keyIsTheHosts(e)) {
      if (pickerKey(e, item.el.pickerMenu, row => chooseMode(row.dataset.mode))) { e.preventDefault(); return; }
      if (!modifierAlone) closePicker();
    }
    // So does the menu of a tab and that of a picker of the filter, also
    // while the field of the filter bar has the keyboard.
    const choosing = openListMenu();
    if (choosing && !keyIsTheHosts(e)) {
      if (pickerKey(e, choosing.menu, choosing.choose)) { e.preventDefault(); return; }
      if (!modifierAlone) closePicker();
    }
    // The field of a file that is edited takes what is typed, and a few keys
    // are read from it; one of them, the key that saves, has a modifier.
    if (item && item.edit && e.target === item.edit.field) {
      if (editKey(e)) e.preventDefault();
      return;
    }
    // The key that saves also saves when the field does not have the keyboard.
    if (item && item.edit && !wizard && isSaveKey(e) && !keyIsTheHosts(e)) {
      saveEdit(item, false);
      e.preventDefault();
      return;
    }
    // The bytes of a file that is edited take the keys while the keyboard is
    // in the inspector, and the key that saves from the file panel too.
    if (item && item.hexEdit && !wizard && !keyIsTheHosts(e)) {
      if (active === inspectorSide) {
        if (hexEditKey(e)) e.preventDefault();
        return;
      }
      if (isSaveKey(e)) {
        saveBytes(item, false);
        e.preventDefault();
        return;
      }
    }
    if (e.isComposing || keyIsTheHosts(e)) return;
    // Keys with a modifier are the browser's, but for the ones that move in
    // a panel: to its top or its bottom, and by a page. In a wizard and in
    // the field of a filter bar those are the browser's too: in a field they
    // move its caret.
    const withModifier = e.metaKey || e.ctrlKey || e.altKey;
    const moving = withModifier && (endOfKey(e) !== null || pageOfKey(e) !== null);
    const filtering = panels.find(p => e.target === p.el.filterField);
    if (moving && (wizard || filtering)) return;
    if (withModifier && !moving) return;
    if (wizard) { if (wizardKey(e)) e.preventDefault(); return; }
    // The field of a filter bar takes what is typed, and a few keys are read from it.
    if (filtering) { if (filterKey(e, filtering)) e.preventDefault(); return; }
    let used = true;
    if (moving) used = inspectorSide === active ? inspectorKey(e) : filesKey(e);
    else if (e.key === 'Tab' && e.shiftKey) { if (!e.repeat) showNextTab(); }
    else if (e.key === 'Tab') setActive(other(active));
    else if (e.key === ' ' && e.shiftKey) { if (!e.repeat) openWizard(); }
    else if (e.key === ' ') { if (!e.repeat) toggleInspector(); }
    // A letter, a digit or a sign of names typed in a list whose filter is
    // on auto is of a name to filter by, also a letter that is a key of the
    // inspector beside the list. Those keys reach the inspector while it has
    // the keyboard.
    else if (inspectorSide !== active && typesInList(e, panels[active])) typeInList(panels[active], e.key);
    // The digits choose how the inspected item is shown only while the
    // inspector has the keyboard: in a list they are for a name.
    else if ((MODES[e.key] || e.key === MEDIA_KEY || e.key === AUTO_KEY) && inspectorSide === active) modeKey(e.key);
    else if (e.key.toLowerCase() === 'e' && inspecting()) { if (!e.repeat) startEdit(); }
    else if (e.key.toLowerCase() === 'p') { if (!e.repeat) playPause(); }
    else if (e.key === '?') { if (!e.repeat) openHelp(); }
    else used = inspectorSide === active ? inspectorKey(e) : filesKey(e);
    if (used) e.preventDefault();
  }
  document.addEventListener('keydown', onKey);
  // A press of the mouse beside the picker closes its menu. The strip of tabs
  // closes it by itself, when the press has become a click. So does the
  // keyboard leaving the page, which is all that is seen here of a press in
  // a page that runs in the inspector.
  document.addEventListener('mousedown', e => {
    if (!(e.target.closest && e.target.closest('.cmd-picker, .cmd-tabbar'))) closePicker();
  });
  window.addEventListener('blur', closePicker);
  // The button of the help sheet, on the line of keys under the panels. Its
  // click does not take the keyboard from where it is.
  const helpButton = root.querySelector('.cmd-keys-help');
  helpButton.addEventListener('mousedown', event => event.preventDefault());
  helpButton.addEventListener('click', () => { if (help) closeHelp(); else openHelp(); });
  // In a view of another height the file is scrolled another share of its way.
  window.addEventListener('resize', fileScrolled);

  // ---- files dropped on a panel ----
  //
  // Files dragged from the desktop or a file manager and dropped on a panel
  // that lists a directory are uploaded into that directory, as Upload does
  // with files that are chosen: the panel gets the keyboard, and the wizard
  // opens on the page of the upload. While the files are over such a panel,
  // a frame over its list says what a drop would do, or why it does nothing.
  // Anywhere else in the Commander a drop does nothing, so that a drop that
  // misses does not make the browser show the file in place of this page.

  // The frame, over the list of the panel the files are over.
  const dropMark = document.createElement('div');
  dropMark.className = 'cmd-drop';
  dropMark.hidden = true;
  root.append(dropMark);
  // The files are not over a panel any more once they have left it for this
  // long. Leaving one row for the next is leaving too, for a moment.
  const DROP_MARK_STAYS = 120;
  let dropMarkTimer = null;

  // The panel that lists files and has `target` in it, or null: the panel
  // the inspector covers lists nothing.
  function listPanelAt(target) {
    const panel = panels.find(candidate => candidate.root.contains(target));
    return panel && panels.indexOf(panel) !== inspectorSide ? panel : null;
  }

  // What files dropped on `panel` would meet: whether the drop `takes`, and
  // `why` not when there is something to say about it.
  function dropOn(panel) {
    if (!panel || wizard || help || panel.path === null) return { takes: false, why: null };
    if (panel.locked) return { takes: false, why: 'The Commander may not write in this directory.' };
    return { takes: true, why: null };
  }

  function hideDropMark() {
    clearTimeout(dropMarkTimer);
    dropMarkTimer = null;
    dropMark.hidden = true;
  }

  // Puts the frame over the list of `panel`, with what a drop there does.
  function showDropMark(panel, why) {
    const list = panel.el.list.getBoundingClientRect(), frame = root.getBoundingClientRect();
    dropMark.style.left = (list.left - frame.left) + 'px';
    dropMark.style.top = (list.top - frame.top) + 'px';
    dropMark.style.width = list.width + 'px';
    dropMark.style.height = list.height + 'px';
    dropMark.textContent = why || 'Drop to upload into this directory';
    dropMark.classList.toggle('refused', !!why);
    dropMark.hidden = false;
  }

  // Files are dragged over the Commander.
  function filesOver(event) {
    if (!carriesFiles(event.dataTransfer.types)) return;   // text dragged within the page is the browser's
    event.preventDefault();
    clearTimeout(dropMarkTimer);
    dropMarkTimer = null;
    const panel = listPanelAt(event.target);
    const drop = dropOn(panel);
    event.dataTransfer.dropEffect = drop.takes ? 'copy' : 'none';
    if (drop.takes || drop.why) showDropMark(panel, drop.why);
    else dropMark.hidden = true;
  }

  // Files are dropped on the Commander.
  function filesDropped(event) {
    if (!carriesFiles(event.dataTransfer.types)) return;
    event.preventDefault();
    hideDropMark();
    const panel = listPanelAt(event.target);
    if (!dropOn(panel).takes) return;
    // What a drop carries can be read only while the drop is handled, so it
    // is all read here. A directory comes as a file that cannot be read, and
    // is told from one by what the browser knows of where it was.
    const things = Array.from(event.dataTransfer.items)
      .filter(carried => carried.kind === 'file')
      .map(carried => {
        const entry = carried.webkitGetAsEntry ? carried.webkitGetAsEntry() : null;
        const file = carried.getAsFile();
        return { file, name: entry ? entry.name : (file ? file.name : ''), directory: !!entry && entry.isDirectory };
      })
      .filter(thing => thing.directory || thing.file);
    if (!things.length) return;
    const plan = droppedPlan(things);
    setActive(panels.indexOf(panel));
    openWizard();
    wizard.chosen = wizard.choices.findIndex(choice => choice.id === 'upload');
    uploadFiles(wizard, plan.files.map(index => things[index].file), plan.kept);
  }

  root.addEventListener('dragenter', filesOver);
  root.addEventListener('dragover', filesOver);
  root.addEventListener('dragleave', () => {
    clearTimeout(dropMarkTimer);
    dropMarkTimer = setTimeout(hideDropMark, DROP_MARK_STAYS);
  });
  root.addEventListener('drop', filesDropped);
  // A click in a running page is seen here only as the keyboard going there.
  window.addEventListener('blur', () => {
    if (inspecting() && panels[inspectorSide].el.body.contains(document.activeElement)) setActive(inspectorSide);
  });

  panels.forEach(p => {
    p.root.addEventListener('mousedown', () => setActive(panels.indexOf(p)));
    // The strip of tabs. A click there takes the keyboard from no field. A
    // click on a tab shows it, and on the one that is shown opens its menu, or
    // closes it. The right button opens the menu of any tab, and the middle
    // button closes a tab, as it does in a browser.
    p.el.tabs.parentElement.addEventListener('mousedown', e => e.preventDefault());
    const tabAt = e => {
      const tab = e.target.closest('.cmd-tab');
      return tab ? Number(tab.dataset.tab) : -1;
    };
    p.el.tabs.addEventListener('click', e => {
      // On a Mac a click with Ctrl is the right button, and has opened a menu.
      if (e.ctrlKey) return;
      const index = tabAt(e);
      const hadMenu = !p.el.tabMenu.hidden && Number(p.el.tabMenu.dataset.tab) === index;
      closePicker();
      if (index < 0 && !e.target.closest('.add')) return;
      setActive(panels.indexOf(p));
      if (index < 0) openTab(p, p.shown);
      else if (e.target.closest('.close')) closeTab(p, index);
      else if (index !== p.shown) showTab(p, index);
      else if (!hadMenu && p.path !== null) openTabMenu(p, index);
    });
    p.el.tabs.addEventListener('auxclick', e => {
      if (e.button !== 1 || tabAt(e) < 0) return;
      closePicker();
      setActive(panels.indexOf(p));
      closeTab(p, tabAt(e));
    });
    p.el.tabs.addEventListener('contextmenu', e => {
      const index = tabAt(e);
      if (index < 0) return;
      e.preventDefault();
      setActive(panels.indexOf(p));
      if (p.path !== null) openTabMenu(p, index);
    });
    p.el.tabMenu.addEventListener('click', e => {
      const row = e.target.closest('button');
      if (!row) return;
      closePicker();
      chooseForTab(p, row.dataset.does);
    });
    p.el.tabMenu.addEventListener('mousemove', e => {
      const row = e.target.closest('button');
      if (row && !row.disabled) pointAtPickerRow(p.el.tabMenu, row);
    });
    const rowIndex = e => {
      const row = e.target.closest('.cmd-row');
      return row ? Number(row.dataset.index) : -1;
    };
    p.el.list.addEventListener('mousedown', e => {
      const n = rowIndex(e);
      if (n < 0 || e.button !== 0) return;
      if (e.metaKey || e.ctrlKey) {
        const r = p.rows[n];
        const marks = new Set(p.marks);
        if (r.kind !== 'up' && !marks.delete(r.name)) marks.add(r.name);
        p.marks = marks;
        moveCursor(p, n, false);
      } else {
        moveCursor(p, n, e.shiftKey ? 'through' : false);
      }
      inspectCurrent();
    });
    p.el.look.innerHTML = ICON_TILES;
    p.el.look.addEventListener('mousedown', e => e.preventDefault());
    p.el.look.addEventListener('click', () => toggleThumbnails(p));
    p.el.list.addEventListener('dblclick', e => {
      if (rowIndex(e) < 0 || e.metaKey || e.ctrlKey || e.shiftKey) return;
      const kind = p.rows[p.cursor].kind;
      if (kind === 'dir' || kind === 'up' || imagesOf([p.rows[p.cursor]]).length) enterDir(p);
      else if (!inspecting()) toggleInspector();
    });
    // A clicked button must not take the keyboard: Space would press it again.
    [p.el.modes, p.el.dirModes].forEach(modes => {
      modes.addEventListener('mousedown', e => e.preventDefault());
      modes.addEventListener('click', e => {
        const b = e.target.closest('button');
        if (!b) return;
        // The button of the picker opens its menu, and closes it again.
        if (b === p.el.pickerButton) {
          if (pickerIsOpen()) closePicker(); else openPicker();
          return;
        }
        closePicker();
        chooseMode(b.dataset.mode);
      });
    });
    // The cursor of the picker's menu follows the mouse over its rows.
    p.el.pickerMenu.addEventListener('mouseover', e => {
      const row = e.target.closest('button');
      if (row) pointAtPickerRow(p.el.pickerMenu, row);
    });
    p.el.body.addEventListener('scroll', loadMoreIfNeeded);
    p.el.body.addEventListener('scroll', followScrolled);
    p.el.body.addEventListener('scroll', fileScrolled);
    p.el.body.addEventListener('mousedown', hexEditMouseDown);
    // The filter bar: the ways of looking for the typed name, one button
    // each. A click on the bar must not take the keyboard from the field,
    // or give it to a button.
    FILTER_MODES.forEach(mode => {
      const button = document.createElement('button');
      button.type = 'button';
      button.dataset.match = mode.id;
      button.textContent = mode.label;
      button.title = mode.title;
      p.el.filterModes.append(button);
    });
    p.el.filterBar.addEventListener('mousedown', e => {
      if (e.target !== p.el.filterField) e.preventDefault();
    });
    p.el.filterModes.addEventListener('click', e => {
      const button = e.target.closest('button');
      if (!button || !p.filter) return;
      p.filter.mode = p.filterMatch = button.dataset.match;
      renderFilterBar(p);
      applyFilter(p);
    });
    p.el.filterHide.addEventListener('click', () => { if (p.filter) hideFilter(p); });
    p.el.filterField.addEventListener('focus', () => setActive(panels.indexOf(p)));
    p.el.filterField.addEventListener('input', () => {
      if (!p.filter) return;
      p.filter.text = p.el.filterField.value;
      // On auto a bar with nothing typed into it goes.
      if (p.filterUse === 'auto' && p.filter.text === '') hideFilter(p);
      else applyFilter(p);
    });
    // The picker of when the list is filtered: a row of its menu for each
    // choice. A click on it must not take the keyboard from where it is.
    FILTER_USES.forEach(use => {
      const row = document.createElement('button');
      row.type = 'button';
      row.dataset.use = use.id;
      const name = document.createElement('b'), does = document.createElement('span');
      name.textContent = use.label;
      does.textContent = use.does;
      row.append(name, does);
      p.el.filterUseMenu.append(row);
    });
    const sizeToggle = document.createElement('button');
    sizeToggle.type = 'button';
    sizeToggle.className = 'cmd-size-toggle';
    sizeToggle.textContent = 'Filter by size';
    p.el.sizeFilterToggle = sizeToggle;
    p.el.filterUseMenu.append(span('cmd-picker-line', ''), sizeToggle);
    p.el.sizeFilterBar.addEventListener('mousedown', e => e.preventDefault());
    p.el.sizeFilterBar.addEventListener('click', e => {
      const button = e.target.closest('button');
      if (button) setSizeFilter(p, button === p.el.sizeFilterHide ? null : button.dataset.bin);
    });
    const filterUsePicker = p.el.filterUseButton.parentElement;
    filterUsePicker.addEventListener('mousedown', e => e.preventDefault());
    p.el.filterUseButton.addEventListener('click', () => {
      if (p.el.filterUseMenu.hidden) openFilterPicker(p.el.filterUseButton, p.el.filterUseMenu); else closePicker();
    });
    p.el.filterUseMenu.addEventListener('click', e => {
      const row = e.target.closest('button');
      if (!row) return;
      closePicker();
      chooseFilter(p, row);
    });
    p.el.filterUseMenu.addEventListener('mousemove', e => {
      const row = e.target.closest('button');
      if (row) pointAtPickerRow(p.el.filterUseMenu, row);
    });
    // The picker of what the filter shows of the files, in the bar: a row of
    // its menu for each kind.
    FILTER_KINDS.forEach(kind => {
      const row = document.createElement('button');
      row.type = 'button';
      row.dataset.kind = kind.id;
      const name = document.createElement('b'), detail = document.createElement('span');
      name.textContent = kind.label;
      detail.textContent = kind.detail;
      row.append(name, detail);
      p.el.filterKindMenu.append(row);
    });
    p.el.filterKindButton.addEventListener('click', () => {
      if (p.el.filterKindMenu.hidden) openFilterPicker(p.el.filterKindButton, p.el.filterKindMenu); else closePicker();
    });
    p.el.filterKindMenu.addEventListener('click', e => {
      const row = e.target.closest('button');
      if (!row) return;
      closePicker();
      setFilterKind(p, row.dataset.kind);
    });
    p.el.filterKindMenu.addEventListener('mousemove', e => {
      const row = e.target.closest('button');
      if (row) pointAtPickerRow(p.el.filterKindMenu, row);
    });
    showFilterUse(p);
    renderFilterBar(p);
  });

  // ---- start --------------------------------------------------------------

  function firstPaths() {
    const q = new URLSearchParams(location.search);
    const left = q.get('left'), right = q.get('right');
    if (left || right) return [left || right, right || left];
    try {
      const saved = JSON.parse(localStorage.getItem(STORE_KEY));
      if (Array.isArray(saved) && saved.length === 2) return saved.map(String);
    } catch (e) {}
    return ['', ''];   // home
  }

  // A panel that has listed nothing yet and whose directory did not answer
  // (it is gone, or it was stopped) starts at home, and keeps saying why.
  // When home does not answer either, the foot says why, with a button that
  // asks for the same directory again.
  async function openFirst(p, path) {
    const answer = await openDir(p, path);
    if (!answer || answer.type !== 'error' || p.path !== null) return;
    const stopped = answer.kind === 'stopped';
    const message = stopped ? 'Stopped waiting for ' + (path || 'the home directory') + '.' : answer.error;
    const home = path ? await openDir(p, '') : answer;
    if (!home || p.path !== null) return;
    if (home.type !== 'error') showFoot(p, stopped ? null : message, message);
    else footWithTryAgain(p, message, () => openFirst(p, path));
  }

  // The foot of a panel that lists nothing: why, and a button that asks again.
  function footWithTryAgain(p, message, again) {
    if (p.waiting) return;
    const says = document.createElement('span');
    says.textContent = message;
    p.el.foot.classList.add('err');
    p.el.foot.title = message;
    p.el.foot.replaceChildren(againButton('Try again', again), says);
  }

  placePanels();
  setActive(0);
  const first = firstPaths();
  const tabsBefore = tabsRemembered() || [];
  panels.forEach((p, index) => {
    const { shown, tabs } = tabsKept(tabsBefore[index], first[index]);
    p.tabs = tabs;
    p.shown = shown;
    if (tabs[shown].sort) { p.sort = tabs[shown].sort; p.sizeBars = tabs[shown].sizeBars; p.thumbnails = tabs[shown].thumbnails; }
    renderTabs(p);
  });
  // The first listing waits for the rest of the page; whatever cannot be
  // loaded is missed where it is used, and the panels list all the same.
  Promise.all([
    loadLanguages(),
    loadScript('commander-treemap.js'),
    loadScript('commander-charts.js'),
    loadScript('vendor/marked.min.js'),
    loadScript('vendor/purify.min.js'),
    loadScript('vendor/highlight.min.js'),
  ]).then(() => panels.forEach((p, i) => openFirst(p, first[i])));
})();
