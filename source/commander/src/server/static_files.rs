//! The page and the files of `web/` it loads: built into the program, or read from a
//! directory for work on the page without rebuilding.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::content_type::content_type;
use crate::server::http::{answer_with_text, AnswerHead, BodyLength, IncomingRequest};

/// The files of `web/` built into the program, by their path below `web/`.
const EMBEDDED: &[(&str, &[u8])] = &[
    ("index.html", include_bytes!("../../web/index.html")),
    ("commander.css", include_bytes!("../../web/commander.css")),
    ("commander.js", include_bytes!("../../web/commander.js")),
    (
        "commander-treemap.js",
        include_bytes!("../../web/commander-treemap.js"),
    ),
    (
        "commander-charts.js",
        include_bytes!("../../web/commander-charts.js"),
    ),
    (
        "commander-colors.js",
        include_bytes!("../../web/commander-colors.js"),
    ),
    ("languages.json", include_bytes!("../../web/languages.json")),
    (
        "vendor/marked.min.js",
        include_bytes!("../../web/vendor/marked.min.js"),
    ),
    (
        "vendor/purify.min.js",
        include_bytes!("../../web/vendor/purify.min.js"),
    ),
    (
        "vendor/highlight.min.js",
        include_bytes!("../../web/vendor/highlight.min.js"),
    ),
];

/// The one folder of `web/` whose files are served besides those at its top.
const VENDOR_FOLDER: &str = "vendor";

/// The marker in `index.html` that stands for the base path.
const BASE_MARKER: &str = "{{base}}";

/// One file as it is answered.
struct StaticFile {
    content_type: &'static str,
    bytes: Vec<u8>,
    etag: String,
}

/// Where the page's files come from.
pub struct StaticFiles {
    web_directory: Option<PathBuf>,
}

impl StaticFiles {
    /// The files built into the program, or those in `web_directory` when one is given.
    pub fn new(web_directory: Option<PathBuf>) -> StaticFiles {
        StaticFiles { web_directory }
    }

    /// Answers with the file at `names` below `/static/` (`[NAME]` or `["vendor", NAME]`): 200
    /// with an `ETag` and `Cache-Control: no-cache`, 304 when `If-None-Match` names its tag,
    /// 404 when there is no such file.
    pub fn answer<Name: AsRef<str>>(&self, request: IncomingRequest, names: &[Name]) {
        let Some(file) = self.file(names) else {
            answer_with_text(request, 404, "text/plain; charset=utf-8", "Not found.\n");
            return;
        };
        let matches = request.header("if-none-match").is_some_and(|tags| {
            tags.split(',')
                .any(|tag| tag.trim() == file.etag || tag.trim() == "*")
        });
        let headers = vec![
            ("ETag", file.etag.clone()),
            ("Cache-Control", "no-cache".to_string()),
        ];
        if matches {
            let head = AnswerHead {
                status: 304,
                headers,
                length: BodyLength::Nothing,
            };
            if let Ok(body) = request.answer(head) {
                let _ = body.finish();
            }
            return;
        }
        let mut headers = headers;
        headers.insert(0, ("Content-Type", file.content_type.to_string()));
        send(request, 200, headers, &file.bytes);
    }

    /// Answers with `index.html`, its `{{base}}` replaced by `base_path`.
    pub fn answer_page(&self, request: IncomingRequest, base_path: &str) {
        let Some(file) = self.file(&["index.html"]) else {
            answer_with_text(request, 404, "text/plain; charset=utf-8", "Not found.\n");
            return;
        };
        let page = String::from_utf8_lossy(&file.bytes).replace(BASE_MARKER, base_path);
        let headers = vec![
            ("Content-Type", "text/html; charset=utf-8".to_string()),
            ("Cache-Control", "no-cache".to_string()),
        ];
        send(request, 200, headers, page.as_bytes());
    }

    /// The file at `names`: one plain name, or `vendor` and a plain name. A plain name has no
    /// '/', no "..", and is not hidden.
    fn file<Name: AsRef<str>>(&self, names: &[Name]) -> Option<StaticFile> {
        let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        let (folder, name) = match names.as_slice() {
            [name] => (None, *name),
            [VENDOR_FOLDER, name] => (Some(VENDOR_FOLDER), *name),
            _ => return None,
        };
        if !is_plain_name(name) {
            return None;
        }
        let relative = match folder {
            Some(folder) => format!("{folder}/{name}"),
            None => name.to_string(),
        };
        let bytes = match &self.web_directory {
            Some(directory) => read_web_file(&directory.join(&relative))?,
            None => EMBEDDED
                .iter()
                .find(|(embedded, _)| *embedded == relative)
                .map(|(_, bytes)| bytes.to_vec())?,
        };
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        Some(StaticFile {
            content_type: content_type(name),
            etag: format!("\"{:016x}\"", hasher.finish()),
            bytes,
        })
    }
}

/// Whether `name` names a file in its own folder: not empty, no '/', no "..", not hidden.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.contains("..") && !name.starts_with('.')
}

/// Reads a file of the component's own web directory.
fn read_web_file(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

/// Answers with `bytes` as the whole body.
fn send(request: IncomingRequest, status: u16, headers: Vec<(&'static str, String)>, bytes: &[u8]) {
    let head = AnswerHead {
        status,
        headers,
        length: BodyLength::Known(bytes.len() as u64),
    };
    if let Ok(mut body) = request.answer(head) {
        let _ = body.write_bytes(bytes);
        let _ = body.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_file_is_there() {
        let files = StaticFiles::new(None);
        for (name, _) in EMBEDDED {
            let names: Vec<&str> = name.split('/').collect();
            assert!(files.file(&names).is_some(), "{name}");
        }
        assert_eq!(
            files.file(&["commander.js"]).unwrap().content_type,
            "text/javascript"
        );
    }

    #[test]
    fn names_that_leave_the_directory_are_refused() {
        let files = StaticFiles::new(None);
        for name in ["", "../Cargo.toml", "a/b.js", ".hidden", ".."] {
            assert!(files.file(&[name]).is_none(), "{name}");
            assert!(files.file(&["vendor", name]).is_none(), "vendor/{name}");
        }
        assert!(files.file(&["other", "commander.js"]).is_none());
        assert!(files.file(&["vendor", "vendor", "marked.min.js"]).is_none());
        assert!(files.file::<&str>(&[]).is_none());
    }

    #[test]
    fn vendored_files_are_in_their_folder() {
        let files = StaticFiles::new(None);
        assert!(files.file(&["vendor", "marked.min.js"]).is_some());
        assert!(files.file(&["marked.min.js"]).is_none());
        assert_eq!(
            files
                .file(&["vendor", "highlight.min.js"])
                .unwrap()
                .content_type,
            "text/javascript"
        );
    }

    #[test]
    fn the_tag_follows_the_bytes() {
        let files = StaticFiles::new(None);
        let script = files.file(&["commander.js"]).unwrap();
        let treemap = files.file(&["commander-treemap.js"]).unwrap();
        assert_ne!(script.etag, treemap.etag);
        assert_eq!(script.etag, files.file(&["commander.js"]).unwrap().etag);
    }
}
