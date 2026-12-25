# Commander thumbnails and the image viewer

A panel shows its directory as thumbnails instead of rows, and an image opens
on the full screen, where ← and → go to the images beside it.

## Thumbnails

It is another way to draw the same list, for one panel and one tab: the
cursor, the selection, the filter, the order, the tabs and the actions are what
they are with rows. A button in the panel's head turns it on and off, and so
does *Thumbnails* in the Action wizard. The browser keeps it with the tab.

- A tile has the picture and the name under it. Directories and other files
  have their drawing, so directories can still be gone through.
- ← and → move by one tile, ↑ and ↓ by one line of them, and a page is the
  lines that are seen. ↑ in the first line stays, or goes to the filter's field.
- Size bars are drawn in the rows only.

The page makes the small pictures itself, since the Commander has no library
for images: it loads a file, draws it at 256 pixels and keeps that. Only tiles
in sight are made, three at a time, and a kept picture is used again until the
file's date or size changes. A picture that takes longer than 20 seconds, that
the browser cannot show, or whose file is over 64 MB keeps its drawing.

## The viewer

Enter or a double click on an image opens it, with rows and with thumbnails,
and so does Enter or a click on the image in the inspector.

- It asks the browser for the full screen. Where that is refused it fills the
  window.
- ← and → go to the image before and after, in the order the panel has and
  through its filter. They stop at the ends. ↑ and ↓ with Cmd or Ctrl, and Home
  and End, go to the first and the last.
- Esc, Enter or Space closes it. The cursor is then on the image that was seen
  last.
- Name, place, measures and size stand at the bottom, with buttons at the
  sides. They fade when nothing is touched for a while, and so does the pointer.
- The images on both sides are loaded ahead. No other is held.

## Not done

Zooming into an image, a slide show, and thumbnails of videos.
