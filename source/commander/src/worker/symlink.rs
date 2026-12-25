//! `Symlink`: a new symlink to an item, in the item's directory or in another.
//!
//! The link is made by one call of the system that makes it only when its name is free, so it
//! never takes the place of an item that is there. The item itself is not touched, and may be
//! anything: a file, a directory, or a link, which is then what the new link leads to, and not
//! what that one leads to.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::symlink as make_symlink;
use std::path::{Component, Path, PathBuf};

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line, SymlinkTarget};
use crate::worker::failure_from;

/// Makes a symlink called `new_name` in `destination` to the item called `name` in
/// `directory`: `Created` with where the link is, or an `Error` when a name is not one name of
/// an item, the item is not there, the new name is taken, or the system refuses.
pub fn symlink(
    directory: &AbsolutePath,
    name: &str,
    destination: &AbsolutePath,
    new_name: &str,
    target: SymlinkTarget,
) -> Line {
    let not_a_name = |name: &str| {
        let message = format!("not a name an item can have: {name:?}");
        Line::error(FailureKind::Other, message)
    };
    let Some(item) = directory.child(name) else {
        return not_a_name(name);
    };
    let Some(link) = destination.child(new_name) else {
        return not_a_name(new_name);
    };
    if let Err(error) = fs::symlink_metadata(item.as_path()) {
        return failure_from(&error, "link to", &item);
    }
    let leads_to = match target {
        SymlinkTarget::Full => item.as_path().to_path_buf(),
        // The system reads `..` from where the link really is, so both directories are taken
        // as they really are, with every link on the way to them followed.
        SymlinkTarget::Relative => {
            let of_link = match fs::canonicalize(destination.as_path()) {
                Ok(real) => real,
                Err(error) => return failure_from(&error, "read", destination),
            };
            let of_item = match fs::canonicalize(directory.as_path()) {
                Ok(real) => real,
                Err(error) => return failure_from(&error, "read", directory),
            };
            way_between(&of_link, &of_item).join(name)
        }
    };
    match make_symlink(leads_to, link.as_path()) {
        Ok(()) => Line::Created { path: link },
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let message = format!(
                "there is already an item called {new_name} in {}",
                destination.as_str()
            );
            Line::error(FailureKind::Other, message)
        }
        Err(error) => failure_from(&error, "create", &link),
    }
}

/// The way from the directory `from` to the directory `to`, both absolute and without links:
/// up with `..` to the last directory they share, and down from there. Empty when they are
/// the same.
fn way_between(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let shared = from
        .iter()
        .zip(&to)
        .take_while(|(one, other)| one == other)
        .count();
    let up = from[shared..].iter().map(|_| Component::ParentDir);
    up.chain(to[shared..].iter().copied()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_goes_up_to_what_is_shared_and_down_from_there() {
        for (from, to, way) in [
            ("/a/b", "/a/b", ""),
            ("/a", "/a/b/c", "b/c"),
            ("/a/b/c", "/a", "../.."),
            ("/a/b", "/a/bc/d", "../bc/d"),
            ("/", "/a", "a"),
            ("/a/b", "/", "../.."),
        ] {
            assert_eq!(
                way_between(Path::new(from), Path::new(to)),
                PathBuf::from(way),
                "{from} to {to}"
            );
        }
    }
}
