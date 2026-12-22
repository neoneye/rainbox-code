"""system_favorites: the favorites of the desktop's file manager, read through
a subprocess seam and from files under a made-up home. No real list is read."""
import json
import subprocess

import system_favorites as sf


def _runner(returncode=0, stdout="", stderr=""):
    calls = []

    def run(argv, **kw):
        calls.append((argv, kw))
        return subprocess.CompletedProcess(argv, returncode, stdout, stderr)
    return run, calls


def _everything_is_there(path):
    return True


def test_finder_gives_its_favorites_in_order_with_the_names_it_shows():
    printed = json.dumps([
        {"name": "Documents", "path": "/Users/alice/Documents"},
        {"name": "Work of 1999", "path": "/Users/alice/work/1999"},
        {"name": None, "path": "/Users/alice/music"},          # no name: the path's last one
        {"name": "A server that is away", "path": None},       # no path: left out
        {"name": "Documents again", "path": "/Users/alice/Documents"},   # a path once
    ])
    run, calls = _runner(0, stdout=printed)
    found = sf.read(platform="darwin", run=run, is_dir=_everything_is_there)
    assert found.source == "Finder" and found.error is None
    assert [(one.name, one.path) for one in found.favorites] == [
        ("Documents", "/Users/alice/Documents"),
        ("Work of 1999", "/Users/alice/work/1999"),
        ("music", "/Users/alice/music"),
    ]
    # The program gets a fixed script and nothing else, and a time limit.
    argv, kw = calls[0]
    assert argv[:3] == ["/usr/bin/osascript", "-l", "JavaScript"] and argv[3] == "-e" and len(argv) == 5
    assert kw["timeout"] == sf.TIMEOUT_SECONDS


def test_only_directories_that_are_there_are_given():
    printed = json.dumps([{"name": "Here", "path": "/here"}, {"name": "Gone", "path": "/gone"}])
    run, _ = _runner(0, stdout=printed)
    found = sf.read(platform="darwin", run=run, is_dir=lambda path: path == "/here")
    assert [one.path for one in found.favorites] == ["/here"]


def test_a_reading_that_fails_says_so_and_gives_nothing():
    run, _ = _runner(1, stderr="execution error: something\n")
    failed = sf.read(platform="darwin", run=run, is_dir=_everything_is_there)
    assert failed.favorites == () and "something" in (failed.error or "")

    run, _ = _runner(0, stdout="not json")
    unread = sf.read(platform="darwin", run=run, is_dir=_everything_is_there)
    assert unread.favorites == () and unread.error

    def too_slow(argv, **kw):
        raise subprocess.TimeoutExpired(argv, kw["timeout"])
    late = sf.read(platform="darwin", run=too_slow, is_dir=_everything_is_there)
    assert late.favorites == () and str(sf.TIMEOUT_SECONDS) in (late.error or "")

    def not_there(argv, **kw):
        raise FileNotFoundError(argv[0])
    missing = sf.read(platform="darwin", run=not_there, is_dir=_everything_is_there)
    assert missing.favorites == () and missing.error


def test_linux_gives_the_folders_of_the_user_and_then_the_bookmarks(tmp_path):
    config = tmp_path / ".config"
    (config / "gtk-3.0").mkdir(parents=True)
    (config / "user-dirs.dirs").write_text(
        '# written by xdg-user-dirs-update\n'
        'XDG_DESKTOP_DIR="$HOME/Desktop"\n'
        'XDG_DOWNLOAD_DIR="$HOME/Downloads"\n'
        'XDG_TEMPLATES_DIR="$HOME/"\n'              # turned off: home itself
        'XDG_MUSIC_DIR="/mnt/media/Music"\n')
    (config / "gtk-3.0" / "bookmarks").write_text(
        f'file://{tmp_path}/Projects%201999 Old projects\n'
        f'file://{tmp_path}/Downloads\n'             # a path once
        'sftp://files.example/home/alice Remote\n'   # not on this machine
        f'file://{tmp_path}/notes\n')
    found = sf.read(platform="linux", home=tmp_path, environ={}, is_dir=_everything_is_there)
    assert found.source == "the file manager" and found.error is None
    assert [(one.name, one.path) for one in found.favorites] == [
        ("Desktop", f"{tmp_path}/Desktop"),
        ("Downloads", f"{tmp_path}/Downloads"),
        ("Music", "/mnt/media/Music"),
        ("Old projects", f"{tmp_path}/Projects 1999"),
        ("notes", f"{tmp_path}/notes"),
    ]


def test_linux_reads_under_the_config_directory_the_environment_names(tmp_path):
    elsewhere = tmp_path / "config-elsewhere"
    (elsewhere / "gtk-3.0").mkdir(parents=True)
    (elsewhere / "gtk-3.0" / "bookmarks").write_text("file:///srv/shared\n")
    found = sf.read(platform="linux", home=tmp_path, environ={"XDG_CONFIG_HOME": str(elsewhere)},
                    is_dir=_everything_is_there)
    assert [one.path for one in found.favorites] == ["/srv/shared"]
    # Nothing to read is no error: there are no favorites.
    none = sf.read(platform="linux", home=tmp_path / "nobody", environ={}, is_dir=_everything_is_there)
    assert none.favorites == () and none.error is None


def test_a_system_without_a_reader_says_so():
    assert sf.source("darwin") == "Finder" and sf.source("linux") == "the file manager"
    assert sf.source("win32") is None
    found = sf.read(platform="win32")
    assert found.favorites == () and found.error


def test_the_name_of_a_path_is_its_last_name():
    assert sf.name_of("/Users/alice/Documents") == "Documents"
    assert sf.name_of("/Users/alice/Documents/") == "Documents"
    assert sf.name_of("/") == "/"
