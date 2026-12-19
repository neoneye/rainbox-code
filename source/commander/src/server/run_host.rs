//! Run mode: a page from the disk runs with its scripts on, at `run-<token>.localhost`, a host
//! name of its own. The browser treats that as another site than the Commander, so the page's
//! scripts cannot reach the Commander's own address; and nothing is served there but the files
//! of the page's folder.

use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};

use crate::locking::lock;
use crate::path::{AbsolutePath, MAX_PATH_BYTES};
use crate::protocol::{FailureKind, Line, Operation};
use crate::server::address::percent_encode;
use crate::server::byte_stream::{answer_with_bytes, requested_range, ErrorAnswers};
use crate::server::http::{
    answer_with_error, answer_with_text_and_headers, IncomingRequest, Method,
};
use crate::server::operation::{answer_in_lines, LineChange, Operations};
use crate::server::options::Limits;

/// The longest body `/api/run` reads.
const MAX_RUN_BODY: usize = 64 * 1024;

/// The host names of a browser on this machine, the only one a page runs for.
const LOOPBACK_NAMES: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// The folders that pages run from, each with its token, until the server ends.
pub struct RunFolders {
    /// Both directions of the one table.
    known: Mutex<KnownFolders>,
}

/// The tokens and their folders, looked up either way.
#[derive(Default)]
struct KnownFolders {
    /// The folder of each token.
    by_token: HashMap<String, AbsolutePath>,
    /// The token of each folder.
    by_folder: HashMap<AbsolutePath, String>,
}

impl RunFolders {
    /// No folders yet.
    pub fn new() -> RunFolders {
        RunFolders {
            known: Mutex::new(KnownFolders::default()),
        }
    }

    /// The folder's token: 32 hex digits from `/dev/urandom` the first time, and the same one
    /// each time after, so what a page stores and the permissions it was given last from one
    /// run to the next. An error when `/dev/urandom` cannot be read; there is no weaker token.
    pub fn token_for(&self, folder: &AbsolutePath) -> std::io::Result<String> {
        if let Some(token) = lock(&self.known).by_folder.get(folder) {
            return Ok(token.clone());
        }
        // Read without the lock held; another thread may have given the folder a token since.
        let token = random_token()?;
        let mut known = lock(&self.known);
        if let Some(existing) = known.by_folder.get(folder) {
            return Ok(existing.clone());
        }
        known.by_token.insert(token.clone(), folder.clone());
        known.by_folder.insert(folder.clone(), token.clone());
        Ok(token)
    }

    /// The folder that `token` was given to, or `None` for a token never given.
    pub fn folder_of(&self, token: &str) -> Option<AbsolutePath> {
        lock(&self.known).by_token.get(token).cloned()
    }
}

impl Default for RunFolders {
    /// No folders yet.
    fn default() -> RunFolders {
        RunFolders::new()
    }
}

/// 16 bytes of `/dev/urandom` as 32 hex digits.
fn random_token() -> std::io::Result<String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// `POST /api/run` with `{"path": P}` as `application/json`: the address where the page at P
/// runs. The page runs only for a browser on this machine; the worker's `ResolvePage` decides whether it may run,
/// and only a folder it gives back gets a token.
pub fn answer_run(
    operations: &Arc<Operations>,
    folders: &Arc<RunFolders>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    let on_this_machine = request
        .host_name()
        .is_some_and(|name| LOOPBACK_NAMES.contains(&name.as_str()));
    if !on_this_machine {
        return answer_with_error(
            request,
            400,
            FailureKind::NotRunnable,
            "a page runs only in a browser on the machine the Commander runs on",
        );
    }
    // A body of type `application/json` cannot be sent from another site without a preflight,
    // which this server never answers; any other type could, so it is no request at all.
    let is_json = request.header("content-type").is_some_and(|value| {
        let media_type = value.split(';').next().unwrap_or_default().trim();
        media_type.eq_ignore_ascii_case("application/json")
    });
    let text = if is_json {
        request
            .read_body(MAX_RUN_BODY)
            .ok()
            .and_then(|body| serde_json::from_slice::<serde_json::Value>(&body).ok())
            .and_then(|value| value.get("path")?.as_str().map(str::to_string))
            .filter(|text| !text.is_empty() && !text.contains('\0'))
    } else {
        None
    };
    let Some(text) = text else {
        return answer_with_error(request, 400, FailureKind::Other, "a path is required");
    };
    let file = match AbsolutePath::from_request(&text, home) {
        Ok(file) => file,
        Err(refusal) => {
            return answer_with_error(request, 400, FailureKind::Other, &refusal.to_string())
        }
    };
    let port = request
        .host_port()
        .map_or_else(String::new, |port| format!(":{port}"));
    let operation = Operation::ResolvePage {
        file,
        home: home.clone(),
    };
    let change = |line: Line| match line {
        Line::Page { folder, name } => match folders.token_for(&folder) {
            Ok(token) => Line::RunAddress {
                url: format!(
                    "http://run-{token}.localhost{port}/{}",
                    percent_encode(&name)
                ),
            },
            Err(error) => Line::error(
                FailureKind::Other,
                format!("cannot make a token for {}: {error}", folder.as_str()),
            ),
        },
        other => other,
    };
    let page_to_address = LineChange {
        line_type: "page",
        change: &change,
    };
    answer_in_lines(operations, operation, request, Some(page_to_address));
}

/// What every answer of the run host carries: the token is in the address, so it is not sent
/// on; nothing is guessed to be another type; nothing is kept.
fn run_host_headers() -> Vec<(&'static str, String)> {
    vec![
        ("Referrer-Policy", "no-referrer".to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Cache-Control", "no-store".to_string()),
    ]
}

/// The path a running page asks for, as names joined by `/`; `None` when the path is not
/// UTF-8, or as `url_path_from_names` refuses it.
fn url_path_of(request: &IncomingRequest) -> Option<String> {
    url_path_from_names(&request.path_names()?)
}

/// The names of a running page's request joined by `/`; `None` when a name is empty (except
/// the last, which is the folder's `index.html`), `.` or `..`, or holds `/` or a zero byte, or
/// when the joined path is longer than `MAX_PATH_BYTES`.
fn url_path_from_names(names: &[String]) -> Option<String> {
    let (last, before) = names.split_last()?;
    let plain = |name: &String| {
        !matches!(name.as_str(), "." | "..") && !name.contains('/') && !name.contains('\0')
    };
    if before.iter().any(|name| name.is_empty() || !plain(name)) || !plain(last) {
        return None;
    }
    let url_path = names.join("/");
    if url_path.len() > MAX_PATH_BYTES {
        return None;
    }
    Some(url_path)
}

/// Answers a request to the run host of `token`: an unknown token is 404, a method other
/// than GET and HEAD is 405, a path that cannot name a file of the folder is 404 at once, and
/// otherwise the file of the folder that the path names, by the worker's `SendRunFile`;
/// whatever it refuses is 404.
pub fn answer_run_host(
    operations: &Arc<Operations>,
    folders: &RunFolders,
    request: IncomingRequest,
    token: &str,
    limits: &Limits,
) {
    let plain_text = "text/plain; charset=utf-8";
    let Some(folder) = folders.folder_of(token) else {
        return answer_with_text_and_headers(
            request,
            404,
            plain_text,
            "This page is no longer running. Run it again from the Commander.\n",
            run_host_headers(),
        );
    };
    if !matches!(request.method(), Method::Get | Method::Head) {
        let mut headers = run_host_headers();
        headers.push(("Allow", "GET, HEAD".to_string()));
        return answer_with_text_and_headers(
            request,
            405,
            plain_text,
            "Only files are served here.\n",
            headers,
        );
    }
    let Some(url_path) = url_path_of(&request) else {
        return answer_with_text_and_headers(
            request,
            404,
            plain_text,
            "Not found.\n",
            run_host_headers(),
        );
    };
    let range = requested_range(request.header("range"));
    answer_with_bytes(
        operations,
        Operation::SendRunFile {
            folder,
            url_path,
            range,
        },
        request,
        None,
        run_host_headers(),
        ErrorAnswers::AllNotFound,
        limits,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of a path given as text.
    fn names(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn a_running_pages_path_is_its_names_joined() {
        assert_eq!(
            url_path_from_names(&names(&["sub", "my page.html"])),
            Some("sub/my page.html".to_string())
        );
        assert_eq!(
            url_path_from_names(&names(&["sub", ""])),
            Some("sub/".to_string())
        );
        for refused in [&["..", "a"][..], &["", "a"], &["a", "."], &["a/b"]] {
            assert_eq!(url_path_from_names(&names(refused)), None, "{refused:?}");
        }
    }

    #[test]
    fn a_running_pages_path_is_at_most_as_long_as_any_path() {
        let longest = "a".repeat(MAX_PATH_BYTES);
        assert_eq!(
            url_path_from_names(&names(&[&longest])),
            Some(longest.clone())
        );
        let longer = "a".repeat(MAX_PATH_BYTES + 1);
        assert_eq!(url_path_from_names(&names(&[&longer])), None);
    }
}
