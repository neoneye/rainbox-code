//! What a file is, by the bytes it begins with: most kinds of file start with a few bytes of
//! their own, whatever the file is called.

use crate::protocol::ContentKind;

/// How many bytes from the start of a file are looked at. A tar archive has its mark after
/// 257 bytes, further in than any other kind here.
pub const HEAD: usize = 512;

/// The bytes a kind of file begins with.
struct Signature {
    /// Where in the file the bytes stand.
    at: usize,
    bytes: &'static [u8],
    /// The kind, in words that follow "It begins like".
    what: &'static str,
    /// What the names of such files usually end in; empty when they are named any way.
    endings: &'static [&'static str],
    /// Whether text may begin with these bytes by chance: they are two letters. Such a
    /// signature says nothing about a file that is text.
    letters: bool,
}

/// A signature at the very start of a file.
const fn begins(
    bytes: &'static [u8],
    what: &'static str,
    endings: &'static [&'static str],
) -> Signature {
    Signature {
        at: 0,
        bytes,
        what,
        endings,
        letters: false,
    }
}

/// A signature of two letters at the very start of a file.
const fn letters(
    bytes: &'static [u8],
    what: &'static str,
    endings: &'static [&'static str],
) -> Signature {
    Signature {
        at: 0,
        bytes,
        what,
        endings,
        letters: true,
    }
}

/// The endings of the many kinds of file that are a zip archive inside.
const ZIP_ENDINGS: &[&str] = &[
    "zip", "docx", "xlsx", "pptx", "odt", "ods", "odp", "jar", "war", "ear", "aar", "apk", "ipa",
    "epub", "whl", "xpi", "vsix", "nupkg", "kmz", "cbz", "usdz", "key", "numbers", "pages",
    "sketch", "3mf",
];
const ZIP: &str = "a zip archive, which many kinds of document are inside";
const MACH_O: &str = "a Mach-O program or library";
const MP3: &str = "MP3 sound";
const TIFF: &str = "a TIFF image, or a camera's raw image built on one";
const TIFF_ENDINGS: &[&str] = &[
    "tif", "tiff", "dng", "nef", "cr2", "arw", "orf", "rw2", "pef", "srw",
];

/// The signatures that are looked for, a longer one before a shorter one it begins with.
const SIGNATURES: &[Signature] = &[
    // Images.
    begins(b"\x89PNG\r\n\x1a\n", "a PNG image", &["png", "apng"]),
    begins(
        b"\xff\xd8\xff",
        "a JPEG image",
        &["jpg", "jpeg", "jpe", "jfif"],
    ),
    begins(b"GIF87a", "a GIF image", &["gif"]),
    begins(b"GIF89a", "a GIF image", &["gif"]),
    begins(b"II*\x00", TIFF, TIFF_ENDINGS),
    begins(b"MM\x00*", TIFF, TIFF_ENDINGS),
    begins(b"8BPS", "a Photoshop image", &["psd", "psb"]),
    begins(b"\x00\x00\x01\x00", "a Windows icon", &["ico"]),
    letters(b"BM", "a BMP image", &["bmp", "dib"]),
    // Documents.
    begins(b"%PDF-", "a PDF document", &["pdf", "ai"]),
    begins(b"%!PS", "a PostScript document", &["ps", "eps", "ai"]),
    begins(b"{\\rtf", "a Rich Text document", &["rtf"]),
    begins(
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
        "an older Microsoft Office document, or another file in the same container",
        &["doc", "xls", "ppt", "msi", "msg", "vsd", "pub", "db"],
    ),
    begins(b"<?xml", "XML", &[]),
    begins(b"bplist00", "a property list in its binary form", &[]),
    begins(
        b"-----BEGIN ",
        "a key, a certificate or a message in PEM armor",
        &[],
    ),
    begins(b"#!", "a script that names the program to run it", &[]),
    // Archives and compressed files.
    begins(b"PK\x03\x04", ZIP, ZIP_ENDINGS),
    begins(b"PK\x05\x06", ZIP, ZIP_ENDINGS),
    begins(b"PK\x07\x08", ZIP, ZIP_ENDINGS),
    begins(
        b"\x1f\x8b",
        "a gzip file",
        &["gz", "tgz", "taz", "gzip", "svgz", "emz"],
    ),
    begins(b"BZh", "a bzip2 file", &["bz2", "bz", "tbz", "tbz2"]),
    begins(b"\xfd7zXZ\x00", "an xz file", &["xz", "txz"]),
    begins(
        b"\x28\xb5\x2f\xfd",
        "a Zstandard file",
        &["zst", "zstd", "tzst"],
    ),
    begins(b"\x04\x22\x4d\x18", "an LZ4 file", &["lz4"]),
    begins(b"7z\xbc\xaf\x27\x1c", "a 7-Zip archive", &["7z"]),
    begins(b"Rar!\x1a\x07", "a RAR archive", &["rar"]),
    begins(b"!<arch>\n", "an ar archive", &["a", "ar", "deb", "lib"]),
    begins(b"MSCF", "a Windows cabinet archive", &["cab"]),
    Signature {
        at: 257,
        bytes: b"ustar",
        what: "a tar archive",
        endings: &["tar"],
        letters: false,
    },
    // Programs.
    begins(b"\x7fELF", "an ELF program or library", &[]),
    begins(b"\xfe\xed\xfa\xce", MACH_O, &[]),
    begins(b"\xfe\xed\xfa\xcf", MACH_O, &[]),
    begins(b"\xce\xfa\xed\xfe", MACH_O, &[]),
    begins(b"\xcf\xfa\xed\xfe", MACH_O, &[]),
    begins(
        b"\xca\xfe\xba\xbe",
        "a Mach-O program for several processors, or a Java class",
        &[],
    ),
    begins(b"\x00asm", "a WebAssembly module", &["wasm"]),
    letters(
        b"MZ",
        "a Windows program or library",
        &[
            "exe", "dll", "sys", "scr", "efi", "ocx", "cpl", "drv", "mui",
        ],
    ),
    // Sound and video.
    begins(
        b"OggS",
        "an Ogg file of sound or video",
        &["ogg", "oga", "ogv", "opus", "spx", "ogx"],
    ),
    begins(b"fLaC", "FLAC sound", &["flac"]),
    begins(b"ID3", MP3, &["mp3"]),
    begins(b"\xff\xfb", MP3, &["mp3"]),
    begins(b"\xff\xf3", MP3, &["mp3"]),
    begins(b"\xff\xf2", MP3, &["mp3"]),
    begins(
        b"\x1a\x45\xdf\xa3",
        "a Matroska or WebM file of video or sound",
        &["mkv", "mka", "mks", "webm"],
    ),
    begins(b"MThd", "a MIDI file", &["mid", "midi"]),
    // Fonts.
    begins(b"OTTO", "an OpenType font", &["otf"]),
    begins(b"\x00\x01\x00\x00", "a TrueType font", &["ttf"]),
    begins(b"ttcf", "a collection of fonts", &["ttc", "otc"]),
    begins(b"wOFF", "a web font", &["woff"]),
    begins(b"wOF2", "a web font", &["woff2"]),
    // Data.
    begins(b"SQLite format 3\x00", "an SQLite database", &[]),
    begins(
        b"\x89HDF\r\n\x1a\n",
        "an HDF5 file of data",
        &["h5", "hdf5", "hdf", "he5", "nc"],
    ),
    begins(b"\x93NUMPY", "a NumPy array", &["npy"]),
    begins(b"PAR1", "a Parquet file of data", &["parquet"]),
];

/// A kind and what the names of its files usually end in.
type Kind = (&'static str, &'static [&'static str]);

/// The four bytes at `at`, when the head is that long.
fn four_at(head: &[u8], at: usize) -> Option<&[u8]> {
    head.get(at..at + 4)
}

/// The kinds that share their first bytes and say what they are a little further in: the
/// containers RIFF and IFF, and the files of the MPEG-4 family.
fn kind_inside_a_container(head: &[u8]) -> Option<Kind> {
    let first = four_at(head, 0)?;
    let third = four_at(head, 8)?;
    if first == b"RIFF" {
        return Some(match third {
            b"WEBP" => ("a WebP image", &["webp"]),
            b"WAVE" => ("WAVE sound", &["wav", "wave"]),
            b"AVI " => ("an AVI video", &["avi"]),
            _ => ("a RIFF container", &[]),
        });
    }
    if first == b"FORM" && (third == b"AIFF" || third == b"AIFC") {
        return Some(("AIFF sound", &["aif", "aiff", "aifc"]));
    }
    if four_at(head, 4)? == b"ftyp" {
        return Some(match third {
            b"heic" | b"heix" | b"hevc" | b"heim" | b"heis" | b"mif1" | b"msf1" => {
                ("a HEIF image", &["heic", "heif"])
            }
            b"avif" | b"avis" => ("an AVIF image", &["avif"]),
            b"qt  " => ("a QuickTime movie", &["mov", "qt"]),
            b"M4A " | b"M4B " => ("MPEG-4 sound", &["m4a", "m4b"]),
            b"crx " => ("a Canon raw image", &["cr3"]),
            _ => (
                "an MPEG-4 file of video or sound",
                &["mp4", "m4v", "m4a", "m4b", "mov", "3gp", "3g2", "f4v"],
            ),
        });
    }
    None
}

/// The kind of file that begins with `head`, when it is one of those known here. `is_text`
/// says that the whole file reads as text.
fn kind_of(head: &[u8], is_text: bool) -> Option<Kind> {
    if let Some(kind) = kind_inside_a_container(head) {
        return Some(kind);
    }
    SIGNATURES
        .iter()
        .filter(|signature| !(signature.letters && is_text))
        .find(|signature| {
            head.get(signature.at..signature.at + signature.bytes.len()) == Some(signature.bytes)
        })
        .map(|signature| (signature.what, signature.endings))
}

/// What the name ends in after its last dot, in lower case; `None` for a name without a dot,
/// and for one whose only dot is its first character, as that of a hidden file.
fn ending_of(name: &str) -> Option<String> {
    let (before, after) = name.rsplit_once('.')?;
    if before.is_empty() || after.is_empty() {
        return None;
    }
    Some(after.to_lowercase())
}

/// What the file called `name` is by the bytes it begins with, and whether its name ends as
/// the names of such files usually do. `None` when it begins like nothing known here.
pub fn content_kind(head: &[u8], is_text: bool, name: &str) -> Option<ContentKind> {
    let (what, endings) = kind_of(head, is_text)?;
    let name_fits = if endings.is_empty() {
        None
    } else {
        let ending = ending_of(name);
        Some(ending.is_some_and(|ending| endings.contains(&ending.as_str())))
    };
    Some(ContentKind {
        what: what.to_string(),
        usual_endings: endings.iter().map(|ending| ending.to_string()).collect(),
        name_fits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `content_kind` says of bytes that are no text, and whether the name fits.
    fn told(head: &[u8], name: &str) -> Option<(String, Option<bool>)> {
        content_kind(head, false, name).map(|kind| (kind.what, kind.name_fits))
    }

    #[test]
    fn a_file_is_known_by_its_first_bytes_whatever_it_is_called() {
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
        assert_eq!(
            told(png, "photo.png"),
            Some(("a PNG image".into(), Some(true)))
        );
        assert_eq!(
            told(png, "photo.PNG"),
            Some(("a PNG image".into(), Some(true)))
        );
        // A name that says something else, and a name that says nothing.
        assert_eq!(
            told(png, "photo.jpg"),
            Some(("a PNG image".into(), Some(false)))
        );
        assert_eq!(
            told(png, "photo"),
            Some(("a PNG image".into(), Some(false)))
        );
        assert_eq!(told(b"hello, world", "hello.txt"), None);
        assert_eq!(told(b"", "empty"), None);
    }

    #[test]
    fn a_kind_whose_files_are_named_any_way_is_not_held_against_the_name() {
        assert_eq!(
            told(b"\x7fELF\x02\x01\x01", "commander"),
            Some(("an ELF program or library".into(), None))
        );
        assert_eq!(
            told(b"#!/bin/sh\n", "run"),
            Some(("a script that names the program to run it".into(), None))
        );
    }

    #[test]
    fn what_is_in_a_container_is_read_a_little_further_in() {
        assert_eq!(
            told(b"RIFF\x24\x00\x00\x00WAVEfmt ", "tone.wav"),
            Some(("WAVE sound".into(), Some(true)))
        );
        assert_eq!(
            told(b"RIFF\x24\x00\x00\x00WEBPVP8 ", "tone.wav"),
            Some(("a WebP image".into(), Some(false)))
        );
        assert_eq!(
            told(b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00", "photo.heic"),
            Some(("a HEIF image".into(), Some(true)))
        );
        assert_eq!(
            told(b"\x00\x00\x00\x18ftypisom\x00\x00\x00\x00", "film.mp4"),
            Some(("an MPEG-4 file of video or sound".into(), Some(true)))
        );
        // A tar archive says so after 257 bytes.
        let mut tar = vec![0u8; 512];
        tar[257..262].copy_from_slice(b"ustar");
        assert_eq!(
            told(&tar, "things.tar"),
            Some(("a tar archive".into(), Some(true)))
        );
    }

    #[test]
    fn two_letters_say_nothing_about_a_text() {
        let note = b"BMW was founded in 1916.\n";
        assert_eq!(content_kind(note, true, "note.txt"), None);
        assert_eq!(
            told(note, "note.txt"),
            Some(("a BMP image".into(), Some(false)))
        );
    }

    #[test]
    fn the_ending_of_a_name_is_what_follows_its_last_dot() {
        assert_eq!(ending_of("a.tar.GZ"), Some("gz".into()));
        assert_eq!(ending_of("Makefile"), None);
        assert_eq!(ending_of(".bashrc"), None);
        assert_eq!(ending_of("odd."), None);
    }
}
