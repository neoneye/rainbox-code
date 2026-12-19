//! The page and the files of `web/` it loads: built into the program, or read from a
//! directory for work on the page without rebuilding.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::content_type::content_type;
use crate::server::http::{answer_with_text, AnswerHead, BodyLength, IncomingRequest};

/// The files of `web/` built into the program, by name.
const EMBEDDED: &[(&str, &[u8])] = &[
    ("index.html", include_bytes!("../../web/index.html")),
    ("commander.js", include_bytes!("../../web/commander.js")),
    (
        "commander-treemap.js",
        include_bytes!("../../web/commander-treemap.js"),
    ),
];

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

    /// Answers with the file `name`: 200 with an `ETag` and `Cache-Control: no-cache`, 304 when
    /// `If-None-Match` names its tag, 404 when there is no such file.
    pub fn answer(&self, request: IncomingRequest, name: &str) {
        let Some(file) = self.file(name) else {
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
        let Some(file) = self.file("index.html") else {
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

    /// The file `name`, which must be a plain name: no '/', no "..", nothing hidden.
    fn file(&self, name: &str) -> Option<StaticFile> {
        if name.is_empty() || name.contains('/') || name.contains("..") || name.starts_with('.') {
            return None;
        }
        let bytes = match &self.web_directory {
            Some(directory) => read_web_file(&directory.join(name))?,
            None => EMBEDDED
                .iter()
                .find(|(embedded, _)| *embedded == name)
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
            assert!(files.file(name).is_some(), "{name}");
        }
        assert_eq!(
            files.file("commander.js").unwrap().content_type,
            "text/javascript"
        );
    }

    #[test]
    fn names_that_leave_the_directory_are_refused() {
        let files = StaticFiles::new(None);
        for name in ["", "../Cargo.toml", "a/b.js", ".hidden", ".."] {
            assert!(files.file(name).is_none(), "{name}");
        }
    }

    #[test]
    fn the_tag_follows_the_bytes() {
        let files = StaticFiles::new(None);
        let script = files.file("commander.js").unwrap();
        let treemap = files.file("commander-treemap.js").unwrap();
        assert_ne!(script.etag, treemap.etag);
        assert_eq!(script.etag, files.file("commander.js").unwrap().etag);
    }
}
