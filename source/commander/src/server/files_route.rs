//! `/files/<absolute path>`: a file's bytes for the inspector, which shows images, plays sound
//! and video, and shows an HTML file with its scripts off; and, with `?download`, for the
//! browser to save as a file of its own. A download with a token (`?download=<token>`) is
//! followed: what is sent of it is counted under the token, for the page to ask about.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Operation};
use crate::server::address::percent_encode;
use crate::server::byte_stream::{answer_with_bytes, requested_range, BytesAnswer, ErrorAnswers};
use crate::server::downloads::{is_token, Downloads};
use crate::server::http::{answer_with_error_and_headers, IncomingRequest, Method};
use crate::server::operation::Operations;
use crate::server::options::Limits;

/// What the browser may do with a page shown from here: nothing runs, and nothing loads but
/// files of this route, so showing a page from anyone's repository reaches nothing outside.
/// `allow-same-origin` gives a page without scripts no power; it lets the inspector handle its
/// keys and clicks.
pub fn content_security_policy(scheme: &str, host: &str, base_path: &str) -> String {
    let files = format!("{scheme}://{host}{base_path}/files/");
    format!(
        "sandbox allow-same-origin; default-src 'none'; base-uri 'none'; \
         style-src 'unsafe-inline' {files}; img-src data: {files}; \
         font-src data: {files}; media-src data: {files}"
    )
}

/// What tells the browser to save an answer as a file called `name` instead of showing it.
/// The name is given in the form that takes every character (RFC 6266, `filename*`), so no
/// name needs quoting.
pub fn saved_as(name: &str) -> String {
    format!("attachment; filename*=UTF-8''{}", percent_encode(name))
}

/// Answers a request for a file: `names_after_files` joined with `/` below the root is its
/// path, `?page` (with or without a value) makes its type `text/html` whatever its name,
/// `?download` has the browser save it under its name instead of showing it, and `Range`
/// asks for a part. Every answer, errors included, says what a browser may do with it. A GET
/// with `?download=<token>` is also followed in `downloads` under that token, from here on:
/// a request that is refused before a byte is sent is a download that broke.
pub fn answer_file(
    operations: &Arc<Operations>,
    downloads: &Downloads,
    request: IncomingRequest,
    names_after_files: &[String],
    base_path: &str,
    limits: &Limits,
) {
    let scheme = if request.header("x-forwarded-proto") == Some("https") {
        "https"
    } else {
        "http"
    };
    let Some(host) = request.host_with_port() else {
        return answer_with_error_and_headers(
            request,
            400,
            FailureKind::Other,
            "the Host header is not a name and a port",
            Vec::new(),
        );
    };
    let mut headers = vec![
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Cache-Control", "no-store".to_string()),
        (
            "Content-Security-Policy",
            content_security_policy(scheme, &host, base_path),
        ),
    ];
    if request.has_query_name("download") {
        if let Some(name) = names_after_files.last() {
            headers.push(("Content-Disposition", saved_as(name)));
        }
    }
    let followed = request
        .query_value("download")
        .filter(|token| request.method() == Method::Get && is_token(token))
        .map(|token| downloads.follow(&token));
    let range = requested_range(request.header("range"));
    let content_type = request.has_query_name("page").then_some("text/html");
    let text = format!("/{}", names_after_files.join("/"));
    match AbsolutePath::try_from(text) {
        Ok(file) => answer_with_bytes(
            operations,
            Operation::SendFile { file, range },
            request,
            BytesAnswer {
                content_type,
                headers,
                errors: ErrorAnswers::ByKind,
                followed,
            },
            limits,
        ),
        Err(refusal) => {
            let why = refusal.to_string();
            if let Some(followed) = followed {
                followed.broke(&why);
            }
            answer_with_error_and_headers(request, 400, FailureKind::Other, &why, headers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_is_saved_under_the_files_name_whatever_is_in_it() {
        assert_eq!(
            saved_as("notes.txt"),
            "attachment; filename*=UTF-8''notes.txt"
        );
        assert_eq!(
            saved_as("my \"best\" r\u{e9}sum\u{e9}.pdf"),
            "attachment; filename*=UTF-8''my%20%22best%22%20r%C3%A9sum%C3%A9.pdf"
        );
    }

    #[test]
    fn the_policy_names_only_the_files_route() {
        let policy = content_security_policy("http", "localhost:5000", "/commander");
        assert!(
            policy.starts_with("sandbox allow-same-origin; default-src 'none'; base-uri 'none'; ")
        );
        assert!(!policy.contains("allow-scripts") && !policy.contains("script-src"));
        assert_eq!(
            policy.matches("http").count(),
            policy
                .matches("http://localhost:5000/commander/files/")
                .count()
        );
    }
}
