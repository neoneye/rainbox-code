//! `commander serve`: takes requests, one thread each, and routes them.

pub mod http;
pub mod options;
pub mod static_files;

use std::process::ExitCode;
use std::sync::Arc;

use crate::server::http::{answer_with_text, IncomingRequest, Listener, Method};
use crate::server::options::{ListenOn, ServeOptions};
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

/// Answers one request: the page at the base path's `/`, its files under `/static/`, and 404
/// for anything else.
fn route(request: IncomingRequest, shared: &Shared) {
    let base_path = shared.options.base_path.as_str();
    let Some(names) = request.path_names() else {
        return not_found(request);
    };
    let base_names: Vec<&str> = if base_path.is_empty() {
        Vec::new()
    } else {
        base_path[1..].split('/').collect()
    };
    if names.len() <= base_names.len()
        || !names
            .iter()
            .zip(&base_names)
            .all(|(name, base)| name == base)
    {
        return not_found(request);
    }
    let rest: Vec<&str> = names[base_names.len()..]
        .iter()
        .map(String::as_str)
        .collect();
    if !matches!(request.method(), Method::Get | Method::Head) {
        return not_found(request);
    }
    match rest.as_slice() {
        [""] => shared.static_files.answer_page(request, base_path),
        ["static", name] => shared.static_files.answer(request, name),
        _ => not_found(request),
    }
}

/// Answers 404.
fn not_found(request: IncomingRequest) {
    answer_with_text(request, 404, "text/plain; charset=utf-8", "Not found.\n");
}
