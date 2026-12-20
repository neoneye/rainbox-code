//! Opening an item with an application of the desktop, and asking the desktop which
//! applications it has for the item. Neither reads the item nor writes anything: the desktop's
//! own programs are asked, and the application that is started does the rest.
//!
//! What the desktops are asked:
//!
//! | | which applications | open with the usual one | open with a chosen one |
//! |---|---|---|---|
//! | macOS | `osascript`, a script of a few lines that asks the workspace | `open PATH` | `open -a APPLICATION PATH` |
//! | Windows | not asked: Windows has a window of its own to choose in | `explorer.exe PATH` | `rundll32.exe shell32.dll,OpenAs_RunDLL PATH`, which shows that window |
//! | elsewhere | `gio info` for the item's type, `gio mime` for the type's applications, and their desktop files for the names | `xdg-open PATH` | `gio launch DESKTOP_FILE PATH` |
//!
//! An application is known by its `id`: its path on macOS, and the path of its desktop file
//! elsewhere. One that is asked for is started only when the desktop names it for that item,
//! so a request cannot start a program of its own choosing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line, OpenWith, Opener};
use crate::worker::desktop::{CommandFailure, Desktop, DesktopCommand};
use crate::worker::{failure_from, reason_of};

/// Names a program that is run instead of the desktop's own, with the item's path as its
/// first argument, and after it the application's id, or the word `chooser`, when the item is
/// not opened with the usual application. The tests set it, so that no application starts
/// while they run.
pub const OPEN_PROGRAM_VARIABLE: &str = "COMMANDER_OPEN_PROGRAM";

/// Names a program that is asked instead of the desktop which applications open an item. It
/// gets the item's path and writes what the script for macOS writes: `MACOS_SCRIPT`. The
/// tests set it, so that they do not depend on what is installed.
pub const OPENERS_PROGRAM_VARIABLE: &str = "COMMANDER_OPENERS_PROGRAM";

/// The script that asks macOS which applications open the item whose path is its argument. It
/// writes one JSON object: `default`, the usual application or null, and `others`, every
/// application for the item, the usual one among them; each with its path as `id` and the
/// name Finder shows as `name`. It sends nothing to another program, so it needs no leave.
const MACOS_SCRIPT: &str = r#"ObjC.import('AppKit');
function run(argv) {
  const workspace = $.NSWorkspace.sharedWorkspace;
  const files = $.NSFileManager.defaultManager;
  const item = $.NSURL.fileURLWithPath(argv[0]);
  const described = url => ({ id: url.path.js, name: files.displayNameAtPath(url.path).js });
  const usual = workspace.URLForApplicationToOpenURL(item);
  const all = workspace.URLsForApplicationsToOpenURL(item);
  const others = [];
  for (let index = 0; index < all.count; index++) others.push(described(all.objectAtIndex(index)));
  return JSON.stringify({ default: usual.isNil() ? null : described(usual), others });
}"#;

/// What the desktop says about opening one item.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    /// The application the item opens with when none is chosen; `None` when there is none,
    /// or when the desktop does not tell.
    default_app: Option<Opener>,
    /// Every application the desktop offers for the item, the usual one first.
    apps: Vec<Opener>,
    /// Whether the desktop has a window of its own to choose an application in, and keeps
    /// the applications to itself.
    system_chooser: bool,
}

/// One application, as `MACOS_SCRIPT` writes it.
#[derive(Deserialize)]
struct WrittenApp {
    id: String,
    name: String,
}

/// What `MACOS_SCRIPT` writes.
#[derive(Deserialize)]
struct Written {
    default: Option<WrittenApp>,
    others: Vec<WrittenApp>,
}

/// `Openers` with the applications the desktop has for the item at `path`; an `Error` when
/// there is no such item, or the desktop cannot be asked.
pub fn openers(path: &AbsolutePath) -> Line {
    if let Err(error) = fs::symlink_metadata(path.as_path()) {
        return failure_from(&error, "open", path);
    }
    match found_for(path) {
        Ok(found) => Line::Openers {
            default_app: found.default_app,
            apps: found.apps,
            system_chooser: found.system_chooser,
        },
        Err(reason) => Line::error(
            FailureKind::Other,
            format!(
                "cannot ask which applications open {}: {reason}",
                path.as_str()
            ),
        ),
    }
}

/// `Opened` after the desktop was asked to open the item at `path` with `with`; an `Error`
/// when there is no such item, when the application is not one the desktop offers for it, or
/// when the program that opens it cannot be started or says that it failed.
pub fn open(path: &AbsolutePath, with: &OpenWith) -> Line {
    if let Err(error) = fs::symlink_metadata(path.as_path()) {
        return failure_from(&error, "open", path);
    }
    let command = match command_for(path, with) {
        Ok(command) => command,
        Err(reason) => return Line::error(FailureKind::Other, reason),
    };
    match command.run() {
        Ok(()) => Line::Opened { path: path.clone() },
        Err(failure @ CommandFailure::NotStarted(_)) => {
            Line::error(FailureKind::Other, command.in_a_line(&failure))
        }
        Err(failure) => Line::error(
            FailureKind::Other,
            format!(
                "cannot open {}: {}",
                path.as_str(),
                command.in_a_line(&failure)
            ),
        ),
    }
}

/// The command that opens the item at `path` with `with`, or in a sentence why there is none.
/// A chosen application must be one the desktop names for the item.
fn command_for(path: &AbsolutePath, with: &OpenWith) -> Result<DesktopCommand, String> {
    if let OpenWith::Application { id } = with {
        let found = found_for(path)
            .map_err(|reason| format!("cannot ask which applications open it: {reason}"))?;
        if !found.apps.iter().any(|app| &app.id == id) {
            return Err(format!(
                "{id} is not an application the desktop offers for {}",
                path.as_str()
            ));
        }
    }
    if let Some(mut stand_in) = DesktopCommand::from_variable(OPEN_PROGRAM_VARIABLE, path) {
        match with {
            OpenWith::Default => {}
            OpenWith::Application { id } => stand_in.arguments.push(id.clone()),
            OpenWith::Chooser => stand_in.arguments.push("chooser".to_string()),
        }
        return Ok(stand_in);
    }
    open_command(Desktop::of_this_build(), path, with).ok_or_else(|| match with {
        OpenWith::Chooser => "this desktop has no window to choose an application in".to_string(),
        _ => "this desktop is not told which application to open with".to_string(),
    })
}

/// The command that opens the item at `path` on `desktop` with `with`; `None` for what the
/// desktop has no command for. For an application, `id` is what `Openers` gave.
///
/// Opening does what a double click in the file manager does. For a program that is run:
/// an item that is itself a program is started.
pub fn open_command(
    desktop: Desktop,
    path: &AbsolutePath,
    with: &OpenWith,
) -> Option<DesktopCommand> {
    let item = path.as_str().to_string();
    let command = |program: &str, arguments: Vec<String>, exit_code_tells: bool| DesktopCommand {
        program: program.to_string(),
        arguments,
        exit_code_tells,
    };
    match (desktop, with) {
        (Desktop::MacOs, OpenWith::Default) => Some(command("/usr/bin/open", vec![item], true)),
        (Desktop::MacOs, OpenWith::Application { id }) => Some(command(
            "/usr/bin/open",
            vec!["-a".to_string(), id.clone(), item],
            true,
        )),
        (Desktop::MacOs, OpenWith::Chooser) => None,
        // File Explorer ends with 1 also after it has opened the item.
        (Desktop::Windows, OpenWith::Default) => Some(command("explorer.exe", vec![item], false)),
        (Desktop::Windows, OpenWith::Chooser) => Some(command(
            "rundll32.exe",
            vec!["shell32.dll,OpenAs_RunDLL".to_string(), item],
            false,
        )),
        (Desktop::Windows, OpenWith::Application { .. }) => None,
        (Desktop::Other, OpenWith::Default) => Some(command("xdg-open", vec![item], true)),
        (Desktop::Other, OpenWith::Application { id }) => Some(command(
            "gio",
            vec!["launch".to_string(), id.clone(), item],
            true,
        )),
        (Desktop::Other, OpenWith::Chooser) => None,
    }
}

/// What the desktop says about opening the item at `path`, or in a sentence why it cannot be
/// asked.
fn found_for(path: &AbsolutePath) -> Result<Found, String> {
    if let Ok(stand_in) = std::env::var(OPENERS_PROGRAM_VARIABLE) {
        if !stand_in.is_empty() {
            let written = output_of(&stand_in, &[path.as_str()])?;
            return found_in_written(&written);
        }
    }
    match Desktop::of_this_build() {
        Desktop::MacOs => {
            let arguments = ["-l", "JavaScript", "-e", MACOS_SCRIPT, path.as_str()];
            found_in_written(&output_of("/usr/bin/osascript", &arguments)?)
        }
        Desktop::Windows => Ok(Found {
            default_app: None,
            apps: Vec::new(),
            system_chooser: true,
        }),
        Desktop::Other => found_on_a_freedesktop(path),
    }
}

/// Everything `program` wrote to its standard output when run with `arguments`, in the plain
/// locale so that what it writes can be read; why not, in a sentence, when it could not be
/// started or said that it failed.
fn output_of(program: &str, arguments: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("cannot start {program}: {}", reason_of(&error)))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(
        match said.lines().rev().find(|line| !line.trim().is_empty()) {
            Some(line) => line.trim().to_string(),
            None => format!("{program} ended with {}", output.status),
        },
    )
}

/// What `MACOS_SCRIPT` wrote as `text`, as a `Found`: each application once, the usual one
/// first, and named without the `.app` its folder ends with.
fn found_in_written(text: &str) -> Result<Found, String> {
    let written: Written = serde_json::from_str(text.trim())
        .map_err(|error| format!("what was written about the applications is not read: {error}"))?;
    let opener = |app: WrittenApp| Opener {
        name: app
            .name
            .strip_suffix(".app")
            .unwrap_or(&app.name)
            .to_string(),
        id: app.id,
    };
    let default_app = written.default.map(opener);
    let mut apps: Vec<Opener> = default_app.iter().cloned().collect();
    for app in written.others.into_iter().map(opener) {
        if !apps.iter().any(|listed| listed.id == app.id) {
            apps.push(app);
        }
    }
    Ok(Found {
        default_app,
        apps,
        system_chooser: false,
    })
}

/// What a desktop of the freedesktop.org conventions says about the item at `path`: `gio`
/// tells the item's type and the applications of the type, and each application's desktop
/// file tells its name. An application whose desktop file is not found is left out, because
/// it could not be started.
fn found_on_a_freedesktop(path: &AbsolutePath) -> Result<Found, String> {
    let about_the_item = output_of(
        "gio",
        &["info", "-a", "standard::content-type", path.as_str()],
    )?;
    let content_type = content_type_in(&about_the_item)
        .ok_or_else(|| "gio does not say what type the item is of".to_string())?;
    let about_the_type = output_of("gio", &["mime", &content_type])?;
    let (default_id, ids) = applications_in_gio_mime(&about_the_type);
    let directories = application_directories(
        std::env::var("XDG_DATA_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
        std::env::var("XDG_DATA_DIRS").ok().as_deref(),
    );
    let opener_of = |id: &String| opener_of_desktop_id(id, &directories);
    let default_app = default_id.as_ref().and_then(opener_of);
    let mut apps: Vec<Opener> = default_app.iter().cloned().collect();
    for app in ids.iter().filter_map(opener_of) {
        if !apps.iter().any(|listed| listed.id == app.id) {
            apps.push(app);
        }
    }
    Ok(Found {
        default_app,
        apps,
        system_chooser: false,
    })
}

/// The type that `gio info -a standard::content-type` names in `text`, such as `text/plain`.
fn content_type_in(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (_, value) = line.split_once("standard::content-type:")?;
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

/// The desktop file ids in what `gio mime TYPE` wrote: the usual application's, when the
/// type has one, and all of them in the order written, each once. The usual one is at the
/// end of a line that starts at the margin; the others are one to a line, set in.
fn applications_in_gio_mime(text: &str) -> (Option<String>, Vec<String>) {
    let mut default_id = None;
    let mut ids: Vec<String> = Vec::new();
    for line in text.lines() {
        let set_in = line.starts_with([' ', '\t']);
        let last_word = line
            .rsplit([' ', '\t'])
            .next()
            .unwrap_or_default()
            .to_string();
        if !last_word.ends_with(".desktop") {
            continue;
        }
        if !set_in && default_id.is_none() {
            default_id = Some(last_word.clone());
        }
        if !ids.contains(&last_word) {
            ids.push(last_word);
        }
    }
    (default_id, ids)
}

/// The directories that hold desktop files, in the order they are looked in: the user's own
/// (`data_home`, or `.local/share` in `home`), then the system's (`data_directories`,
/// separated by colons, or the two the convention gives when it is not set).
fn application_directories(
    data_home: Option<&str>,
    home: Option<&str>,
    data_directories: Option<&str>,
) -> Vec<PathBuf> {
    let own = match (data_home.filter(|text| !text.is_empty()), home) {
        (Some(data_home), _) => Some(PathBuf::from(data_home)),
        (None, Some(home)) => Some(Path::new(home).join(".local/share")),
        (None, None) => None,
    };
    let of_the_system = data_directories
        .filter(|text| !text.is_empty())
        .unwrap_or("/usr/local/share:/usr/share");
    own.into_iter()
        .chain(
            of_the_system
                .split(':')
                .filter(|text| !text.is_empty())
                .map(PathBuf::from),
        )
        .map(|directory| directory.join("applications"))
        .collect()
}

/// Where the desktop file with the id `id` may be, below a directory of desktop files: under
/// the id itself, and under the id with its first hyphens read as folders, since the id of
/// `kde/okular.desktop` is `kde-okular.desktop`.
fn places_of_desktop_id(id: &str) -> Vec<String> {
    let mut places = vec![id.to_string()];
    let mut in_folders = id.to_string();
    while let Some(at) = in_folders.find('-') {
        in_folders.replace_range(at..=at, "/");
        places.push(in_folders.clone());
    }
    places
}

/// The application whose desktop file has the id `id`, looked for in `directories`: its `id`
/// is the file's path and its name the one the file gives. `None` when no such file is found
/// or it has no name.
fn opener_of_desktop_id(id: &str, directories: &[PathBuf]) -> Option<Opener> {
    for directory in directories {
        for place in places_of_desktop_id(id) {
            let file = directory.join(place);
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            let name = name_in_desktop_file(&text)?;
            return Some(Opener {
                id: file.to_str()?.to_string(),
                name,
            });
        }
    }
    None
}

/// The application's name in the text of its desktop file: the `Name` of the group
/// `[Desktop Entry]`, in the language no locale is named for.
fn name_in_desktop_file(text: &str) -> Option<String> {
    let mut in_the_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_the_entry = line == "[Desktop Entry]";
        } else if in_the_entry {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "Name" && !value.trim().is_empty() {
                    return Some(value.trim().to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that must be absolute already.
    fn path(text: &str) -> AbsolutePath {
        AbsolutePath::try_from(text.to_string()).unwrap()
    }

    /// An application.
    fn app(id: &str, name: &str) -> Opener {
        Opener {
            id: id.to_string(),
            name: name.to_string(),
        }
    }

    /// The program and arguments of the command for `with` on `desktop`, for one item.
    fn command(desktop: Desktop, with: &OpenWith) -> Option<(String, Vec<String>, bool)> {
        open_command(desktop, &path("/Users/you/notes.txt"), with)
            .map(|command| (command.program, command.arguments, command.exit_code_tells))
    }

    /// A chosen application.
    fn chosen(id: &str) -> OpenWith {
        OpenWith::Application { id: id.to_string() }
    }

    /// Owned texts.
    fn texts(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn macos_opens_with_open_and_names_a_chosen_application_by_its_path() {
        assert_eq!(
            command(Desktop::MacOs, &OpenWith::Default),
            Some((
                "/usr/bin/open".to_string(),
                texts(&["/Users/you/notes.txt"]),
                true
            ))
        );
        assert_eq!(
            command(Desktop::MacOs, &chosen("/System/Applications/TextEdit.app")),
            Some((
                "/usr/bin/open".to_string(),
                texts(&[
                    "-a",
                    "/System/Applications/TextEdit.app",
                    "/Users/you/notes.txt"
                ]),
                true
            ))
        );
        assert_eq!(command(Desktop::MacOs, &OpenWith::Chooser), None);
    }

    #[test]
    fn windows_opens_with_file_explorer_and_has_its_own_window_to_choose_in() {
        assert_eq!(
            command(Desktop::Windows, &OpenWith::Default),
            Some((
                "explorer.exe".to_string(),
                texts(&["/Users/you/notes.txt"]),
                false
            ))
        );
        assert_eq!(
            command(Desktop::Windows, &OpenWith::Chooser),
            Some((
                "rundll32.exe".to_string(),
                texts(&["shell32.dll,OpenAs_RunDLL", "/Users/you/notes.txt"]),
                false
            ))
        );
        assert_eq!(command(Desktop::Windows, &chosen("notepad.exe")), None);
    }

    #[test]
    fn another_desktop_opens_with_xdg_open_and_launches_a_chosen_desktop_file() {
        assert_eq!(
            command(Desktop::Other, &OpenWith::Default),
            Some((
                "xdg-open".to_string(),
                texts(&["/Users/you/notes.txt"]),
                true
            ))
        );
        assert_eq!(
            command(
                Desktop::Other,
                &chosen("/usr/share/applications/org.gnome.TextEditor.desktop")
            ),
            Some((
                "gio".to_string(),
                texts(&[
                    "launch",
                    "/usr/share/applications/org.gnome.TextEditor.desktop",
                    "/Users/you/notes.txt"
                ]),
                true
            ))
        );
        assert_eq!(command(Desktop::Other, &OpenWith::Chooser), None);
    }

    #[test]
    fn what_macos_wrote_is_read_with_each_application_once_and_the_usual_one_first() {
        let written = r#"{"default":{"id":"/Applications/Second.app","name":"Second.app"},
            "others":[{"id":"/Applications/First.app","name":"First"},
                      {"id":"/Applications/Second.app","name":"Second.app"},
                      {"id":"/Applications/First.app","name":"First"}]}"#;
        assert_eq!(
            found_in_written(written),
            Ok(Found {
                default_app: Some(app("/Applications/Second.app", "Second")),
                apps: vec![
                    app("/Applications/Second.app", "Second"),
                    app("/Applications/First.app", "First")
                ],
                system_chooser: false,
            })
        );
        assert_eq!(
            found_in_written(r#"{"default":null,"others":[]}"#),
            Ok(Found {
                default_app: None,
                apps: Vec::new(),
                system_chooser: false,
            })
        );
        assert!(found_in_written("no such thing").is_err());
    }

    #[test]
    fn the_items_type_is_read_from_what_gio_info_wrote() {
        let written =
            "uri: file:///home/you/notes.txt\nattributes:\n  standard::content-type: text/plain\n";
        assert_eq!(content_type_in(written), Some("text/plain".to_string()));
        assert_eq!(content_type_in("attributes:\n"), None);
    }

    #[test]
    fn the_applications_of_a_type_are_read_from_what_gio_mime_wrote() {
        let written = "Default application for 'text/plain': org.gnome.TextEditor.desktop\n\
                       Registered applications:\n\
                       \torg.gnome.TextEditor.desktop\n\
                       \tcode.desktop\n\
                       Recommended applications:\n\
                       \torg.gnome.TextEditor.desktop\n\
                       \tcode.desktop\n";
        assert_eq!(
            applications_in_gio_mime(written),
            (
                Some("org.gnome.TextEditor.desktop".to_string()),
                texts(&["org.gnome.TextEditor.desktop", "code.desktop"])
            )
        );
        let none = "No default applications for 'application/x-thing'\n";
        assert_eq!(applications_in_gio_mime(none), (None, Vec::new()));
        let no_usual = "No default applications for 'text/x-thing'\nRegistered applications:\n\tcode.desktop\n";
        assert_eq!(
            applications_in_gio_mime(no_usual),
            (None, texts(&["code.desktop"]))
        );
    }

    #[test]
    fn desktop_files_are_looked_for_in_the_users_directory_and_then_the_systems() {
        let shown = |directories: Vec<PathBuf>| -> Vec<String> {
            directories
                .iter()
                .map(|directory| directory.display().to_string())
                .collect()
        };
        assert_eq!(
            shown(application_directories(None, Some("/home/you"), None)),
            [
                "/home/you/.local/share/applications",
                "/usr/local/share/applications",
                "/usr/share/applications"
            ]
        );
        assert_eq!(
            shown(application_directories(
                Some("/data/own"),
                Some("/home/you"),
                Some("/opt/share:/usr/share")
            )),
            [
                "/data/own/applications",
                "/opt/share/applications",
                "/usr/share/applications"
            ]
        );
        assert_eq!(
            shown(application_directories(None, None, Some(""))),
            ["/usr/local/share/applications", "/usr/share/applications"]
        );
    }

    #[test]
    fn a_desktop_id_is_also_looked_for_with_its_hyphens_as_folders() {
        assert_eq!(places_of_desktop_id("code.desktop"), ["code.desktop"]);
        assert_eq!(
            places_of_desktop_id("kde-org-okular.desktop"),
            [
                "kde-org-okular.desktop",
                "kde/org-okular.desktop",
                "kde/org/okular.desktop"
            ]
        );
    }

    #[test]
    fn an_application_is_named_by_its_desktop_file() {
        let text = "[Desktop Action new]\nName=New Window\n\n[Desktop Entry]\nType=Application\n\
                    Name[da]=Teksteditor\nName = Text Editor \nExec=editor %U\n";
        assert_eq!(name_in_desktop_file(text), Some("Text Editor".to_string()));
        assert_eq!(name_in_desktop_file("[Desktop Entry]\nExec=editor\n"), None);

        let directory =
            std::env::temp_dir().join(format!("commander-openers-{}", std::process::id()));
        let applications = directory.join("applications");
        fs::create_dir_all(applications.join("kde")).unwrap();
        fs::write(
            applications.join("kde/okular.desktop"),
            "[Desktop Entry]\nName=Okular\n",
        )
        .unwrap();
        let found = opener_of_desktop_id("kde-okular.desktop", std::slice::from_ref(&applications));
        assert_eq!(
            found,
            Some(app(
                applications.join("kde/okular.desktop").to_str().unwrap(),
                "Okular"
            ))
        );
        assert_eq!(
            opener_of_desktop_id("missing.desktop", std::slice::from_ref(&applications)),
            None
        );
        fs::remove_dir_all(&directory).unwrap();
    }
}
