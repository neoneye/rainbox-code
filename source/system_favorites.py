"""The favorite folders of the desktop's own file manager, read by the server process.

This is a local app: the server runs on the operator's own machine, so it can
ask that machine which folders its file manager keeps at hand, and offer them
as favorites of the Commander (/settings/commander).

    macOS   Finder's sidebar, under Favorites. The system is asked for the
            list through `osascript`, as Finder itself asks for it: the file
            the list is kept in is closed to other programs.
    Linux   The folders of the user (Documents, Downloads, ...) from
            `user-dirs.dirs`, then the bookmarks of the GTK file managers
            (Files, Nemo, Thunar, Caja) from `gtk-3.0/bookmarks`.

Any other system has no reader, and `read` says so in `error`. Only
directories that are there now are given, each path once, in the order the
file manager has them.

Nothing is passed to the program that is started: its script is a fixed text.
It is given a few seconds, so a list that cannot be read cannot hold a request.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import unquote, urlsplit

# How long the program that reads Finder's list may take, in seconds.
TIMEOUT_SECONDS = 15

# Asks the system for the items of Finder's sidebar favorites and prints them
# as a JSON list of {name, path}. An item is resolved without asking the user
# anything and without connecting a disk (the 3), so a favorite on a server
# that is away comes back without a path instead of opening a window.
_FINDER_SCRIPT = """\
ObjC.import('Foundation');
ObjC.import('CoreServices');
ObjC.bindFunction('LSSharedFileListCreate', ['id', ['void *', 'id', 'void *']]);
ObjC.bindFunction('LSSharedFileListCopySnapshot', ['id', ['id', 'void *']]);
ObjC.bindFunction('LSSharedFileListItemCopyDisplayName', ['id', ['id']]);
ObjC.bindFunction('LSSharedFileListItemCopyResolvedURL', ['id', ['id', 'unsigned int', 'void *']]);
function run() {
  var list = $.LSSharedFileListCreate(null, $('com.apple.LSSharedFileList.FavoriteItems'), null);
  if (!list || list.isNil()) return '[]';
  var items = $.LSSharedFileListCopySnapshot(list, null);
  if (!items || items.isNil()) return '[]';
  var found = [];
  for (var index = 0; index < items.count; index++) {
    var item = items.objectAtIndex(index);
    var name = $.LSSharedFileListItemCopyDisplayName(item);
    var url = $.LSSharedFileListItemCopyResolvedURL(item, 3, null);
    found.push({
      name: (name && !name.isNil()) ? name.js : null,
      path: (url && !url.isNil() && url.isFileURL) ? url.path.js : null
    });
  }
  return JSON.stringify(found);
}
"""


def source(platform: str = sys.platform) -> str | None:
    """Whose favorites `read` gives on this system, as the words after "Import
    from"; None where there is no reader."""
    if platform == "darwin":
        return "Finder"
    if platform.startswith("linux"):
        return "the file manager"
    return None


@dataclass(frozen=True)
class SystemFavorite:
    name: str
    path: str   # absolute


@dataclass(frozen=True)
class Result:
    source: str                             # whose favorites they are: "Finder"
    favorites: tuple[SystemFavorite, ...]
    error: str | None = None                # why none could be read, in a sentence


def name_of(path: str) -> str:
    """What a favorite is called when nothing names it: the last name of its
    path, and the path itself for the root."""
    return path.rstrip("/").rsplit("/", 1)[-1] or path


def favorites_of_finder_output(text: str) -> list[SystemFavorite]:
    """What the Finder script printed, as favorites. An item without a path
    (one on a disk that is away, or one that is no file at all) is left out."""
    found = []
    for item in json.loads(text):
        path = item.get("path")
        if not isinstance(path, str) or not path.startswith("/"):
            continue
        name = item.get("name")
        found.append(SystemFavorite(name if isinstance(name, str) and name.strip() else name_of(path), path))
    return found


def favorites_of_user_dirs(text: str, home: str) -> list[SystemFavorite]:
    """The folders that `user-dirs.dirs` names, a line each as
    `XDG_MUSIC_DIR="$HOME/Music"`. A folder that is set to the home directory
    itself is one the user has turned off, and is left out."""
    home = home.rstrip("/") or "/"
    found = []
    for line in text.splitlines():
        key, equals, value = line.strip().partition("=")
        if not equals or not key.startswith("XDG_") or not key.endswith("_DIR"):
            continue
        value = value.strip().strip('"')
        if value.startswith("$HOME"):
            value = home + value[len("$HOME"):]
        path = value.rstrip("/") or "/"
        if not path.startswith("/") or path == home:
            continue
        found.append(SystemFavorite(name_of(path), path))
    return found


def favorites_of_gtk_bookmarks(text: str) -> list[SystemFavorite]:
    """The bookmarks of the GTK file managers: a line each, the address of a
    folder and, after a space, the name the user gave it, if any. Only a
    folder of this machine (`file://`) can be a favorite."""
    found = []
    for line in text.splitlines():
        address, _, label = line.strip().partition(" ")
        parts = urlsplit(address)
        if parts.scheme != "file" or parts.netloc not in ("", "localhost"):
            continue
        path = unquote(parts.path).rstrip("/") or "/"
        if not path.startswith("/"):
            continue
        found.append(SystemFavorite(label.strip() or name_of(path), path))
    return found


def _read_text(path: Path) -> str:
    """The text of a file, and nothing for one that is not there or cannot be read."""
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _there_once(found: list[SystemFavorite], is_dir: Callable[[str], bool]) -> tuple[SystemFavorite, ...]:
    """The favorites that are directories now, each path once, in their order."""
    kept: dict[str, SystemFavorite] = {}
    for favorite in found:
        if favorite.path not in kept and is_dir(favorite.path):
            kept[favorite.path] = favorite
    return tuple(kept.values())


def _read_finder(run: Callable[..., subprocess.CompletedProcess], is_dir: Callable[[str], bool]) -> Result:
    try:
        done = run(["/usr/bin/osascript", "-l", "JavaScript", "-e", _FINDER_SCRIPT],
                   capture_output=True, text=True, timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired:
        return Result("Finder", (), f"The system did not give Finder's favorites within {TIMEOUT_SECONDS} seconds.")
    except OSError as exc:
        return Result("Finder", (), f"The program that reads Finder's favorites could not be started: {exc}")
    if done.returncode != 0:
        said = (done.stderr or "").strip().splitlines()
        return Result("Finder", (), "The system did not give Finder's favorites"
                      + (f": {said[-1]}" if said else "."))
    try:
        found = favorites_of_finder_output(done.stdout)
    except (ValueError, AttributeError, TypeError):
        return Result("Finder", (), "What the system gave as Finder's favorites could not be read.")
    return Result("Finder", _there_once(found, is_dir))


def _read_linux(home: Path, environ: Mapping[str, str], is_dir: Callable[[str], bool]) -> Result:
    config = Path(environ.get("XDG_CONFIG_HOME") or home / ".config")
    found = favorites_of_user_dirs(_read_text(config / "user-dirs.dirs"), str(home))
    found += favorites_of_gtk_bookmarks(_read_text(config / "gtk-3.0" / "bookmarks"))
    return Result("the file manager", _there_once(found, is_dir))


def read(*, platform: str = sys.platform, home: Path | None = None,
         environ: Mapping[str, str] = os.environ,
         run: Callable[..., subprocess.CompletedProcess] = subprocess.run,
         is_dir: Callable[[str], bool] = os.path.isdir) -> Result:
    """The favorites of the file manager of this system."""
    if platform == "darwin":
        return _read_finder(run, is_dir)
    if platform.startswith("linux"):
        return _read_linux(home or Path.home(), environ, is_dir)
    return Result("the file manager", (),
                  "Reading the favorites of the file manager is not written for this system.")
