//! Which of an item's extended attributes hold data that is out of sight.
//!
//! Beside its content an item can carry more bytes, under names of their own: a resource
//! fork on macOS, a named stream of a Windows disk, an extended attribute anywhere. The
//! system shows macOS a resource fork and a named stream as extended attributes too, so all
//! of them are found among those. No size counts them and no view of the content shows
//! them, which makes them a place to hide something in.
//!
//! Most attributes are harmless notes, and nearly every downloaded file has some, so a
//! warning about each would be a warning about nothing. An attribute is ordinary when its
//! name is one the system or a common program gives, and it is no larger than such notes
//! are. Everything else is unexpected, and a resource fork is always told.
//!
//! Anyone can give an attribute any name, so a small one with an ordinary name proves
//! nothing: the inspector lists every attribute with its size, ordinary or not.

use crate::protocol::{AttributeKind, ExtendedAttribute};

/// The attribute macOS shows a resource fork as.
const RESOURCE_FORK: &str = "com.apple.ResourceFork";

/// The most bytes an ordinary attribute of the system has. The largest common ones are the
/// code signatures of scripts, of nine thousand bytes.
const MOST_OF_THE_SYSTEM: u64 = 16 * 1024;

/// The most bytes an ordinary attribute of another program has.
const MOST_OF_A_PROGRAM: u64 = 1024;

/// How the names of ordinary attributes begin, with the most bytes one has. The names
/// under `user.` on Linux are looked up without that word.
const ORDINARY: [(&str, u64); 13] = [
    ("com.apple.", MOST_OF_THE_SYSTEM),
    // Linux: only the system, or root, can write in these three.
    ("security.", MOST_OF_THE_SYSTEM),
    ("system.", MOST_OF_THE_SYSTEM),
    ("trusted.", MOST_OF_THE_SYSTEM),
    // Where a file was downloaded from, as Linux programs and Windows note it.
    ("xdg.", MOST_OF_A_PROGRAM),
    ("mime_type", MOST_OF_A_PROGRAM),
    ("Zone.Identifier", MOST_OF_A_PROGRAM),
    // The attributes of a Windows file, as Samba keeps them.
    ("DOSATTRIB", MOST_OF_A_PROGRAM),
    ("com.dropbox.", MOST_OF_A_PROGRAM),
    // Where TextMate had the cursor.
    ("com.macromates.", MOST_OF_A_PROGRAM),
    ("org.chromium.", MOST_OF_A_PROGRAM),
    ("org.mozilla.", MOST_OF_A_PROGRAM),
    ("org.freedesktop.", MOST_OF_A_PROGRAM),
];

/// The attribute `name` of `size` bytes, with what it is taken for. A size that is not known
/// does not make an ordinary name unexpected.
pub fn attribute(name: &str, size: Option<u64>) -> ExtendedAttribute {
    let looked_up = name.strip_prefix("user.").unwrap_or(name);
    let is_ordinary = ORDINARY
        .iter()
        .any(|(beginning, most)| looked_up.starts_with(beginning) && size.unwrap_or(0) <= *most);
    let kind = if name == RESOURCE_FORK {
        AttributeKind::ResourceFork
    } else if is_ordinary {
        AttributeKind::Ordinary
    } else {
        AttributeKind::Unexpected
    };
    ExtendedAttribute {
        name: name.to_string(),
        size,
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(name: &str, size: u64) -> AttributeKind {
        attribute(name, Some(size)).kind
    }

    #[test]
    fn a_resource_fork_is_told_whatever_its_size() {
        assert_eq!(kind_of(RESOURCE_FORK, 1), AttributeKind::ResourceFork);
        assert_eq!(kind_of(RESOURCE_FORK, 1 << 20), AttributeKind::ResourceFork);
        assert_eq!(
            attribute(RESOURCE_FORK, None).kind,
            AttributeKind::ResourceFork
        );
    }

    #[test]
    fn the_notes_of_the_system_and_of_common_programs_are_ordinary() {
        for (name, size) in [
            ("com.apple.quarantine", 57),
            ("com.apple.provenance", 11),
            ("com.apple.cs.CodeSignature", 9136),
            ("security.selinux", 37),
            ("user.xdg.origin.url", 80),
            ("Zone.Identifier", 26),
            ("user.com.dropbox.attributes", 83),
        ] {
            assert_eq!(kind_of(name, size), AttributeKind::Ordinary, "{name}");
        }
        assert_eq!(
            attribute("security.selinux", None).kind,
            AttributeKind::Ordinary
        );
    }

    #[test]
    fn an_unknown_name_is_unexpected_and_so_is_an_ordinary_one_that_is_too_large() {
        for (name, size) in [
            ("com.example.note", 5),
            ("payload.exe", 40_000),
            ("user.note", 2),
            // The name in another place than the beginning says nothing.
            ("x.com.apple.quarantine", 57),
            ("com.apple.quarantine", MOST_OF_THE_SYSTEM + 1),
            ("Zone.Identifier", MOST_OF_A_PROGRAM + 1),
        ] {
            assert_eq!(kind_of(name, size), AttributeKind::Unexpected, "{name}");
        }
    }
}
