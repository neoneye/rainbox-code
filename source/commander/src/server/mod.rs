//! `commander serve`: takes requests, one thread each, and routes them.

pub mod access;
pub mod http;
pub mod options;
pub mod route;
pub mod static_files;

use std::process::ExitCode;
use std::sync::Arc;

use crate::protocol::FailureKind;
use crate::server::access::{judge, Asker, Verdict};
use crate::server::http::{
    answer_with_error, answer_with_error_and_headers, answer_with_text, IncomingRequest, Listener,
    Method,
};
use crate::server::options::{ListenOn, ServeOptions};
use crate::server::route::Route;
use crate::server::static_files::StaticFiles;

/// What every request's thread shares.
struct Shared {
    options: ServeOptions,
    static_files: StaticFiles,
}

/// Listens, says where on standard error, and answers each request on a thread of its own.
/// Returns only when it cannot listen or take requests any more.
pub fn serve(options: ServeOptions) -> ExitCode {
    let listener = match Listener::bind(&options.listen_on) {
        Ok(listener) => listener,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(1);
        }
    };
    if options.exit_with_parent {
        let socket = match &options.listen_on {
            ListenOn::Socket(path) => Some(path.clone()),
            ListenOn::Loopback(_) => None,
        };
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            if let Some(path) = socket {
                let _ = std::fs::remove_file(path);
            }
            std::process::exit(0);
        });
    }
    eprintln!("listening on {}", listener.address());
    let shared = Arc::new(Shared {
        static_files: StaticFiles::new(options.web_directory.clone()),
        options,
    });
    loop {
        match listener.next_request() {
            Ok(request) => {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || route(request, &shared));
            }
            Err(error) => {
                eprintln!("cannot take requests: {error}");
                return ExitCode::from(1);
            }
        }
    }
}

/// Answers one request. The gate comes first, for every request: a refused one gets 403, and a
/// run host's is not looked at further. Then the base path is stripped, the route found, its
/// method checked, and the route's answer given.
fn route(request: IncomingRequest, shared: &Shared) {
    let host_name = request.host_name();
    let asker = Asker {
        host_name: host_name.as_deref(),
        sec_fetch_site: request.header("sec-fetch-site"),
        peer_is_loopback: request.peer_is_loopback(),
    };
    match judge(&asker, &shared.options.allowed_hosts) {
        Verdict::Allowed => {}
        Verdict::Refused(message) => {
            return answer_with_error(request, 403, FailureKind::PermissionDenied, message);
        }
        Verdict::RunHost { .. } => return not_yet(request),
    }
    let base_path = shared.options.base_path.as_str();
    let Some(names) = request.path_names() else {
        return not_found(request);
    };
    let base_names: Vec<&str> = if base_path.is_empty() {
        Vec::new()
    } else {
        base_path[1..].split('/').collect()
    };
    if names.len() < base_names.len()
        || !names
            .iter()
            .zip(&base_names)
            .all(|(name, base)| name == base)
    {
        return not_found(request);
    }
    let below_base = &names[base_names.len()..];
    let Some(route) = Route::find(below_base) else {
        return not_found(request);
    };
    let method = request.method();
    let accepted = match route.method() {
        Method::Post => method == Method::Post,
        _ => matches!(method, Method::Get | Method::Head),
    };
    if !accepted {
        let allow = if route.method() == Method::Post {
            "POST"
        } else {
            "GET, HEAD"
        };
        return answer_with_error_and_headers(
            request,
            405,
            FailureKind::Other,
            &format!("this address takes {allow}"),
            vec![("Allow", allow.to_string())],
        );
    }
    match (route, below_base) {
        (Route::Page, _) => shared.static_files.answer_page(request, base_path),
        (Route::StaticFile, [_, name]) => shared.static_files.answer(request, name),
        _ => not_yet(request),
    }
}

/// Answers 501 for what a later part of the server answers.
fn not_yet(request: IncomingRequest) {
    answer_with_text(
        request,
        501,
        "text/plain; charset=utf-8",
        "This is not implemented yet.\n",
    );
}

/// Answers 404.
fn not_found(request: IncomingRequest) {
    answer_with_text(request, 404, "text/plain; charset=utf-8", "Not found.\n");
}
