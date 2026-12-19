//! `commander serve`: takes requests, one thread each, and routes them.

pub mod access;
pub mod byte_stream;
pub mod files_route;
pub mod http;
pub mod operation;
pub mod options;
pub mod route;
pub mod run_host;
pub mod static_files;
pub mod stuck;

use std::process::ExitCode;
use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Operation};
use crate::server::access::{judge, Asker, Verdict};
use crate::server::files_route::answer_file;
use crate::server::http::{
    answer_with_error, answer_with_error_and_headers, answer_with_text, IncomingRequest, Listener,
    Method,
};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::options::{ListenOn, ServeOptions};
use crate::server::route::Route;
use crate::server::run_host::{answer_run, answer_run_host, RunFolders};
use crate::server::static_files::StaticFiles;

/// What every request's thread shares.
struct Shared {
    options: ServeOptions,
    static_files: StaticFiles,
    /// The home directory, read once at the start.
    home: AbsolutePath,
    /// The workers of every request.
    operations: Arc<Operations>,
    /// The folders that pages run from, with their tokens.
    run_folders: Arc<RunFolders>,
}

/// Reads the home directory, listens, says where on standard error, and answers each request on
/// a thread of its own. Returns only when it cannot start, or cannot take requests any more.
pub fn serve(options: ServeOptions) -> ExitCode {
    let home = match AbsolutePath::home_from_environment() {
        Ok(home) => home,
        Err(refusal) => {
            eprintln!("cannot start: {refusal}");
            return ExitCode::from(1);
        }
    };
    let operations = Operations::new(options.worker_program.clone());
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
        let operations = Arc::clone(&operations);
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            if let Some(path) = socket {
                let _ = std::fs::remove_file(path);
            }
            operations.kill_all();
            std::process::exit(0);
        });
    }
    eprintln!("listening on {}", listener.address());
    let shared = Arc::new(Shared {
        static_files: StaticFiles::new(options.web_directory.clone()),
        options,
        home,
        operations,
        run_folders: Arc::new(RunFolders::new()),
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
/// run host's is answered by the run host alone. Then the base path is stripped, the route found, its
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
        Verdict::RunHost { token } => {
            return answer_run_host(
                &shared.operations,
                &shared.run_folders,
                request,
                &token,
                &shared.options.limits,
            );
        }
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
        (Route::StaticFile, [_, names @ ..]) => shared.static_files.answer(request, names),
        (Route::ApiList, _) => api_list(request, shared),
        (Route::ApiFile, _) => api_file(request, shared),
        (Route::ApiTreemap, _) => api_treemap(request, shared),
        (Route::ApiRun, _) => answer_run(
            &shared.operations,
            &shared.run_folders,
            request,
            &shared.home,
        ),
        (Route::File, [_, names @ ..]) => answer_file(
            &shared.operations,
            request,
            names,
            base_path,
            &shared.options.limits,
        ),
        _ => not_yet(request),
    }
}

/// `/api/list?path=P`: the directory's entries; a missing or empty path is home.
fn api_list(request: IncomingRequest, shared: &Shared) {
    let text = match request.query_value("path") {
        Some(text) => text,
        None if request.has_query_name("path") => {
            return bad_request(request, "the path is not UTF-8");
        }
        None => String::new(),
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(directory) => run(request, shared, Operation::List { directory }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/file?path=P&offset=N`: up to `MAX_PART` bytes of the file from `offset`; both are
/// required, and an empty path is no path.
fn api_file(request: IncomingRequest, shared: &Shared) {
    let offset = request
        .query_value("offset")
        .filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse::<u64>().ok());
    let path = request.query_value("path").filter(|text| !text.is_empty());
    let (Some(text), Some(offset)) = (path, offset) else {
        return bad_request(request, "a path and an offset of 0 or more are required");
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(file) => run(request, shared, Operation::ReadPart { file, offset }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/treemap?path=P`: what the directory takes up on the disk; the path is required, and an
/// empty path is no path.
fn api_treemap(request: IncomingRequest, shared: &Shared) {
    let Some(text) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(directory) => run(request, shared, Operation::Measure { directory }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// Answers the request with the operation's lines, unchanged.
fn run(request: IncomingRequest, shared: &Shared, operation: Operation) {
    answer_in_lines(&shared.operations, operation, request, &|line| line);
}

/// Answers 400 with one `Error` line.
fn bad_request(request: IncomingRequest, message: &str) {
    answer_with_error(request, 400, FailureKind::Other, message);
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
