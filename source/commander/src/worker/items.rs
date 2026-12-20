//! The items of one directory that an operation is about, and the items that are never moved
//! to the Trash, whoever asks.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line};
use crate::worker::reason_of;

/// One item of the directory.
pub struct Item {
    /// Its name in the directory.
    pub name: String,
    /// Where it is.
    pub path: AbsolutePath,
}

/// The items called `names` in `directory`; an `Error` line when a name is not one name of an
/// item (`a/b`, `..`, an empty one), because such a name would reach outside the directory.
pub fn items_of(directory: &AbsolutePath, names: &[String]) -> Result<Vec<Item>, Line> {
    let mut items = Vec::with_capacity(names.len());
    for name in names {
        let Some(path) = directory.child(name) else {
            return Err(Line::error(
                FailureKind::Other,
                format!(
                    "not the name of an item in {}: {name:?}",
                    directory.as_str()
                ),
            ));
        };
        items.push(Item {
            name: name.clone(),
            path,
        });
    }
    Ok(items)
}

/// Why an item cannot be looked at, as the end of a sentence about it.
pub fn why_not_looked_at(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "it is not there any more".to_string(),
        _ => reason_of(error),
    }
}

/// What is never moved to the Trash from one directory: an item that holds the home directory
/// or the Trash, a disk, and anything that is in the Trash already.
pub struct NeverTrashed {
    /// The home directory's real path, when it has one.
    real_home: Option<PathBuf>,
    /// The real paths of the places a desktop keeps its Trash in.
    trash_folders: Vec<PathBuf>,
    /// The disk the directory is on.
    device_of_directory: Option<u64>,
    /// Whether the directory is in the Trash itself.
    directory_is_in_trash: bool,
}

impl NeverTrashed {
    /// The rules for the items of `directory`, for a user whose home directory is `home`.
    pub fn in_directory(directory: &AbsolutePath, home: &AbsolutePath) -> NeverTrashed {
        let real_home = fs::canonicalize(home.as_path()).ok();
        // Finder's Trash, the one iCloud keeps for what it holds, and the one of the
        // freedesktop.org convention.
        let trash_folders: Vec<PathBuf> = real_home
            .iter()
            .flat_map(|home| {
                [
                    home.join(".Trash"),
                    home.join("Library/Mobile Documents/.Trash"),
                    home.join(".local/share/Trash"),
                ]
            })
            .collect();
        let real_directory = fs::canonicalize(directory.as_path()).ok();
        let directory_is_in_trash = real_directory.as_ref().is_some_and(|directory| {
            trash_folders
                .iter()
                .any(|trash| directory.starts_with(trash))
        });
        NeverTrashed {
            real_home,
            trash_folders,
            device_of_directory: fs::metadata(directory.as_path())
                .ok()
                .map(|metadata| metadata.dev()),
            directory_is_in_trash,
        }
    }

    /// Why nothing of the directory is moved to the Trash, when that is so.
    pub fn for_the_directory(&self) -> Option<&'static str> {
        self.directory_is_in_trash
            .then_some("it is in the Trash already")
    }

    /// Why `item` is never moved to the Trash, or `None` when it may be. `metadata` is the
    /// item's own, not that of what a link leads to: a link is moved itself, so where it
    /// leads does not matter.
    pub fn for_item(&self, item: &Item, metadata: &fs::Metadata) -> Option<&'static str> {
        if self.directory_is_in_trash {
            return Some("it is in the Trash already");
        }
        self.holds_what_must_stay(&item.path, metadata)
    }

    /// Why the item at `path` must stay where it is and as it is called, or `None` when it
    /// need not: it is a disk, or it holds the home directory or the Trash. This is what
    /// keeps such an item from being moved to the Trash, from being renamed, and from being
    /// moved to another directory.
    pub fn holds_what_must_stay(
        &self,
        path: &AbsolutePath,
        metadata: &fs::Metadata,
    ) -> Option<&'static str> {
        if !metadata.is_dir() {
            return None;
        }
        if self
            .device_of_directory
            .is_some_and(|device| device != metadata.dev())
        {
            return Some("it is a disk of its own, not an item on this one");
        }
        let real_item = fs::canonicalize(path.as_path()).ok()?;
        if self
            .real_home
            .as_ref()
            .is_some_and(|home| home.starts_with(&real_item))
        {
            return Some("it holds your home directory");
        }
        if self
            .trash_folders
            .iter()
            .any(|trash| trash.starts_with(&real_item))
        {
            return Some("it holds the Trash");
        }
        None
    }
}
