//! `commander serve`: takes requests, one thread each, and routes them.

pub mod access;
pub mod address;
pub mod archive;
pub mod byte_stream;
pub mod create;
pub mod delete;
pub mod downloads;
pub mod duplicate;
pub mod files_route;
pub mod http;
pub mod http_date;
pub mod open;
pub mod operation;
pub mod options;
pub mod posted_path;
pub mod rename;
pub mod reveal;
pub mod route;
pub mod run_host;
pub mod save;
pub mod static_files;
pub mod stuck;
pub mod symlink;
pub mod transfer;
pub mod upload;

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use crate::path::AbsolutePath;
use crate::protocol::{ComparedBy, FailureKind, Operation, SearchAs, SearchIn, ZoneChange};
use crate::server::access::{judge, Asker, Verdict};
use crate::server::archive::{answer_compress, answer_extract};
use crate::server::create::answer_create;
use crate::server::delete::{answer_assess, answer_trash};
use crate::server::downloads::{answer_downloads, Downloads};
use crate::server::duplicate::answer_duplicate;
use crate::server::files_route::answer_file;
use crate::server::http::{
    answer_with_error, answer_with_error_and_headers, answer_with_line_and_headers,
    answer_with_text, IncomingRequest, Listener, Method,
};
use crate::server::open::{answer_open, answer_openers};
use crate::server::operation::{answer_in_lines, no_thread, Operations};
use crate::server::options::{ListenOn, ServeOptions};
use crate::server::rename::answer_rename;
use crate::server::reveal::answer_reveal;
use crate::server::route::Route;
use crate::server::run_host::{answer_run, answer_run_host, RunFolders};
use crate::server::save::{answer_patch, answer_save};
use crate::server::static_files::StaticFiles;
use crate::server::symlink::answer_symlink;
use crate::server::transfer::{answer_survey, answer_transfer};
use crate::server::upload::answer_upload;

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
    /// The downloads a page follows, with what was sent of each.
    downloads: Downloads,
}

/// Reads the home directory, listens, says where on standard error, and answers each request on
/// a thread of its own. Returns only when it cannot start, or cannot take requests any more; then
/// every worker still running is killed first.
pub fn serve(options: ServeOptions) -> ExitCode {
    let home = match AbsolutePath::home_from_environment() {
        Ok(home) => home,
        Err(refusal) => {
            eprintln!("cannot start: {refusal}");
            return ExitCode::from(1);
        }
    };
    let operations = match Operations::new(options.worker_program.clone()) {
        Ok(operations) => operations,
        Err(error) => {
            eprintln!("cannot start: cannot start the reaper's thread: {error}");
            return ExitCode::from(1);
        }
    };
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
        let operations_to_kill = Arc::clone(&operations);
        let watching = std::thread::Builder::new().spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            if let Some(path) = socket {
                let _ = std::fs::remove_file(path);
            }
            operations_to_kill.kill_all();
            std::process::exit(0);
        });
        if let Err(error) = watching {
            eprintln!("cannot start: cannot start the thread that watches standard input: {error}");
            return ExitCode::from(1);
        }
    }
    end_the_server_on_a_panic(Arc::clone(&operations));
    eprintln!("listening on {}", listener.address());
    let shared = Arc::new(Shared {
        static_files: StaticFiles::new(options.web_directory.clone()),
        options,
        home,
        operations,
        run_folders: Arc::new(RunFolders::new()),
        downloads: Downloads::new(),
    });
    loop {
        match listener.next_request() {
            Ok(request) => answer_on_a_thread(request, &shared),
            Err(error) => {
                eprintln!("cannot take requests: {error}");
                shared.operations.kill_all();
                return ExitCode::from(1);
            }
        }
    }
}

/// Makes a panic anywhere in the server end it, with its workers. A panic is a thread stopping
/// at a failure it was not written for; it can happen in the HTTP library's own threads, for
/// example when it runs out of open files. Without this, a release build (which stops the whole
/// process at a panic) would end without killing its workers, and a test build (which stops only
/// that thread) could live on without the thread that takes requests. The function given here
/// runs on the panicking thread before anything else: it prints the message as usual, kills every
/// worker it can reach, and ends the process with status 1.
fn end_the_server_on_a_panic(operations: Arc<Operations>) {
    // Set by the first panic. A panic on another thread while the first one is being handled
    // waits for the first to end the process, so the work is done once. (A panic inside this
    // function itself is not run through it again: Rust stops the process at once then.)
    static ENDING: AtomicBool = AtomicBool::new(false);
    let print_as_usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        print_as_usual(panic);
        if ENDING.swap(true, Ordering::SeqCst) {
            loop {
                std::thread::park();
            }
        }
        operations.kill_all_in_a_panic();
        std::process::exit(1);
    }));
}

/// Answers `request` on a thread of its own. When the system makes no more threads, the request
/// is answered here, with 503 and one `Busy` line.
fn answer_on_a_thread(request: IncomingRequest, shared: &Arc<Shared>) {
    // The thread is made first and is sent the request after, so a thread that cannot be made
    // leaves the request here to be answered.
    let (sender, receiver) = mpsc::channel::<IncomingRequest>();
    let shared_for_thread = Arc::clone(shared);
    let made = std::thread::Builder::new().spawn(move || {
        if let Ok(request) = receiver.recv() {
            route(request, &shared_for_thread);
        }
    });
    let refused = match made {
        Ok(_) => match sender.send(request) {
            Ok(()) => return,
            Err(returned) => returned.0,
        },
        Err(_) => request,
    };
    answer_with_line_and_headers(refused, 503, &no_thread(), Vec::new());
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
    // What the routes of files are given: the names after `static` or `files`.
    let file_names = Route::names_after_first(below_base);
    match route {
        Route::Page => shared.static_files.answer_page(request, base_path),
        Route::StaticFile => shared.static_files.answer(request, file_names),
        Route::ApiList => api_list(request, shared),
        Route::ApiFile => api_file(request, shared),
        Route::ApiTreemap => api_treemap(request, shared),
        Route::ApiSizes => api_sizes(request, shared),
        Route::ApiCompare => api_compare(request, shared),
        Route::ApiSearch => api_search(request, shared),
        Route::ApiFollow => api_follow(request, shared),
        Route::ApiText => api_text(request, shared),
        Route::ApiSave => answer_save(&shared.operations, request, &shared.home),
        Route::ApiPatch => answer_patch(&shared.operations, request, &shared.home),
        Route::ApiPermissions => api_permissions(request, shared),
        Route::ApiInsight => api_insight(request, shared),
        Route::ApiRun => answer_run(
            &shared.operations,
            &shared.run_folders,
            request,
            &shared.home,
        ),
        Route::ApiReveal => answer_reveal(&shared.operations, request, &shared.home),
        Route::ApiOpeners => answer_openers(&shared.operations, request, &shared.home),
        Route::ApiOpen => answer_open(&shared.operations, request, &shared.home),
        Route::ApiAssess => answer_assess(&shared.operations, request, &shared.home),
        Route::ApiTrash => answer_trash(&shared.operations, request, &shared.home),
        Route::ApiRename => answer_rename(&shared.operations, request, &shared.home),
        Route::ApiDuplicate => answer_duplicate(&shared.operations, request, &shared.home),
        Route::ApiCreate => answer_create(&shared.operations, request, &shared.home),
        Route::ApiSymlink => answer_symlink(&shared.operations, request, &shared.home),
        Route::ApiSurvey => answer_survey(&shared.operations, request, &shared.home),
        Route::ApiTransfer => answer_transfer(&shared.operations, request, &shared.home),
        Route::ApiUpload => answer_upload(
            &shared.operations,
            request,
            &shared.home,
            &shared.options.limits,
        ),
        Route::ApiDownloads => answer_downloads(&shared.downloads, request),
        Route::ApiExtract => answer_extract(&shared.operations, request, &shared.home),
        Route::ApiCompress => answer_compress(&shared.operations, request, &shared.home),
        Route::File => answer_file(
            &shared.operations,
            &shared.downloads,
            request,
            file_names,
            base_path,
            &shared.options.limits,
        ),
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

/// `/api/treemap?path=P&zone=Z`: what the directory takes up on the disk, and when its files
/// were last modified; the path is required, and an empty path is no path. The zone says what
/// the reader's clock is ahead of UTC (`zone_changes`); without one the days are those of UTC.
fn api_treemap(request: IncomingRequest, shared: &Shared) {
    let Some(text) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    let Some(zone) = zone_changes(&request.query_value("zone").unwrap_or_default()) else {
        return bad_request(
            request,
            "zone must be moments with minutes, as 0:60,922582800:120",
        );
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(directory) => run(request, shared, Operation::Measure { directory, zone }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// The changes of a clock as a request has them: `FROM:MINUTES` with commas between them, where
/// FROM is in seconds since 1970 and MINUTES is what the clock is ahead of UTC from then on.
/// `None` when the text is anything else; an empty text has no changes.
fn zone_changes(text: &str) -> Option<Vec<ZoneChange>> {
    text.split(',')
        .filter(|_| !text.is_empty())
        .map(|change| {
            let (from, minutes) = change.split_once(':')?;
            Some(ZoneChange {
                from: from.parse().ok()?,
                minutes_ahead: minutes.parse().ok()?,
            })
        })
        .collect()
}

/// `/api/sizes?path=P`: what each item of the directory takes up on the disk; the path is
/// required, and an empty path is no path.
fn api_sizes(request: IncomingRequest, shared: &Shared) {
    let Some(text) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(directory) => run(request, shared, Operation::Sizes { directory }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/compare?left=P&right=P&by=HOW`: how two directories differ, by the size and the date
/// of the files (`by=date`) or by what is in them (`by=contents`). All three are required, and
/// an empty path is none.
fn api_compare(request: IncomingRequest, shared: &Shared) {
    let path = |name| request.query_value(name).filter(|text| !text.is_empty());
    let (Some(left), Some(right)) = (path("left"), path("right")) else {
        return bad_request(request, "a left and a right path are required");
    };
    let by = match request.query_value("by").as_deref() {
        Some("date") => ComparedBy::Date,
        Some("contents") => ComparedBy::Contents,
        _ => return bad_request(request, "by must be date or contents"),
    };
    let left = AbsolutePath::from_request(&left, &shared.home);
    let right = AbsolutePath::from_request(&right, &shared.home);
    match (left, right) {
        (Ok(left), Ok(right)) => run(request, shared, Operation::Compare { left, right, by }),
        (Err(refusal), _) | (_, Err(refusal)) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/search?path=P&text=T&in=WHERE&as=HOW`: the items below the directory whose name has
/// the text (`in=names`), or the lines of the files there that have it (`in=content`). The
/// text is taken as it stands (`as=exact`) or as a regular expression (`as=regex`). All four
/// are required, and an empty path or an empty text is none.
fn api_search(request: IncomingRequest, shared: &Shared) {
    let Some(path) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    let Some(text) = request.query_value("text").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a text to search for is required");
    };
    let looks_in = match request.query_value("in").as_deref() {
        Some("names") => SearchIn::Names,
        Some("content") => SearchIn::Content,
        _ => return bad_request(request, "in must be names or content"),
    };
    let reads_as = match request.query_value("as").as_deref() {
        Some("exact") => SearchAs::Exact,
        Some("regex") => SearchAs::Regex,
        _ => return bad_request(request, "as must be exact or regex"),
    };
    match AbsolutePath::from_request(&path, &shared.home) {
        Ok(directory) => {
            let operation = Operation::Search {
                directory,
                text,
                looks_in,
                reads_as,
            };
            run(request, shared, operation);
        }
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/follow?path=P`: the end of the file, and then what is added to it, in lines that keep
/// coming until the request is closed; the path is required, and an empty path is no path.
fn api_follow(request: IncomingRequest, shared: &Shared) {
    let Some(text) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(file) => run(request, shared, Operation::Follow { file }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/text?path=P`: the whole file as text, to be edited, with the version it is; the path
/// is required, and an empty path is no path.
fn api_text(request: IncomingRequest, shared: &Shared) {
    let Some(text) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(file) => run(request, shared, Operation::ReadText { file }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/permissions?path=P`: who may do what with the item, and who owns it; the path is
/// required, and an empty path is no path.
fn api_permissions(request: IncomingRequest, shared: &Shared) {
    let Some(text) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(path) => run(request, shared, Operation::Permissions { path }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// `/api/insight?path=P`: what reading the file through tells about it, after lines that say
/// how far the reading is; the path is required, and an empty path is no path.
fn api_insight(request: IncomingRequest, shared: &Shared) {
    let Some(text) = request.query_value("path").filter(|text| !text.is_empty()) else {
        return bad_request(request, "a path is required");
    };
    match AbsolutePath::from_request(&text, &shared.home) {
        Ok(file) => run(request, shared, Operation::Insight { file }),
        Err(refusal) => bad_request(request, &refusal.to_string()),
    }
}

/// Answers the request with the operation's lines, unchanged.
fn run(request: IncomingRequest, shared: &Shared, operation: Operation) {
    answer_in_lines(&shared.operations, operation, request, None);
}

/// Answers 400 with one `Error` line.
fn bad_request(request: IncomingRequest, message: &str) {
    answer_with_error(request, 400, FailureKind::Other, message);
}

/// Answers 404.
fn not_found(request: IncomingRequest) {
    answer_with_text(request, 404, "text/plain; charset=utf-8", "Not found.\n");
}
