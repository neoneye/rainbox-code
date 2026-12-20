//! `Create`: a new, empty item in a directory: a directory or a file.
//!
//! The item is made by one call of the system that makes it only when its name is free, so it
//! never takes the place of an item that is there, also not of one that appears in the same
//! moment, and not of a link that leads nowhere. On a disk that does not tell capitals apart,
//! a name that differs from an item's only in its capitals is taken too.

use std::fs;
use std::io::ErrorKind;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line, NewItem};
use crate::worker::failure_from;

/// Makes an empty `kind` called `name` in `directory`: `Created` with where it is, or an
/// `Error` when the name is not one name of an item, when an item has it, or when the system
/// refuses, as it does in a directory that is not there or may not be written to.
pub fn create(directory: &AbsolutePath, name: &str, kind: NewItem) -> Line {
    let Some(path) = directory.child(name) else {
        let message = format!("not a name an item can have: {name:?}");
        return Line::error(FailureKind::Other, message);
    };
    let made = match kind {
        NewItem::Directory => fs::create_dir(path.as_path()),
        NewItem::File => fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path.as_path())
            .map(drop),
    };
    match made {
        Ok(()) => Line::Created { path },
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let message = format!(
                "there is already an item called {name} in {}",
                directory.as_str()
            );
            Line::error(FailureKind::Other, message)
        }
        Err(error) => failure_from(&error, "create", &path),
    }
}
