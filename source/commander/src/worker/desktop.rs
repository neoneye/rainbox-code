//! The desktop's own programs, which a worker starts for what it cannot do itself: showing an
//! item in the file manager, and moving one to the Trash.

use std::process::{Command, Stdio};

use crate::path::AbsolutePath;
use crate::worker::reason_of;

/// The kinds of desktop, by which programs they have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    /// Finder, and `/usr/bin/trash`.
    MacOs,
    /// File Explorer, and the Recycle Bin.
    Windows,
    /// A desktop that follows the freedesktop.org conventions: `xdg-open` and `gio`.
    Other,
}

impl Desktop {
    /// The desktop this program was built for.
    pub fn of_this_build() -> Desktop {
        if cfg!(target_os = "macos") {
            Desktop::MacOs
        } else if cfg!(target_os = "windows") {
            Desktop::Windows
        } else {
            Desktop::Other
        }
    }
}

/// A program to start, and how to read its ending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopCommand {
    /// The program's name, or its path.
    pub program: String,
    /// What it is given.
    pub arguments: Vec<String>,
    /// Whether an exit code other than 0 means that it failed. File Explorer ends with 1 also
    /// after it has opened its window.
    pub exit_code_tells: bool,
}

/// How a program let its worker down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandFailure {
    /// It could not be started; the text is the system's reason.
    NotStarted(String),
    /// It ran and said that it failed.
    Failed {
        /// Everything it wrote to its standard error.
        said: String,
        /// How it ended, such as "exit status: 5".
        ended: String,
    },
}

impl DesktopCommand {
    /// The program that the environment variable `variable` names, with `path` as its one
    /// argument; `None` when the variable is not set. The tests set such variables, so that
    /// no window opens and nothing reaches the real Trash while they run.
    pub fn from_variable(variable: &str, path: &AbsolutePath) -> Option<DesktopCommand> {
        let program = std::env::var(variable)
            .ok()
            .filter(|text| !text.is_empty())?;
        Some(DesktopCommand {
            program,
            arguments: vec![path.as_str().to_string()],
            exit_code_tells: true,
        })
    }

    /// Runs the program and waits for it to end. It gets no way to write into this worker's
    /// output, which is lines of the protocol; what it says about a failure is kept.
    pub fn run(&self) -> Result<(), CommandFailure> {
        let output = Command::new(&self.program)
            .args(&self.arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| CommandFailure::NotStarted(reason_of(&error)))?;
        if self.exit_code_tells && !output.status.success() {
            return Err(CommandFailure::Failed {
                said: String::from_utf8_lossy(&output.stderr).into_owned(),
                ended: output.status.to_string(),
            });
        }
        Ok(())
    }

    /// A failure of this program in one line: why it did not start, or the last line it wrote,
    /// or how it ended when it wrote nothing.
    pub fn in_a_line(&self, failure: &CommandFailure) -> String {
        match failure {
            CommandFailure::NotStarted(reason) => {
                format!("cannot start {}: {reason}", self.program)
            }
            CommandFailure::Failed { said, ended } => {
                match said.lines().rev().find(|line| !line.trim().is_empty()) {
                    Some(line) => line.trim().to_string(),
                    None => format!("{} ended with {ended}", self.program),
                }
            }
        }
    }
}
