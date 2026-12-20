//! Absolute paths: made from text alone, never from the disk.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The longest text a path may be made from, in bytes; a longer one is refused. The path a
/// running page asks for is held to the same limit.
pub const MAX_PATH_BYTES: usize = 4096;

/// A path that is always absolute and UTF-8, with `.` and `..` already resolved by the text.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AbsolutePath {
    text: String,
}

/// Why a piece of text is not an acceptable path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathRefused {
    /// The text holds a zero byte.
    ContainsZeroByte,
    /// The text does not start at the root.
    NotAbsolute,
    /// The home directory is not known.
    HomeUnknown,
    /// The text is longer than `MAX_PATH_BYTES`.
    TooLong,
}

impl fmt::Display for PathRefused {
    /// Writes the refusal as a plain sentence.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sentence = match self {
            PathRefused::ContainsZeroByte => "the path contains a zero byte",
            PathRefused::NotAbsolute => "the path is not absolute",
            PathRefused::HomeUnknown => "the home directory is not known",
            PathRefused::TooLong => {
                return write!(formatter, "the path is longer than {MAX_PATH_BYTES} bytes");
            }
        };
        formatter.write_str(sentence)
    }
}

impl std::error::Error for PathRefused {}

impl AbsolutePath {
    /// Makes a path from what a request carries: empty is `home`, a leading `~` is `home`,
    /// and anything else must start with `/`. Text longer than `MAX_PATH_BYTES` is refused.
    pub fn from_request(text: &str, home: &AbsolutePath) -> Result<AbsolutePath, PathRefused> {
        if text.len() > MAX_PATH_BYTES {
            return Err(PathRefused::TooLong);
        }
        if text.contains('\0') {
            return Err(PathRefused::ContainsZeroByte);
        }
        if text.is_empty() || text == "~" {
            return Ok(home.clone());
        }
        if let Some(rest) = text.strip_prefix("~/") {
            let joined = format!("{}/{}", home.as_str(), rest);
            return AbsolutePath::from_absolute_text(&joined);
        }
        AbsolutePath::from_absolute_text(text)
    }

    /// Reads the home directory from `$HOME`.
    pub fn home_from_environment() -> Result<AbsolutePath, PathRefused> {
        let home = std::env::var("HOME").map_err(|_| PathRefused::HomeUnknown)?;
        AbsolutePath::from_absolute_text(&home).map_err(|_| PathRefused::HomeUnknown)
    }

    /// A path the disk gave back, such as one from `canonicalize`, as an `AbsolutePath`; `None`
    /// when it is not UTF-8 or not absolute. It reads nothing itself.
    pub fn from_resolved(path: &Path) -> Option<AbsolutePath> {
        let text = path.to_str()?;
        AbsolutePath::from_absolute_text(text).ok()
    }

    /// The directory above this one, or `None` at the root.
    pub fn parent(&self) -> Option<AbsolutePath> {
        if self.text == "/" {
            return None;
        }
        let cut = self.text.rfind('/').unwrap_or(0);
        let text = if cut == 0 { "/" } else { &self.text[..cut] };
        Some(AbsolutePath {
            text: text.to_string(),
        })
    }

    /// The item called `name` in this directory; `None` when `name` is not one name of an
    /// item: empty, `.`, `..`, or with a `/` or a zero byte in it.
    pub fn child(&self, name: &str) -> Option<AbsolutePath> {
        let is_one_name = !name.is_empty()
            && name != "."
            && name != ".."
            && !name.contains('/')
            && !name.contains('\0');
        if !is_one_name {
            return None;
        }
        let joined = if self.text == "/" {
            format!("/{name}")
        } else {
            format!("{}/{name}", self.text)
        };
        AbsolutePath::from_absolute_text(&joined).ok()
    }

    /// The last name, or `None` at the root.
    pub fn file_name(&self) -> Option<&str> {
        if self.text == "/" {
            return None;
        }
        self.text.rsplit('/').next()
    }

    /// Whether this path is `directory` itself or below it, comparing whole names.
    pub fn is_inside(&self, directory: &AbsolutePath) -> bool {
        if directory.text == "/" {
            return true;
        }
        match self.text.strip_prefix(directory.text.as_str()) {
            Some(rest) => rest.is_empty() || rest.starts_with('/'),
            None => false,
        }
    }

    /// The path as a standard library path.
    pub fn as_path(&self) -> &Path {
        Path::new(&self.text)
    }

    /// The path as text.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Resolves `.` and `..` in text that starts with `/`; `..` stops at the root. Every path
    /// is made here, so the refusals here hold for each of them.
    fn from_absolute_text(text: &str) -> Result<AbsolutePath, PathRefused> {
        if text.len() > MAX_PATH_BYTES {
            return Err(PathRefused::TooLong);
        }
        if text.contains('\0') {
            return Err(PathRefused::ContainsZeroByte);
        }
        if !text.starts_with('/') {
            return Err(PathRefused::NotAbsolute);
        }
        let mut names: Vec<&str> = Vec::new();
        for name in text.split('/') {
            match name {
                "" | "." => {}
                ".." => {
                    names.pop();
                }
                other => names.push(other),
            }
        }
        let resolved = format!("/{}", names.join("/"));
        Ok(AbsolutePath { text: resolved })
    }
}

impl TryFrom<String> for AbsolutePath {
    type Error = PathRefused;

    /// Accepts only text that is already absolute (no home to fall back on).
    fn try_from(text: String) -> Result<AbsolutePath, PathRefused> {
        AbsolutePath::from_absolute_text(&text)
    }
}

impl From<AbsolutePath> for String {
    /// Gives the path's text.
    fn from(path: AbsolutePath) -> String {
        path.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The root directory.
    fn root() -> AbsolutePath {
        AbsolutePath::try_from("/".to_string()).unwrap()
    }

    /// A made-up home directory.
    fn home() -> AbsolutePath {
        AbsolutePath::from_request("/Users/you", &root()).unwrap()
    }

    /// A request path that must be accepted.
    fn from(text: &str) -> AbsolutePath {
        AbsolutePath::from_request(text, &home()).unwrap()
    }

    /// A request path that may be refused.
    fn try_from(text: &str) -> Result<AbsolutePath, PathRefused> {
        AbsolutePath::from_request(text, &home())
    }

    #[test]
    fn empty_is_home() {
        assert_eq!(from("").as_str(), "/Users/you");
    }
    #[test]
    fn tilde_is_expanded() {
        assert_eq!(from("~/notes").as_str(), "/Users/you/notes");
        assert_eq!(from("~").as_str(), "/Users/you");
    }
    #[test]
    fn dots_are_resolved_by_text() {
        assert_eq!(from("/a/./b/../c/").as_str(), "/a/c");
    }
    #[test]
    fn cannot_climb_above_root() {
        assert_eq!(from("/../..").as_str(), "/");
    }
    #[test]
    fn root_has_no_parent() {
        assert!(from("/").parent().is_none());
    }
    #[test]
    fn parent_and_file_name() {
        assert_eq!(from("/a/b").parent().unwrap().as_str(), "/a");
        assert_eq!(from("/a").parent().unwrap().as_str(), "/");
        assert_eq!(from("/a/b").file_name(), Some("b"));
        assert_eq!(from("/").file_name(), None);
    }
    #[test]
    fn zero_byte_is_refused() {
        assert!(matches!(
            try_from("/a\0b"),
            Err(PathRefused::ContainsZeroByte)
        ));
    }
    #[test]
    fn relative_is_refused() {
        assert!(matches!(try_from("a/b"), Err(PathRefused::NotAbsolute)));
    }
    #[test]
    fn a_path_longer_than_the_limit_is_refused() {
        let longest = format!("/{}", "a".repeat(MAX_PATH_BYTES - 1));
        assert_eq!(from(&longest).as_str(), longest);
        let longer = format!("/{}", "a".repeat(MAX_PATH_BYTES));
        assert!(matches!(try_from(&longer), Err(PathRefused::TooLong)));
        let tilde = format!("~/{}", "a".repeat(MAX_PATH_BYTES - 4));
        assert!(matches!(try_from(&tilde), Err(PathRefused::TooLong)));
        assert!(serde_json::from_str::<AbsolutePath>(&format!("\"{longer}\"")).is_err());
        assert_eq!(
            PathRefused::TooLong.to_string(),
            "the path is longer than 4096 bytes"
        );
    }
    #[test]
    fn a_child_is_one_name_below_the_directory() {
        let directory = AbsolutePath::try_from("/a/b".to_string()).unwrap();
        assert_eq!(directory.child("c.txt").unwrap().as_str(), "/a/b/c.txt");
        assert_eq!(
            directory.child("my notes").unwrap().as_str(),
            "/a/b/my notes"
        );
        let root = AbsolutePath::try_from("/".to_string()).unwrap();
        assert_eq!(root.child("a").unwrap().as_str(), "/a");
        for not_a_name in ["", ".", "..", "c/d", "../x", "/etc", "a\0b"] {
            assert_eq!(directory.child(not_a_name), None, "{not_a_name:?}");
        }
    }

    #[test]
    fn inside_is_by_whole_names() {
        assert!(from("/a/b").is_inside(&from("/a")));
        assert!(from("/a").is_inside(&from("/a")));
        assert!(from("/a").is_inside(&from("/")));
        assert!(!from("/ab").is_inside(&from("/a")));
    }
    #[test]
    fn a_resolved_path_must_be_absolute() {
        assert_eq!(
            AbsolutePath::from_resolved(Path::new("/a/b")),
            Some(from("/a/b"))
        );
        assert_eq!(AbsolutePath::from_resolved(Path::new("a/b")), None);
    }
    #[test]
    fn json_refuses_what_from_request_refuses() {
        assert!(serde_json::from_str::<AbsolutePath>("\"a/../b\"").is_err());
        assert!(serde_json::from_str::<AbsolutePath>("\"\"").is_err());
        let parsed: AbsolutePath = serde_json::from_str("\"/a/../b\"").unwrap();
        assert_eq!(parsed.as_str(), "/b");
    }
    #[test]
    fn home_is_read_from_the_environment() {
        assert!(AbsolutePath::home_from_environment().is_ok());
    }
    #[test]
    fn refusals_read_as_sentences() {
        assert_eq!(
            PathRefused::NotAbsolute.to_string(),
            "the path is not absolute"
        );
    }
}
