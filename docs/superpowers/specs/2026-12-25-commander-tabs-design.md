# Commander tabs

Each panel has tabs, as the dual-panel file managers have them: a strip of
directory names over the panel, one of them shown.

## The strip

It is always there, with one tab too, so that a panel does not move when a
second one is opened. A tab is called after its directory; two directories of
one name have the one above in front (`left/docs`, `right/docs`). At the end is
`+`, and a tab has `×` while there is more than one. The middle button of the
mouse closes a tab. The strip of a panel that the inspector covers stays, so
the heads of both panels stay level; a click there hides the inspector.

## Keys

- **Shift + Tab**: the next tab, and from the last the first. The browser keeps
  Ctrl + Tab. With the inspector in use it is the tab of the list beside it.
- Cmd or Ctrl with T and W are the browser's as well, so a tab is opened and
  closed from the Action wizard: *New tab*, *Close tab*.

A new tab shows the directory of the one it is opened from, next to it. When a
tab is closed the one after it is shown, or the one before when it was the
last. The only tab cannot be closed.

## What a tab keeps

Its directory, cursor, selection, how far it is scrolled, the typed filter, the
order and the size bars. *When* a list is filtered (the picker Filter) stays a
setting of the panel. Swap exchanges the panels with their tabs.

A tab is shown at once as it was left, and its directory is read again behind
that, since programs change directories while nobody looks. If it cannot be
read, the old list stays and the foot says why.

## What is remembered

The directory, the order and the size bars of every tab, in the browser's
storage, and also in the entry of the browser's history, so that a reload gives
a window its own tabs when another window has others. The URL names the two
directories that are shown, as before. A URL with a directory that a tab shows
opens that tab; any other directory takes the place of the shown tab's. Only
the shown tab is listed at the start.
