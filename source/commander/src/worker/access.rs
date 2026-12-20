//! What the user may do with an item, as far as it can be told without trying.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// How many paths one question to the shell carries.
const PATHS_PER_QUESTION: usize = 100;
/// The bit of a directory's mode that lets only an item's owner take it out.
pub const STICKY: u32 = 0o1000;

/// Whether the item is marked as one that must not be changed or removed.
#[cfg(target_os = "macos")]
pub fn is_locked(metadata: &fs::Metadata) -> bool {
    // The user's and the system's "immutable" and "append only" flags, the system's "no
    // unlink", and the flag of what System Integrity Protection guards.
    const KEEPS_IT_IN_PLACE: u32 = 0x2 | 0x4 | 0x2_0000 | 0x4_0000 | 0x8_0000 | 0x10_0000;
    std::os::macos::fs::MetadataExt::st_flags(metadata) & KEEPS_IT_IN_PLACE != 0
}

/// Whether the item is marked as one that must not be changed; only macOS tells.
#[cfg(not(target_os = "macos"))]
pub fn is_locked(_metadata: &fs::Metadata) -> bool {
    false
}

/// What the user may do with a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// Add, rename and take out items.
    pub write: bool,
    /// Reach the items in it.
    pub search: bool,
}

impl Access {
    /// Whether items can be added to the directory and taken out of it.
    pub fn may_change(self) -> bool {
        self.write && self.search
    }
}

/// What the user may do with each of `paths`, in their order, as the system judges it: the
/// shell asks the system, so access lists and read-only disks count as well as the mode.
/// `None` when the shell cannot be asked; then there is no forecast.
pub fn access_of<P: AsRef<Path>>(paths: &[P]) -> Option<Vec<Access>> {
    const QUESTION: &str = r#"for path do
  write=n; search=n
  [ -w "$path" ] && write=y
  [ -x "$path" ] && search=y
  echo "$write$search"
done"#;
    let mut answers = Vec::with_capacity(paths.len());
    for question in paths.chunks(PATHS_PER_QUESTION) {
        let output = Command::new("/bin/sh")
            .args(["-c", QUESTION, "sh"])
            .args(question.iter().map(|path| path.as_ref()))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        let of_question: Vec<Access> = text
            .lines()
            .map(|line| Access {
                write: line.starts_with('y'),
                search: line.ends_with('y'),
            })
            .collect();
        if of_question.len() != question.len() {
            return None;
        }
        answers.extend(of_question);
    }
    Some(answers)
}

/// The number of the user this worker runs as, from `id -u`; `None` when it cannot be asked.
pub fn user_id() -> Option<u32> {
    let output = Command::new("id")
        .arg("-u")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()?.trim().parse().ok()
}
