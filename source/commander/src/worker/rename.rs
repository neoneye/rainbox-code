//! `Rename`: one item of a directory given another name in the same directory. It never
//! takes the place of an item that is already there.

use std::fs;
use std::os::unix::fs::MetadataExt;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line};
use crate::worker::failure_from;
use crate::worker::items::NeverTrashed;

/// Renames the item called `name` in `directory` to `new_name`; `Renamed` with where it is
/// then, or an `Error`: a name that is not one name of an item, an item that is not there, a
/// name that another item has, an item that must stay as it is, or the system's refusal.
///
/// Whether the name is free is looked at just before the renaming. The standard library has
/// no call that does both in one step, so an item that appears under the name in the moment
/// between would be replaced.
pub fn rename(directory: &AbsolutePath, name: &str, new_name: &str, home: &AbsolutePath) -> Line {
    let (Some(from), Some(to)) = (directory.child(name), directory.child(new_name)) else {
        let not_a_name = if directory.child(name).is_none() {
            name
        } else {
            new_name
        };
        return Line::error(
            FailureKind::Other,
            format!("not a name an item can have: {not_a_name:?}"),
        );
    };
    if name == new_name {
        return Line::error(FailureKind::Other, format!("{name} is its name already"));
    }
    // A link is renamed itself, so its own metadata is read, not that of what it leads to.
    let of_item = match fs::symlink_metadata(from.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => return failure_from(&error, "rename", &from),
    };
    let stays = NeverTrashed::in_directory(directory, home).holds_what_must_stay(&from, &of_item);
    if let Some(reason) = stays {
        return Line::error(
            FailureKind::Other,
            format!("cannot rename {}: {reason}", from.as_str()),
        );
    }
    if let Ok(of_other) = fs::symlink_metadata(to.as_path()) {
        // Where capitals do not tell names apart, the new name finds the item itself when
        // only its capitals change. That is no other item, and the renaming goes on.
        let is_the_item_itself = of_other.dev() == of_item.dev() && of_other.ino() == of_item.ino();
        if !is_the_item_itself {
            return Line::error(
                FailureKind::Other,
                format!(
                    "there is already an item called {new_name} in {}",
                    directory.as_str()
                ),
            );
        }
    }
    match fs::rename(from.as_path(), to.as_path()) {
        Ok(()) => Line::Renamed { path: to },
        Err(error) => failure_from(&error, "rename", &from),
    }
}
