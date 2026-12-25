//! The server, run for real: the page, its files, and how it listens and ends.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use commander::protocol::{Download, DownloadState, FailureKind, Line};
use common::{
    is_alive, run_serve_to_end, run_serve_to_end_with_home, SocketPlace, TestDirectory, TestServer,
};

#[test]
fn the_page_and_its_files_are_served() {
    let server = TestServer::start();

    let page = server.get("/");
    assert_eq!(page.status, 200);
    assert!(page
        .header("content-type")
        .is_some_and(|value| value.starts_with("text/html")));
    let text = page.text();
    assert!(text.contains(r#"id="commander""#), "{text}");
    assert!(text.contains(r#""/static/commander.js""#), "{text}");

    let script = server.get("/static/commander.js");
    assert_eq!(script.status, 200);
    assert!(script
        .header("content-type")
        .is_some_and(|value| value.starts_with("text/javascript")));
    assert_eq!(script.header("cache-control"), Some("no-cache"));
    assert!(!script.body.is_empty());
    let etag = script.header("etag").expect("an ETag").to_string();
    assert!(etag.starts_with('"') && etag.ends_with('"'), "{etag}");

    let again = server.request(
        "GET",
        "/static/commander.js",
        &[("If-None-Match", &etag)],
        b"",
    );
    assert_eq!(again.status, 304);
    assert!(again.body.is_empty());

    for path in ["/static/missing.js", "/static/../Cargo.toml", "/nowhere"] {
        assert_eq!(server.get(path).status, 404, "{path}");
    }
}

#[test]
fn the_page_has_its_styles_and_libraries() {
    let server = TestServer::start();
    for (path, kind) in [
        ("/static/commander.css", "text/css"),
        ("/static/commander-treemap.js", "text/javascript"),
        ("/static/commander-charts.js", "text/javascript"),
        ("/static/vendor/marked.min.js", "text/javascript"),
        ("/static/vendor/purify.min.js", "text/javascript"),
        ("/static/vendor/highlight.min.js", "text/javascript"),
        ("/static/commander-colors.js", "text/javascript"),
        ("/static/languages.json", "application/json"),
    ] {
        let answer = server.get(path);
        assert_eq!(answer.status, 200, "{path}");
        assert!(
            answer
                .header("content-type")
                .is_some_and(|value| value.starts_with(kind)),
            "{path}"
        );
        assert!(answer.header("etag").is_some(), "{path}");
        assert!(!answer.body.is_empty(), "{path}");
    }
    for path in [
        "/static/vendor/..%2Fcommander.js",
        "/static/vendor/..",
        "/static/vendor/",
        "/static/vendor/.hidden",
        "/static/vendor/missing.js",
        "/static/other/x.js",
        "/static/vendor/a/b.js",
    ] {
        assert_eq!(server.get(path).status, 404, "{path}");
    }
}

#[test]
fn a_base_path_is_where_everything_lives() {
    let server = TestServer::start_with(&["--base-path", "/commander"], &[]);

    let page = server.get("/commander/");
    assert_eq!(page.status, 200);
    assert!(page.text().contains(r#""/commander/static/commander.js""#));

    assert_eq!(server.get("/commander/static/commander.js").status, 200);
    assert_eq!(server.get("/static/commander.js").status, 404);
    assert_eq!(server.get("/").status, 404);
}

#[test]
fn the_server_ends_when_its_parent_closes_standard_input() {
    let mut server = TestServer::start();
    let process_id = server.process_id();
    assert!(is_alive(process_id));

    server.close_standard_input();
    let started = Instant::now();
    while is_alive(process_id) && started.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!is_alive(process_id));
}

#[test]
fn a_socket_file_left_behind_is_replaced() {
    let place = SocketPlace::new("left_behind");
    let first = TestServer::start_with(&["--socket", place.path_text()], &[]);
    first.kill();
    assert!(place.path().exists(), "the killed server leaves its socket");

    let second = TestServer::start_with(&["--socket", place.path_text()], &[]);
    assert_eq!(second.get("/").status, 200);
}

#[test]
fn a_socket_in_use_is_refused() {
    let server = TestServer::start();
    let path = server.socket_path();
    let path = path.to_str().expect("a UTF-8 path");

    let (code, standard_error) = run_serve_to_end(&["--socket", path]);
    assert_ne!(code, Some(0));
    assert!(
        standard_error.contains("is already in use"),
        "{standard_error}"
    );
    assert_eq!(server.get("/").status, 200);
}

#[test]
fn a_port_in_use_is_refused() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("take a port");
    let address = taken.local_addr().expect("the port's address").to_string();

    let (code, standard_error) = run_serve_to_end(&["--listen", &address]);
    assert_eq!(code, Some(1));
    assert!(
        standard_error.starts_with(&format!("cannot listen on {address}: ")),
        "{standard_error}"
    );
    assert_eq!(standard_error.lines().count(), 1, "{standard_error}");
}

#[test]
fn a_home_that_is_missing_or_relative_cannot_start() {
    let place = SocketPlace::new("home-missing");
    for home in [None, Some("relative/home"), Some("")] {
        let (code, standard_error) =
            run_serve_to_end_with_home(&["--socket", place.path_text()], home);
        assert_eq!(code, Some(1), "{home:?}");
        assert!(
            standard_error.starts_with("cannot start: "),
            "{home:?}: {standard_error}"
        );
        assert!(!place.path().exists(), "{home:?}: it listened");
    }
}

#[test]
fn the_socket_is_only_its_owners() {
    let server = TestServer::start();
    let mode = std::fs::metadata(server.socket_path())
        .expect("the socket's metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
}

#[test]
fn listen_takes_only_loopback() {
    let (code, standard_error) = run_serve_to_end(&["--listen", "0.0.0.0:0"]);
    assert_ne!(code, Some(0));
    assert!(
        standard_error.contains("only a loopback address"),
        "{standard_error}"
    );
}

#[test]
fn a_loopback_port_answers() {
    let server = TestServer::start_with(&["--listen", "127.0.0.1:0"], &[]);
    let port = server
        .first_line()
        .strip_prefix("listening on http://127.0.0.1:")
        .and_then(|rest| rest.strip_suffix('/'))
        .and_then(|port| port.parse::<u16>().ok());
    assert!(
        port.is_some_and(|port| port != 0),
        "{}",
        server.first_line()
    );
    assert_eq!(server.get("/").status, 200);
}

#[test]
fn options_are_checked() {
    let place = SocketPlace::new("options");
    let socket = place.path_text();
    for (arguments, named) in [
        (
            vec!["--listen", "127.0.0.1:0", "--socket", socket],
            "--socket",
        ),
        (vec![], "--listen"),
        (vec!["--socket", socket, "--base-path", "x"], "--base-path"),
        (vec!["--socket", socket, "--frobnicate"], "--frobnicate"),
    ] {
        let (code, standard_error) = run_serve_to_end(&arguments);
        assert_ne!(code, Some(0), "{arguments:?}");
        assert!(
            standard_error.contains(named),
            "{arguments:?}: {standard_error}"
        );
    }
}

#[test]
fn every_answer_has_the_client_close_the_connection() {
    // A connection that stays open keeps a thread that another one may be waiting for.
    let server = TestServer::start();
    for (path, status) in [
        ("/", 200),
        ("/static/commander.js", 200),
        ("/static/missing.js", 404),
        ("/api/list?path=/", 200),
    ] {
        let answer = server.request("GET", path, &[("Connection", "keep-alive")], b"");
        assert_eq!(answer.status, status, "{path}");
        assert_eq!(answer.header("connection"), Some("close"), "{path}");
    }
}

#[test]
fn http_1_0_with_keep_alive_gets_a_known_length() {
    use std::io::{BufRead, BufReader, Read, Write};

    let server = TestServer::start();
    let whole = server.get("/static/commander.js");
    let mut stream =
        std::os::unix::net::UnixStream::connect(server.socket_path()).expect("connect");
    stream
        .write_all(
            b"GET /static/commander.js HTTP/1.0\r\nHost: localhost\r\nConnection: keep-alive\r\n\r\n",
        )
        .expect("write the request");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set the read timeout");
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).expect("a status line");
    assert!(status_line.starts_with("HTTP/1.1 200 "), "{status_line}");
    let mut length = None;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).expect("a header line");
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        }
    }
    assert_eq!(length, Some(whole.body.len()));
    let mut body = vec![0; whole.body.len()];
    reader.read_exact(&mut body).expect("the body");
    assert_eq!(body, whole.body);
}

#[test]
fn only_an_allowed_browser_is_answered() {
    let server = TestServer::start();
    let refused = |answer: common::TestAnswer| {
        assert_eq!(answer.status, 403);
        let lines = answer.lines();
        assert_eq!(lines.len(), 1);
        assert!(matches!(lines[0], commander::protocol::Line::Error { .. }));
    };
    refused(server.request("GET", "/api/list?path=/", &[("Host", "evil.example")], b""));
    refused(server.request(
        "GET",
        "/api/list?path=/",
        &[("Sec-Fetch-Site", "cross-site")],
        b"",
    ));
    refused(server.request("GET", "/", &[("Host", "evil.example")], b""));
    refused(server.request(
        "GET",
        "/static/commander.js",
        &[("Sec-Fetch-Site", "same-site")],
        b"",
    ));
    assert_eq!(
        server
            .request("GET", "/", &[("Sec-Fetch-Site", "same-origin")], b"")
            .status,
        200
    );

    let server = TestServer::start_with(&["--allowed-host", "router.example"], &[]);
    let allowed = server.request(
        "GET",
        "/api/list?path=/",
        &[("Host", "router.example")],
        b"",
    );
    assert_ne!(allowed.status, 403);
    assert_eq!(server.get("/api/list?path=/").status, 403);
}

#[test]
fn a_wrong_method_is_refused() {
    let server = TestServer::start();
    let answer = server.request("POST", "/api/list", &[], b"");
    assert_eq!(answer.status, 405);
    assert_eq!(answer.header("allow"), Some("GET, HEAD"));
    assert!(matches!(
        answer.last_line(),
        commander::protocol::Line::Error { .. }
    ));
    for address in [
        "/api/run",
        "/api/reveal",
        "/api/openers",
        "/api/open",
        "/api/assess",
        "/api/trash",
        "/api/rename",
        "/api/duplicate",
        "/api/create",
        "/api/symlink",
        "/api/survey",
        "/api/transfer",
        "/api/upload",
        "/api/extract",
        "/api/compress",
    ] {
        let answer = server.get(address);
        assert_eq!(answer.status, 405, "{address}");
        assert_eq!(answer.header("allow"), Some("POST"), "{address}");
    }
    assert_eq!(server.request("PUT", "/", &[], b"").status, 405);
    assert_eq!(server.request("HEAD", "/", &[], b"").status, 200);
    assert_eq!(server.get("/api/nope").status, 404);
}

#[test]
fn a_web_directory_is_served_and_stays_inside() {
    let directory = common::fresh_directory("web-directory");
    std::fs::write(directory.join("hello.txt"), "hi\n").expect("write a file");
    let server = TestServer::start_with(
        &["--web-directory", directory.to_str().expect("UTF-8 path")],
        &[],
    );
    let answer = server.get("/static/hello.txt");
    assert_eq!(answer.status, 200);
    assert_eq!(answer.text(), "hi\n");
    assert_eq!(server.get("/static/..%2Fx").status, 404);
    std::fs::create_dir(directory.join("vendor")).expect("make the vendor directory");
    std::fs::write(directory.join("vendor").join("library.js"), "1;\n").expect("write a file");
    std::fs::create_dir(directory.join("other")).expect("make another directory");
    std::fs::write(directory.join("other").join("x.js"), "2;\n").expect("write a file");
    let vendored = server.get("/static/vendor/library.js");
    assert_eq!(vendored.status, 200);
    assert_eq!(vendored.text(), "1;\n");
    assert_eq!(server.get("/static/other/x.js").status, 404);
    assert_eq!(server.get("/static/vendor/..%2Fhello.txt").status, 404);
}

/// Percent-encodes everything in `text` but letters, digits and `-._~/`, for a query value.
fn encoded(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// A path's text, for a query value.
fn text_of(path: &Path) -> &str {
    path.to_str().expect("a UTF-8 path")
}

/// Writes a shell script named `name` with `body` after its `#!/bin/sh` line into `directory`,
/// with mode 0755, to stand in for the worker.
fn stand_in_worker(directory: &Path, name: &str, body: &str) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write the stand-in worker");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("make the stand-in worker runnable");
    path
}

/// Waits up to `within` for `condition` to hold; gives whether it did.
fn eventually(within: Duration, condition: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    loop {
        if condition() {
            return true;
        }
        if started.elapsed() > within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The process id a stand-in worker wrote into `file`, waiting up to two seconds for it.
fn process_id_in(file: &Path) -> u32 {
    let read = || {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
    };
    assert!(
        eventually(Duration::from_secs(2), || read().is_some()),
        "the stand-in worker wrote no process id"
    );
    read().expect("a process id")
}

/// The names of a listing's entries.
fn names_in(line: &Line) -> Vec<String> {
    match line {
        Line::Listing { entries, .. } => entries.iter().map(|entry| entry.name.clone()).collect(),
        other => panic!("not a listing: {other:?}"),
    }
}

/// Whether `line` is an `Error` of `kind`.
fn is_error_of(line: &Line, kind: FailureKind) -> bool {
    matches!(line, Line::Error { kind: found, .. } if *found == kind)
}

/// The message of `line`, which must be an `Error` of `kind`.
fn error_text_of(line: &Line, kind: FailureKind) -> String {
    match line {
        Line::Error { kind: found, error } if *found == kind => error.clone(),
        other => panic!("not an error of kind {kind:?}: {other:?}"),
    }
}

/// The process ids of the children of `process_id` (`pgrep -P`).
fn children_of(process_id: u32) -> Vec<u32> {
    let output = std::process::Command::new("pgrep")
        .args(["-P", &process_id.to_string()])
        .output()
        .expect("run pgrep");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

#[test]
fn a_directory_is_listed_over_http() {
    let directory = common::fresh_directory("listed-over-http");
    std::fs::create_dir(directory.join("docs")).expect("make a directory");
    std::fs::write(directory.join("notes.txt"), "hello\n").expect("write a file");
    let server = TestServer::start();

    let answer = server.get(&format!("/api/list?path={}", encoded(text_of(&directory))));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), Some("application/x-ndjson"));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    assert_eq!(names_in(&answer.last_line()), vec!["docs", "notes.txt"]);
}

#[test]
fn the_permissions_of_an_item_are_told_over_http() {
    use std::os::unix::fs::PermissionsExt;
    let directory = common::fresh_directory("permissions-over-http");
    let file = directory.join("my notes.txt");
    std::fs::write(&file, "hello\n").expect("write a file");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).expect("set them");
    let server = TestServer::start();

    let answer = server.get(&format!(
        "/api/permissions?path={}",
        encoded(text_of(&file))
    ));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    match answer.last_line() {
        Line::Permissions { item, target, .. } => {
            assert_eq!(item.mode, 0o640);
            assert!(target.is_none());
        }
        other => panic!("not permissions: {other:?}"),
    }

    // A path is required, and one that is not there is the worker's to say.
    for address in ["/api/permissions", "/api/permissions?path="] {
        let answer = server.get(address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path is required",
            "{address}"
        );
    }
    let missing = directory.join("missing.txt");
    let answer = server.get(&format!(
        "/api/permissions?path={}",
        encoded(text_of(&missing))
    ));
    assert_eq!(answer.status, 200);
    assert!(is_error_of(&answer.last_line(), FailureKind::NotFound));
    // It reads, so it is asked with GET, and only by a browser the server allows.
    let posted = server.request("POST", "/api/permissions", &[], b"");
    assert_eq!(posted.status, 405);
    let address = format!("/api/permissions?path={}", encoded(text_of(&file)));
    let other_site = server.request("GET", &address, &[("Host", "evil.example")], b"");
    assert_eq!(other_site.status, 403);
}

#[test]
fn an_empty_path_is_home() {
    let home = common::fresh_directory("empty-path-home");
    let server = TestServer::start_with(&[], &[("HOME", text_of(&home))]);

    for address in ["/api/list?path=", "/api/list"] {
        match server.get(address).last_line() {
            Line::Listing { path, .. } => assert_eq!(path.as_str(), text_of(&home), "{address}"),
            other => panic!("{address}: not a listing: {other:?}"),
        }
    }
}

#[test]
fn a_file_is_read_over_http() {
    let directory = common::fresh_directory("file-over-http");
    let file = directory.join("notes.txt");
    std::fs::write(&file, "hello\n").expect("write a file");
    let server = TestServer::start();
    let path = encoded(text_of(&file));

    let answer = server.get(&format!("/api/file?path={path}&offset=0"));
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::FilePart {
            size, offset, data, ..
        } => {
            assert_eq!((size, offset), (6, 0));
            assert_eq!(data.as_str(), "aGVsbG8K");
        }
        other => panic!("not a file part: {other:?}"),
    }
    for address in [
        format!("/api/file?path={path}"),
        format!("/api/file?path={path}&offset=-1"),
        format!("/api/file?path={path}&offset=x"),
        "/api/file?offset=0".to_string(),
        "/api/file?path=&offset=0".to_string(),
    ] {
        let answer = server.get(&address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path and an offset of 0 or more are required",
            "{address}"
        );
    }
    let answer = server.get("/api/file?path=relative&offset=0");
    assert_eq!(answer.status, 400);
}

#[test]
fn a_treemap_needs_a_path() {
    let server = TestServer::start();
    for address in ["/api/treemap", "/api/treemap?path="] {
        let answer = server.get(address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path is required",
            "{address}"
        );
    }
    let directory = common::fresh_directory("treemap-path");
    let address = format!("/api/treemap?path={}", encoded(text_of(&directory)));
    assert_eq!(server.get(&address).status, 200);
}

#[test]
fn a_search_needs_a_path_a_text_and_its_two_choices() {
    let server = TestServer::start();
    let directory = common::fresh_directory("search-parameters");
    let path = encoded(text_of(&directory));
    let refused = [
        ("/api/search".to_string(), "a path is required"),
        (
            "/api/search?path=&text=a&in=names&as=exact".to_string(),
            "a path is required",
        ),
        (
            format!("/api/search?path={path}&in=names&as=exact"),
            "a text to search for is required",
        ),
        (
            format!("/api/search?path={path}&text=&in=names&as=exact"),
            "a text to search for is required",
        ),
        (
            format!("/api/search?path={path}&text=a&as=exact"),
            "in must be names or content",
        ),
        (
            format!("/api/search?path={path}&text=a&in=everywhere&as=exact"),
            "in must be names or content",
        ),
        (
            format!("/api/search?path={path}&text=a&in=names"),
            "as must be exact or regex",
        ),
        (
            format!("/api/search?path={path}&text=a&in=names&as=fuzzy"),
            "as must be exact or regex",
        ),
    ];
    for (address, message) in refused {
        let answer = server.get(&address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            message,
            "{address}"
        );
    }
}

#[test]
fn a_directory_is_searched_over_http_with_a_line_for_each_find() {
    let directory = common::fresh_directory("searched-over-http");
    std::fs::create_dir(directory.join("deep")).expect("make a directory");
    std::fs::write(directory.join("a.txt"), "one\nit is here\n").expect("write a file");
    std::fs::write(directory.join("deep/b here.txt"), "and here + there\n").expect("write a file");
    let server = TestServer::start();
    let path = encoded(text_of(&directory));

    // Every find comes through, and the answer ends with what the search went through.
    let answer = server.get(&format!(
        "/api/search?path={path}&text=here&in=content&as=exact"
    ));
    assert_eq!(answer.status, 200);
    let lines = answer.lines();
    let finds: Vec<(String, u64, String)> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Hit {
                path,
                place: Some(place),
                ..
            } => Some((
                path.file_name().unwrap_or_default().to_string(),
                place.line,
                format!("{}|{}|{}", place.before, place.matched, place.after),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        finds,
        [
            ("a.txt".to_string(), 2, "it is |here|".to_string()),
            (
                "b here.txt".to_string(),
                1,
                "and |here| + there".to_string()
            ),
        ]
    );
    assert!(
        matches!(
            lines.last(),
            Some(Line::Searched {
                searched: 2,
                hits: 2,
                cut_short: false,
                ..
            })
        ),
        "{lines:?}"
    );

    // A text with a plus and a space travels through the address as it is, and is read as
    // an expression only when that is asked for.
    let plus = encoded("here + there");
    for (reads_as, hits) in [("exact", 1), ("regex", 0)] {
        let answer = server.get(&format!(
            "/api/search?path={path}&text={plus}&in=content&as={reads_as}"
        ));
        assert!(
            matches!(answer.last_line(), Line::Searched { hits: found, .. } if found == hits),
            "{reads_as}: {:?}",
            answer.last_line()
        );
    }
    let answer = server.get(&format!(
        "/api/search?path={path}&text=here&in=names&as=exact"
    ));
    assert!(matches!(answer.last_line(), Line::Searched { hits: 1, .. }));
}

#[test]
fn a_listing_failure_is_the_last_line() {
    let directory = common::fresh_directory("listing-failure");
    let missing = directory.join("missing");
    let server = TestServer::start();

    let answer = server.get(&format!("/api/list?path={}", encoded(text_of(&missing))));
    assert_eq!(answer.status, 200);
    assert!(is_error_of(&answer.last_line(), FailureKind::NotFound));
}

#[test]
fn odd_names_travel_through_the_address() {
    let directory = common::fresh_directory("odd-names");
    let name = "a b+c%d#e?é.txt";
    std::fs::write(directory.join(name), "odd\n").expect("write a file");
    let server = TestServer::start();

    let listing = server.get(&format!("/api/list?path={}", encoded(text_of(&directory))));
    assert_eq!(names_in(&listing.last_line()), vec![name]);
    let file = directory.join(name);
    let answer = server.get(&format!(
        "/api/file?path={}&offset=0",
        encoded(text_of(&file))
    ));
    match answer.last_line() {
        Line::FilePart { path, size, .. } => {
            assert_eq!(path.as_str(), text_of(&file));
            assert_eq!(size, 4);
        }
        other => panic!("not a file part: {other:?}"),
    }
}

#[test]
fn a_silent_worker_gives_waiting_lines_and_dies_when_the_request_closes() {
    let directory = common::fresh_directory("silent-worker");
    let process_id_file = directory.join("worker.pid");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!("echo $$ > '{}'\nexec sleep 60", text_of(&process_id_file)),
    );
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let mut answer = server.open("/api/list?path=/");
    assert_eq!(answer.status(), 200);
    for _ in 0..2 {
        let line = answer.next_line(Duration::from_secs(5));
        assert!(matches!(line, Some(Line::Waiting { .. })), "{line:?}");
    }
    let process_id = process_id_in(&process_id_file);
    assert!(is_alive(process_id));

    answer.close();
    assert!(
        eventually(Duration::from_secs(5), || !is_alive(process_id)),
        "the worker outlived its request"
    );
}

#[test]
fn another_request_is_answered_while_one_waits() {
    let directory = common::fresh_directory("answered-while-waiting");
    let fixture = directory.join("fixture");
    std::fs::create_dir(&fixture).expect("make the fixture");
    std::fs::write(fixture.join("one.txt"), "1\n").expect("write a file");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!(
            "read -r line\ncase \"$line\" in\n  *'\"/slow\"'*) exec sleep 60 ;;\nesac\nprintf '%s\\n' \"$line\" | exec '{}' worker",
            env!("CARGO_BIN_EXE_commander")
        ),
    );
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let mut slow = server.open("/api/list?path=/slow");
    assert!(matches!(
        slow.next_line(Duration::from_secs(5)),
        Some(Line::Waiting { .. })
    ));
    let started = Instant::now();
    let answer = server.get(&format!("/api/list?path={}", encoded(text_of(&fixture))));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(names_in(&answer.last_line()), vec!["one.txt"]);
    slow.close();
}

#[test]
fn a_worker_that_ends_without_a_result_is_worker_ended() {
    let directory = common::fresh_directory("worker-ended");
    let worker = stand_in_worker(&directory, "worker.sh", "exit 0");
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let answer = server.get("/api/list?path=/");
    assert_eq!(answer.status, 200);
    assert!(is_error_of(&answer.last_line(), FailureKind::WorkerEnded));
}

#[test]
fn the_sixty_fifth_operation_is_busy() {
    let directory = common::fresh_directory("sixty-fifth");
    let worker = stand_in_worker(&directory, "worker.sh", "exec sleep 60");
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let open: Vec<common::OpenAnswer> = (0..64).map(|_| server.open("/api/list?path=/")).collect();
    let started = Instant::now();
    let answer = server.get("/api/list?path=/");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(answer.status, 200);
    assert!(is_error_of(&answer.last_line(), FailureKind::Busy));
    for answer in open {
        answer.close();
    }
}

#[test]
fn the_server_takes_its_workers_with_it() {
    let directory = common::fresh_directory("takes-workers");
    let process_id_file = directory.join("worker.pid");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!("echo $$ > '{}'\nexec sleep 60", text_of(&process_id_file)),
    );
    let mut server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let _answer = server.open("/api/list?path=/");
    let worker_id = process_id_in(&process_id_file);
    let server_id = server.process_id();
    assert!(is_alive(worker_id));
    server.close_standard_input();
    assert!(
        eventually(Duration::from_secs(2), || !is_alive(worker_id)
            && !is_alive(server_id)),
        "the server or its worker is still running"
    );
}

/// Sends a request for a listing of `/` on a new connection to `server` and reads the first
/// bytes of its answer, waiting at most two seconds; gives the connection, still open, or `None`
/// when the server does not answer.
fn held_listing(server: &TestServer) -> Option<std::os::unix::net::UnixStream> {
    use std::io::{Read, Write};

    let mut stream = std::os::unix::net::UnixStream::connect(server.socket_path()).ok()?;
    stream
        .write_all(b"GET /api/list?path=/ HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut buffer = [0; 256];
    match stream.read(&mut buffer) {
        Ok(count) if count > 0 => Some(stream),
        _ => None,
    }
}

#[test]
fn a_server_out_of_open_files_takes_its_workers_with_it() {
    // Each held listing costs the server three open files, so these three limits leave it out
    // of files at a different step each: when it accepts a connection (an error it is given),
    // or when the HTTP library copies one (a panic in the library's thread).
    for open_files in [64, 65, 66] {
        server_out_of_open_files_takes_its_workers_with_it(open_files);
    }
}

/// Starts a server with at most `open_files` open files and a stand-in worker that sleeps,
/// holds listings until the server ends, and checks that it ended and took every worker with it.
fn server_out_of_open_files_takes_its_workers_with_it(open_files: u32) {
    let directory = common::fresh_directory(&format!("out-of-open-files-{open_files}"));
    let worker = stand_in_worker(&directory, "worker.sh", "exec sleep 60");
    let server = TestServer::start_with_open_file_limit(
        open_files,
        &[],
        &[("COMMANDER_WORKER", text_of(&worker))],
    );
    let server_id = server.process_id();

    let mut held = Vec::new();
    let mut worker_ids = std::collections::BTreeSet::new();
    for _ in 0..200 {
        worker_ids.extend(children_of(server_id));
        if !is_alive(server_id) {
            break;
        }
        if let Some(stream) = held_listing(&server) {
            held.push(stream);
        }
    }
    assert!(
        eventually(Duration::from_secs(5), || !is_alive(server_id)),
        "with {open_files} open files the server took {} requests and is still running",
        held.len()
    );
    assert!(!worker_ids.is_empty(), "no worker was started");
    assert!(
        eventually(Duration::from_secs(5), || worker_ids
            .iter()
            .all(|worker_id| !is_alive(*worker_id))),
        "with {open_files} open files a worker outlived the server"
    );
    drop(held);
}

/// Sends `request` as raw bytes on a new connection to `server` and reads until the server
/// closes or five seconds pass.
fn raw_exchange(server: &TestServer, request: &[u8]) -> Vec<u8> {
    use std::io::{Read, Write};

    let mut stream =
        std::os::unix::net::UnixStream::connect(server.socket_path()).expect("connect");
    stream.write_all(request).expect("write the request");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set the read timeout");
    let mut answer = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => answer.extend_from_slice(&buffer[..count]),
        }
        if answer.ends_with(b"\n") && complete_with_length(&answer) {
            break;
        }
    }
    answer
}

/// Whether `answer` has a `Content-Length` and the whole body it names.
fn complete_with_length(answer: &[u8]) -> bool {
    let text = String::from_utf8_lossy(answer);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .is_some_and(|length| body.len() >= length)
}

#[test]
fn http_1_0_answers_in_lines_only_when_the_connection_closes() {
    let server = TestServer::start();

    let refused = raw_exchange(
        &server,
        b"GET /api/list?path=/ HTTP/1.0\r\nHost: localhost\r\nConnection: keep-alive\r\n\r\n",
    );
    let text = String::from_utf8(refused).expect("the answer is text");
    let (head, body) = text.split_once("\r\n\r\n").expect("a head and a body");
    assert!(head.starts_with("HTTP/1.1 505 "), "{head}");
    let length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok());
    assert_eq!(length, Some(body.len()), "{head}");
    let line: Line = serde_json::from_str(body.trim_end()).expect("a line of the protocol");
    assert!(is_error_of(&line, FailureKind::Other));

    let closed = raw_exchange(
        &server,
        b"GET /api/list?path=/ HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    );
    let text = String::from_utf8(closed).expect("the answer is text");
    let (head, body) = text.split_once("\r\n\r\n").expect("a head and a body");
    assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
    assert!(
        !head.to_ascii_lowercase().contains("transfer-encoding"),
        "{head}"
    );
    let last = body.lines().last().expect("a line");
    let line: Line = serde_json::from_str(last).expect("a line of the protocol");
    match line {
        Line::Listing { path, .. } => assert_eq!(path.as_str(), "/"),
        other => panic!("not a listing: {other:?}"),
    }
}

#[test]
fn a_worker_that_answers_and_does_not_exit_is_killed() {
    let directory = common::fresh_directory("answers-and-hangs");
    let process_id_file = directory.join("worker.pid");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!(
            "echo $$ > '{}'\necho '{{\"type\":\"listing\",\"path\":\"/\",\"parent\":null,\"entries\":[]}}'\nexec sleep 60",
            text_of(&process_id_file)
        ),
    );
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let answer = server.get("/api/list?path=/");
    assert!(matches!(answer.last_line(), Line::Listing { .. }));
    let process_id = process_id_in(&process_id_file);
    assert!(
        eventually(Duration::from_secs(2), || !is_alive(process_id)),
        "the worker that answered is still running"
    );
}

#[test]
fn a_head_request_ends_its_worker() {
    let directory = common::fresh_directory("head-ends-worker");
    let worker = stand_in_worker(&directory, "worker.sh", "exec sleep 60");
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let answer = server.request("HEAD", "/api/list?path=/", &[], b"");
    assert_eq!(answer.status, 200);
    assert!(answer.body.is_empty());
    let server_id = server.process_id();
    assert!(
        eventually(Duration::from_secs(5), || children_of(server_id).is_empty()),
        "a worker outlived the HEAD request"
    );
}

#[test]
fn a_line_that_is_not_of_the_protocol_ends_the_operation() {
    let directory = common::fresh_directory("not-of-the-protocol");
    let process_id_file = directory.join("worker.pid");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!(
            "echo $$ > '{}'\necho 'hello there'\nexec sleep 60",
            text_of(&process_id_file)
        ),
    );
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let answer = server.get("/api/list?path=/");
    assert_eq!(answer.status, 200);
    assert!(is_error_of(&answer.last_line(), FailureKind::Other));
    let process_id = process_id_in(&process_id_file);
    assert!(
        eventually(Duration::from_secs(5), || !is_alive(process_id)),
        "the worker is still running"
    );
}

#[test]
fn a_path_that_is_too_long_is_refused() {
    let server = TestServer::start();
    let path = format!("/{}", "a".repeat(4096));
    let answer = server.get(&format!("/api/list?path={path}"));
    assert_eq!(answer.status, 400);
    assert_eq!(
        error_text_of(&answer.last_line(), FailureKind::Other),
        "the path is longer than 4096 bytes"
    );
}

#[test]
fn a_path_with_a_zero_byte_is_refused() {
    let server = TestServer::start();
    for address in [
        "/api/list?path=/a%00b",
        "/api/file?path=/a%00b&offset=0",
        "/api/treemap?path=/a%00b",
    ] {
        let answer = server.get(address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "the path contains a zero byte",
            "{address}"
        );
    }
}

/// The test server's address for a file at `path` under `/files/`, with the base path.
fn files_address(base_path: &str, path: &Path) -> String {
    format!("{base_path}/files{}", encoded(text_of(path)))
}

#[test]
fn html_mode_gets_a_page_without_scripts_or_remote_content() {
    let directory = common::fresh_directory("html-mode");
    std::fs::write(directory.join("a b.txt"), "<h1>hi</h1><script>x</script>")
        .expect("write the page");
    std::fs::write(directory.join("s.css"), "h1{}").expect("write the styles");
    let server = TestServer::start_with(&["--base-path", "/commander"], &[]);
    let url = files_address("/commander", &directory);

    let page = server.get(&format!("{url}/a%20b.txt?page=1"));
    assert_eq!(page.status, 200);
    assert_eq!(page.header("content-type"), Some("text/html"));
    assert_eq!(
        page.text(),
        "<h1>hi</h1><script>x</script>",
        "the page is its file"
    );
    let policy = page
        .header("content-security-policy")
        .expect("a Content-Security-Policy")
        .to_string();
    assert!(policy.contains("sandbox allow-same-origin;"));
    assert!(policy.contains("default-src 'none'"));
    assert!(!policy.contains("allow-scripts") && !policy.contains("script-src"));
    assert_eq!(
        policy.matches("http").count(),
        policy.matches("http://localhost/commander/files/").count()
    );
    assert_eq!(page.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(page.header("cache-control"), Some("no-store"));

    let css = server.get(&format!("{url}/s.css"));
    assert_eq!(css.status, 200);
    assert_eq!(css.header("content-type"), Some("text/css"));
    assert!(css
        .header("content-security-policy")
        .is_some_and(|value| value.contains("sandbox")));

    let missing = server.get(&format!("{url}/missing.css"));
    assert_eq!(missing.status, 400);
    assert!(is_error_of(&missing.last_line(), FailureKind::NotFound));
    assert_eq!(
        missing.header("x-content-type-options"),
        Some("nosniff"),
        "an error carries the route's headers too"
    );
    assert!(missing.header("content-security-policy").is_some());
    assert!(matches!(server.get(&format!("{url}/")).status, 400 | 404));

    let address = format!("{url}/s.css");
    for headers in [
        [("Host", "evil.example")],
        [("Sec-Fetch-Site", "cross-site")],
        [("Sec-Fetch-Site", "same-site")],
    ] {
        assert_eq!(server.request("GET", &address, &headers, b"").status, 403);
    }
}

#[test]
fn the_policy_follows_the_proxy_and_the_host() {
    let directory = common::fresh_directory("policy-host");
    std::fs::write(directory.join("s.css"), "h1{}").expect("write the styles");
    let server = TestServer::start_with(&["--allowed-host", "commander.example"], &[]);
    let address = files_address("", &directory) + "/s.css";

    let secure = server.request(
        "GET",
        &address,
        &[
            ("Host", "commander.example"),
            ("X-Forwarded-Proto", "https"),
        ],
        b"",
    );
    assert_eq!(secure.status, 200);
    let policy = secure
        .header("content-security-policy")
        .expect("a Content-Security-Policy");
    assert!(
        policy.contains("https://commander.example/files/"),
        "{policy}"
    );
    assert!(!policy.contains("http://"), "{policy}");

    let plain = server.request(
        "GET",
        &address,
        &[("Host", "commander.example"), ("X-Forwarded-Proto", "http")],
        b"",
    );
    assert!(plain
        .header("content-security-policy")
        .is_some_and(|value| value.contains("http://commander.example/files/")));
}

#[test]
fn media_has_a_type_browsers_play_and_can_be_read_from_anywhere() {
    let directory = common::fresh_directory("media");
    let server = TestServer::start();
    for (name, kind) in [
        ("a.m4a", "audio/mp4"),
        ("a.WAV", "audio/wav"),
        ("a.mp3", "audio/mpeg"),
        ("a.mov", "video/mp4"),
        ("a.webm", "video/webm"),
        ("a.png", "image/png"),
        ("a.svg", "image/svg+xml"),
    ] {
        std::fs::write(directory.join(name), b"0123456789").expect("write the file");
        let answer = server.request(
            "GET",
            &format!("{}/{name}", files_address("", &directory)),
            &[("Range", "bytes=4-6")],
            b"",
        );
        assert_eq!(answer.status, 206, "{name}");
        assert_eq!(answer.header("content-type"), Some(kind), "{name}");
        assert_eq!(answer.body, b"456", "{name}");
        assert_eq!(answer.header("content-range"), Some("bytes 4-6/10"));
        assert_eq!(answer.header("content-length"), Some("3"));
        assert_eq!(answer.header("accept-ranges"), Some("bytes"));
    }
}

#[test]
fn the_other_range_forms() {
    let directory = common::fresh_directory("range-forms");
    std::fs::write(directory.join("ten.bin"), b"0123456789").expect("write the file");
    std::fs::write(directory.join("none.bin"), b"").expect("write the empty file");
    let server = TestServer::start();
    let ten = format!("{}/ten.bin", files_address("", &directory));

    let from = server.request("GET", &ten, &[("Range", "bytes=4-")], b"");
    assert_eq!((from.status, from.body.as_slice()), (206, &b"456789"[..]));
    assert_eq!(from.header("content-range"), Some("bytes 4-9/10"));
    let last = server.request("GET", &ten, &[("Range", "bytes=-3")], b"");
    assert_eq!((last.status, last.body.as_slice()), (206, &b"789"[..]));
    assert_eq!(last.header("content-range"), Some("bytes 7-9/10"));
    let past = server.request("GET", &ten, &[("Range", "bytes=20-")], b"");
    assert_eq!(past.status, 416);
    assert!(is_error_of(
        &past.last_line(),
        FailureKind::RangeNotSatisfiable
    ));
    for other in ["bytes=1-2,4-5", "lines=1-2", "bytes=a-b", "bytes=-"] {
        let whole = server.request("GET", &ten, &[("Range", other)], b"");
        assert_eq!(whole.status, 200, "{other}");
        assert_eq!(whole.body, b"0123456789", "{other}");
    }

    let empty = server.get(&format!("{}/none.bin", files_address("", &directory)));
    assert_eq!(empty.status, 200);
    assert_eq!(empty.header("content-length"), Some("0"));
    assert!(empty.body.is_empty());
}

#[test]
fn a_whole_file_has_its_length() {
    let directory = common::fresh_directory("whole-file");
    let bytes: Vec<u8> = (0..200_000u32).map(|index| (index % 251) as u8).collect();
    std::fs::write(directory.join("big.bin"), &bytes).expect("write the file");
    let server = TestServer::start();

    let answer = server.get(&format!("{}/big.bin", files_address("", &directory)));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-length"), Some("200000"));
    assert_eq!(answer.header("transfer-encoding"), None);
    assert_eq!(
        answer.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(answer.body, bytes);
}

#[test]
fn head_has_the_headers_and_no_body() {
    let directory = common::fresh_directory("head-files");
    std::fs::write(directory.join("a.png"), b"0123456789").expect("write the file");
    let server = TestServer::start();

    let answer = server.request(
        "HEAD",
        &format!("{}/a.png", files_address("", &directory)),
        &[],
        b"",
    );
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-length"), Some("10"));
    assert_eq!(answer.header("content-type"), Some("image/png"));
    assert_eq!(answer.header("accept-ranges"), Some("bytes"));
    assert!(answer.body.is_empty());
}

#[test]
fn odd_names_are_served() {
    let directory = common::fresh_directory("odd-file-names");
    std::fs::write(directory.join("a b+c%d#e?é.txt"), b"odd").expect("write the file");
    let server = TestServer::start();

    let answer = server.get(&format!(
        "{}/{}",
        files_address("", &directory),
        encoded("a b+c%d#e?é.txt")
    ));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, b"odd");
    assert_eq!(answer.header("content-type"), Some("text/plain"));
}

#[test]
fn a_name_with_an_encoded_slash_is_part_of_the_path() {
    let directory = common::fresh_directory("encoded-slash");
    std::fs::create_dir_all(directory.join("sub")).expect("make the folder");
    std::fs::write(directory.join("sub").join("in.txt"), b"in").expect("write the file");
    let server = TestServer::start();

    let answer = server.get(&format!("{}/sub%2Fin.txt", files_address("", &directory)));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, b"in");
}

#[test]
fn a_silent_worker_is_a_504() {
    let directory = common::fresh_directory("silent-bytes");
    let process_id_file = directory.join("worker.pid");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!("echo $$ > '{}'\nexec sleep 60", text_of(&process_id_file)),
    );
    let server = TestServer::start_with(
        &[],
        &[
            ("COMMANDER_WORKER", text_of(&worker)),
            ("COMMANDER_HEADER_LIMIT_MS", "1000"),
        ],
    );

    let started = Instant::now();
    let answer = server.get("/files/Users/you/x.bin");
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(answer.status, 504);
    assert_eq!(
        error_text_of(&answer.last_line(), FailureKind::Other),
        "the disk did not answer"
    );
    assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    let process_id = process_id_in(&process_id_file);
    assert!(
        eventually(Duration::from_secs(2), || !is_alive(process_id)),
        "the silent worker is still running"
    );
}

#[test]
fn bytes_that_stop_coming_end_the_answer() {
    let directory = common::fresh_directory("bytes-stop");
    let process_id_file = directory.join("worker.pid");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!(
            "echo $$ > '{}'\necho '{{\"type\":\"file_header\",\"size\":100,\"range\":null,\"file_name\":\"x.bin\"}}'\nprintf 0123456789\nexec sleep 60",
            text_of(&process_id_file)
        ),
    );
    let server = TestServer::start_with(
        &[],
        &[
            ("COMMANDER_WORKER", text_of(&worker)),
            ("COMMANDER_BYTES_LIMIT_MS", "300"),
        ],
    );

    let started = Instant::now();
    let answer = server.get("/files/Users/you/x.bin");
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-length"), Some("100"));
    assert_eq!(answer.body, b"0123456789");
    let process_id = process_id_in(&process_id_file);
    assert!(
        eventually(Duration::from_secs(2), || !is_alive(process_id)),
        "the worker that stopped sending is still running"
    );
}

#[test]
fn a_host_header_that_is_more_than_a_name_and_port_is_refused() {
    let directory = common::fresh_directory("host-injection");
    std::fs::write(directory.join("s.css"), "h1{}").expect("write the styles");
    let server = TestServer::start();
    let address = format!("{}/s.css?page", files_address("", &directory));

    for host in ["localhost:80; script-src *", "localhost:80 evil.example"] {
        let answer = server.request("GET", &address, &[("Host", host)], b"");
        assert_eq!(answer.status, 403, "{host}");
        assert!(answer
            .header("content-security-policy")
            .is_none_or(|policy| !policy.contains("script-src")));
    }

    let answer = server.request("GET", &address, &[("Host", "LOCALHOST:8080")], b"");
    assert_eq!(answer.status, 200);
    let policy = answer
        .header("content-security-policy")
        .expect("a Content-Security-Policy");
    assert!(policy.contains("http://localhost:8080/files/"), "{policy}");
    assert_eq!(
        policy.matches("http").count(),
        policy.matches("http://localhost:8080/files/").count()
    );
}

#[test]
fn a_range_that_does_not_add_up_is_a_502() {
    let directory = common::fresh_directory("bad-range-header");
    let process_id_file = directory.join("worker.pid");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!(
            "echo $$ > '{}'\necho '{{\"type\":\"file_header\",\"size\":10,\"range\":{{\"first\":9,\"last\":3}},\"file_name\":\"x.bin\"}}'\nexec sleep 60",
            text_of(&process_id_file)
        ),
    );
    let server = TestServer::start_with(&[], &[("COMMANDER_WORKER", text_of(&worker))]);

    let answer = server.get("/files/Users/you/x.bin");
    assert_eq!(answer.status, 502);
    assert!(is_error_of(&answer.last_line(), FailureKind::Other));
    let process_id = process_id_in(&process_id_file);
    assert!(
        eventually(Duration::from_secs(2), || !is_alive(process_id)),
        "the worker is still running"
    );
}

/// The folder of a running page, in a fresh directory that also holds an empty home
/// directory: a page, a script, an index in a subfolder, and things that must stay out of
/// reach. Gives the outer directory (real, and removed with everything in it when it is
/// dropped) and the (real) folder.
fn running_site(test_name: &str) -> (TestDirectory, PathBuf) {
    use std::os::unix::fs::symlink;
    let outer = common::fresh_directory(test_name).real();
    let folder = outer.join("site");
    std::fs::create_dir_all(folder.join("sub")).expect("make the folder");
    std::fs::create_dir(outer.join("home")).expect("make the home directory");
    std::fs::write(folder.join("my page.html"), "<script>1</script>").expect("write the page");
    std::fs::write(folder.join("app.mjs"), "export {}").expect("write the script");
    std::fs::write(folder.join("sub").join("index.html"), "sub").expect("write the index");
    std::fs::write(folder.join(".env"), "secret").expect("write a hidden file");
    std::fs::create_dir(folder.join(".git")).expect("make a hidden directory");
    std::fs::write(folder.join(".git").join("config"), "secret").expect("write a hidden file");
    std::fs::write(outer.join("outside.txt"), "secret").expect("write a file outside");
    symlink(outer.join("outside.txt"), folder.join("leak.txt")).expect("link outside");
    symlink(&outer, folder.join("leakdir")).expect("link to the outer directory");
    (outer, folder)
}

/// POST /api/run for `file`, with `headers`.
fn run_request(server: &TestServer, file: &str, headers: &[(&str, &str)]) -> common::TestAnswer {
    let body = serde_json::json!({ "path": file }).to_string();
    let mut all_headers = vec![("Content-Type", "application/json")];
    all_headers.extend_from_slice(headers);
    server.request("POST", "/api/run", &all_headers, body.as_bytes())
}

/// The address a `RunAddress` line names; fails the test on any other line.
fn run_url_of(answer: &common::TestAnswer) -> String {
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::RunAddress { url } => url,
        other => panic!("not a run address: {other:?}"),
    }
}

/// A server whose home is the running site's empty home directory, with the site's page
/// running; gives the server, the outer directory (which removes the site when it is dropped),
/// the folder, and the run host's `Host` (name and port).
fn running(test_name: &str) -> (TestServer, TestDirectory, PathBuf, String) {
    running_with_environment(test_name, &[])
}

/// The same as `running`, with `environment` set for the server as well.
fn running_with_environment(
    test_name: &str,
    environment: &[(&str, &str)],
) -> (TestServer, TestDirectory, PathBuf, String) {
    let (outer, folder) = running_site(test_name);
    let home = outer.join("home");
    let mut all_environment = vec![("HOME", text_of(&home))];
    all_environment.extend_from_slice(environment);
    let server = TestServer::start_with(&[], &all_environment);
    let page = folder.join("my page.html");
    let url = run_url_of(&run_request(
        &server,
        text_of(&page),
        &[("Host", "127.0.0.1:5055")],
    ));
    let rest = url.strip_prefix("http://").expect("an http address");
    let (host, name) = rest.split_once('/').expect("a host and a path");
    let token = host
        .strip_prefix("run-")
        .and_then(|rest| rest.strip_suffix(".localhost:5055"))
        .unwrap_or_else(|| panic!("not a run host: {host}"));
    assert_eq!(token.len(), 32, "{token}");
    assert!(
        token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "{token}"
    );
    assert_eq!(name, "my%20page.html");
    (server, outer, folder, host.to_string())
}

/// Checks that an answer of the run host says what a browser may do with it.
fn has_run_host_headers(answer: &common::TestAnswer, what: &str) {
    assert_eq!(
        answer.header("referrer-policy"),
        Some("no-referrer"),
        "{what}"
    );
    assert_eq!(
        answer.header("x-content-type-options"),
        Some("nosniff"),
        "{what}"
    );
    assert_eq!(answer.header("cache-control"), Some("no-store"), "{what}");
}

#[test]
fn a_running_page_gets_the_files_of_its_folder() {
    let (server, _site, folder, host) = running("run-http-files");
    let get = |path: &str| server.request("GET", path, &[("Host", &host)], b"");

    let page = get("/my%20page.html");
    assert_eq!(page.status, 200);
    assert!(page
        .header("content-type")
        .is_some_and(|value| value.starts_with("text/html")));
    assert_eq!(page.body, b"<script>1</script>");
    has_run_host_headers(&page, "the page");
    let script = get("/app.mjs");
    assert!(script
        .header("content-type")
        .is_some_and(|value| value.contains("javascript")));
    assert_eq!(get("/sub/").body, b"sub");
    let from_another_site = server.request(
        "GET",
        "/my%20page.html",
        &[("Host", &host), ("Sec-Fetch-Site", "cross-site")],
        b"",
    );
    assert_eq!(from_another_site.status, 200);

    let page = folder.join("my page.html");
    let again = run_url_of(&run_request(
        &server,
        text_of(&page),
        &[("Host", "127.0.0.1:5055")],
    ));
    assert_eq!(again, format!("http://{host}/my%20page.html"));
    let without_port = run_url_of(&run_request(&server, text_of(&page), &[]));
    assert_eq!(
        without_port,
        format!(
            "http://{}/my%20page.html",
            host.strip_suffix(":5055").expect("the port")
        )
    );
}

#[test]
fn a_running_page_gets_nothing_else() {
    let (server, _site, _folder, host) = running("run-http-nothing-else");
    for path in [
        "/.env",
        "/.git/config",
        "/leak.txt",
        "/leakdir/outside.txt",
        "/../outside.txt",
        "/%2e%2e/outside.txt",
        "/missing",
        "/",
        "/a%00b",
        "/sub//index.html",
        "/sub%2Findex.html",
        "/./app.mjs",
        "/git",
        "/commander",
        "/git/api/tree",
        "/static/git.js",
        "/commander/api/list?path=/",
        "/api/list?path=/",
        "/static/commander.js",
    ] {
        let answer = server.request("GET", path, &[("Host", &host)], b"");
        assert_eq!(answer.status, 404, "{path}");
        assert!(!answer.text().contains("secret"), "{path}");
        has_run_host_headers(&answer, path);
    }
    for method in ["POST", "PUT", "DELETE"] {
        let answer = server.request(method, "/my%20page.html", &[("Host", &host)], b"");
        assert_eq!(answer.status, 405, "{method}");
        has_run_host_headers(&answer, method);
    }
    let token = host
        .strip_prefix("run-")
        .and_then(|rest| rest.split('.').next())
        .expect("a token");
    let without_prefix = format!("{token}.localhost:5055");
    let answer = server.request("GET", "/my%20page.html", &[("Host", &without_prefix)], b"");
    assert_eq!(answer.status, 404, "{without_prefix}");
    assert!(!answer.text().contains("script"));
    has_run_host_headers(&answer, &without_prefix);
    for other_host in [
        "run-unknown.localhost",
        "x.localhost:5000",
        "RUN-1.LOCALHOST",
        "a.localhost.",
    ] {
        let answer = server.request("GET", "/my%20page.html", &[("Host", other_host)], b"");
        assert_eq!(answer.status, 404, "{other_host}");
        assert_eq!(
            answer.text(),
            "This page is no longer running. Run it again from the Commander.\n"
        );
        has_run_host_headers(&answer, other_host);
    }
}

#[test]
fn a_running_pages_path_longer_than_any_path_is_not_found() {
    let (server, _site, _folder, host) = running("run-http-long-path");
    let path = format!("/{}", "a".repeat(5000));
    let answer = server.request("GET", &path, &[("Host", &host)], b"");
    assert_eq!(answer.status, 404);
    assert_eq!(answer.text(), "Not found.\n");
    has_run_host_headers(&answer, "a long path");
}

#[test]
fn a_running_page_refused_as_busy_is_not_told_why() {
    let directory = common::fresh_directory("run-http-busy-worker");
    let worker = stand_in_worker(
        &directory,
        "worker.sh",
        &format!(
            "read -r line\ncase \"$line\" in\n  *'\"/slow\"'*) exec sleep 60 ;;\nesac\nprintf '%s\\n' \"$line\" | exec '{}' worker",
            env!("CARGO_BIN_EXE_commander")
        ),
    );
    let (server, _site, _folder, host) =
        running_with_environment("run-http-busy", &[("COMMANDER_WORKER", text_of(&worker))]);

    let open: Vec<common::OpenAnswer> = (0..64)
        .map(|_| server.open("/api/list?path=/slow"))
        .collect();
    let answer = server.request("GET", "/my%20page.html", &[("Host", &host)], b"");
    assert_eq!(answer.status, 503);
    assert_eq!(
        answer.header("content-type"),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(answer.text(), "This page is not available right now.\n");
    has_run_host_headers(&answer, "busy");
    for answer in open {
        answer.close();
    }
}

#[test]
fn a_page_in_the_home_directory_does_not_run() {
    let outer = common::fresh_directory("run-http-home").real();
    let home = outer.join("home");
    std::fs::create_dir(&home).expect("make the home directory");
    let server = TestServer::start_with(&[], &[("HOME", text_of(&home))]);
    for folder in [outer.to_path_buf(), home.clone()] {
        let page = folder.join("p.html");
        std::fs::write(&page, "x").expect("write the page");
        let answer = run_request(&server, text_of(&page), &[]);
        let error = error_text_of(&answer.last_line(), FailureKind::NotRunnable);
        assert!(error.contains("every file under it"), "{error}");
    }
}

#[test]
fn only_an_html_page_runs_and_only_for_the_commander() {
    let (outer, folder) = running_site("run-http-only-html");
    std::fs::write(folder.join("a.txt"), "x").expect("write a file");
    let server = TestServer::start_with(&[], &[("HOME", text_of(&outer.join("home")))]);
    for file in [
        folder.join("a.txt"),
        folder.join("missing.html"),
        folder.clone(),
    ] {
        let answer = run_request(&server, text_of(&file), &[]);
        assert!(
            is_error_of(&answer.last_line(), FailureKind::NotRunnable),
            "{file:?}"
        );
    }
    for body in [
        serde_json::json!({ "path": "" }).to_string(),
        serde_json::json!({ "path": 1 }).to_string(),
        serde_json::json!({}).to_string(),
        "x".to_string(),
    ] {
        let answer = server.request(
            "POST",
            "/api/run",
            &[("Content-Type", "application/json")],
            body.as_bytes(),
        );
        assert_eq!(answer.status, 400, "{body}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path is required",
            "{body}"
        );
    }
    let page = folder.join("my page.html");
    let valid = serde_json::json!({ "path": text_of(&page) }).to_string();
    for headers in [
        vec![("Content-Type", "text/plain")],
        vec![("Content-Type", "application/x-www-form-urlencoded")],
        vec![("Content-Type", "application/jsonx")],
        vec![],
    ] {
        let answer = server.request("POST", "/api/run", &headers, valid.as_bytes());
        assert_eq!(answer.status, 400, "{headers:?}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path is required",
            "{headers:?}"
        );
    }
    let proper = run_request(
        &server,
        text_of(&page),
        &[("Content-Type", "Application/JSON; charset=utf-8")],
    );
    let url = run_url_of(&proper);
    assert!(url.starts_with("http://run-"), "{url}");
    for headers in [
        [("Host", "evil.example")],
        [("Sec-Fetch-Site", "cross-site")],
        [("Sec-Fetch-Site", "same-site")],
    ] {
        assert_eq!(
            run_request(&server, text_of(&page), &headers).status,
            403,
            "{headers:?}"
        );
    }
}

#[test]
fn run_needs_a_browser_on_this_machine() {
    let (outer, folder) = running_site("run-http-this-machine");
    let server = TestServer::start_with(
        &["--allowed-host", "router.example"],
        &[("HOME", text_of(&outer.join("home")))],
    );
    let page = folder.join("my page.html");
    let answer = run_request(&server, text_of(&page), &[("Host", "router.example")]);
    assert_eq!(answer.status, 400);
    assert_eq!(
        error_text_of(&answer.last_line(), FailureKind::NotRunnable),
        "a page runs only in a browser on the machine the Commander runs on"
    );
}

#[test]
fn a_directory_is_measured_over_http() {
    let directory = common::fresh_directory("measured-over-http");
    std::fs::write(directory.join("notes.txt"), vec![b'x'; 10_000]).expect("write a file");
    let server = TestServer::start();
    let answer = server.get(&format!(
        "/api/treemap?path={}",
        encoded(text_of(&directory))
    ));
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Tree { items, bytes, .. } => {
            assert_eq!(items, 1);
            assert!(bytes >= 10_000, "{bytes}");
        }
        other => panic!("not a tree: {other:?}"),
    }
    assert_eq!(server.get("/api/treemap").status, 400);
}

#[test]
fn the_sizes_of_a_directory_and_a_comparison_are_told_over_http() {
    let directory = common::fresh_directory("sizes-over-http");
    std::fs::write(directory.join("notes.txt"), vec![b'x'; 10_000]).expect("write a file");
    let other = common::fresh_directory("compared-over-http");
    let server = TestServer::start();
    let (left, right) = (encoded(text_of(&directory)), encoded(text_of(&other)));
    match server.get(&format!("/api/sizes?path={left}")).last_line() {
        Line::Sizes { bytes, items, .. } => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].bytes, bytes);
        }
        other => panic!("no sizes: {other:?}"),
    }
    let address = format!("/api/compare?left={left}&right={right}&by=date");
    match server.get(&address).last_line() {
        Line::Compared { comparison, .. } => {
            assert_eq!(comparison.groups.only_left.items, 1);
            assert_eq!(comparison.differences[0].path, "notes.txt");
        }
        other => panic!("not a comparison: {other:?}"),
    }
    for (address, message) in [
        ("/api/sizes".to_string(), "a path is required"),
        (
            format!("/api/compare?left={left}&by=date"),
            "a left and a right path are required",
        ),
        (
            format!("/api/compare?left={left}&right={right}"),
            "by must be date or contents",
        ),
        (
            format!("/api/treemap?path={left}&zone=noon"),
            "zone must be moments with minutes, as 0:60,922582800:120",
        ),
    ] {
        let answer = server.get(&address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            message,
            "{address}"
        );
    }
    let zoned = format!("/api/treemap?path={left}&zone=0:-300,922582800:-240");
    assert_eq!(server.get(&zoned).status, 200);
}

#[test]
fn a_file_is_read_through_for_its_insight_over_http() {
    let directory = common::fresh_directory("insight-over-http");
    std::fs::write(directory.join("abc.txt"), "abc").expect("write a file");
    let server = TestServer::start();
    let answer = server.get(&format!(
        "/api/insight?path={}",
        encoded(text_of(&directory.join("abc.txt")))
    ));
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Insight { size, insight, .. } => {
            assert_eq!(size, 3);
            assert_eq!(
                insight.checksums.sha256,
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            );
        }
        other => panic!("not an insight: {other:?}"),
    }
    for address in ["/api/insight", "/api/insight?path="] {
        let answer = server.get(address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path is required",
            "{address}"
        );
    }
    // A directory has no bytes to read through.
    let answer = server.get(&format!(
        "/api/insight?path={}",
        encoded(text_of(&directory))
    ));
    assert!(
        matches!(
            answer.last_line(),
            Line::Error {
                kind: FailureKind::NotARegularFile,
                ..
            }
        ),
        "{:?}",
        answer.last_line()
    );
}

/// POST /api/reveal for `item`, with `headers`.
fn reveal_request(server: &TestServer, item: &str, headers: &[(&str, &str)]) -> common::TestAnswer {
    let body = serde_json::json!({ "path": item }).to_string();
    let mut all_headers = vec![("Content-Type", "application/json")];
    all_headers.extend_from_slice(headers);
    server.request("POST", "/api/reveal", &all_headers, body.as_bytes())
}

/// A server whose workers reveal with a shell script in `directory` instead of the desktop's
/// file manager; the script writes the path it was given to the file that is returned.
fn server_that_notes_what_it_reveals(directory: &Path) -> (TestServer, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let asked_for = directory.join("asked-for.txt");
    let program = directory.join("reveal-program.sh");
    let script = format!(
        "#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n",
        asked_for.display()
    );
    std::fs::write(&program, script).expect("write the program");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
        .expect("make it runnable");
    let server = TestServer::start_with(&[], &[("COMMANDER_REVEAL_PROGRAM", text_of(&program))]);
    (server, asked_for)
}

/// POST `body` as application/json to `address`, with `headers` beside.
fn post_json(
    server: &TestServer,
    address: &str,
    body: serde_json::Value,
    headers: &[(&str, &str)],
) -> common::TestAnswer {
    let mut all_headers = vec![("Content-Type", "application/json")];
    all_headers.extend_from_slice(headers);
    server.request("POST", address, &all_headers, body.to_string().as_bytes())
}

/// A server whose workers ask one shell script in `directory` which applications open an
/// item, and open with another, instead of the desktop's programs. The first names the
/// Editor as the usual application and the Viewer beside it; the second writes what it was
/// given, one argument to a line, to the file that is returned. `arguments` are the server's.
fn server_that_notes_what_it_opens(
    directory: &Path,
    arguments: &[&str],
) -> (TestServer, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let asked_for = directory.join("asked-for.txt");
    let openers = directory.join("openers-program.sh");
    let opener = directory.join("open-program.sh");
    let named = r#"{"default":{"id":"/Applications/Editor.app","name":"Editor.app"},"others":[{"id":"/Applications/Viewer.app","name":"Viewer.app"}]}"#;
    std::fs::write(&openers, format!("#!/bin/sh\necho '{named}'\n")).expect("write the program");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n",
        asked_for.display()
    );
    std::fs::write(&opener, script).expect("write the program");
    for program in [&openers, &opener] {
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755))
            .expect("make it runnable");
    }
    let server = TestServer::start_with(
        arguments,
        &[
            ("COMMANDER_OPENERS_PROGRAM", text_of(&openers)),
            ("COMMANDER_OPEN_PROGRAM", text_of(&opener)),
        ],
    );
    (server, asked_for)
}

#[test]
fn an_item_is_opened_over_http_with_an_application_the_desktop_names() {
    let directory = common::fresh_directory("open-http").real();
    let item = directory.join("my notes.txt");
    std::fs::write(&item, "x").expect("write the item");
    let (server, asked_for) = server_that_notes_what_it_opens(&directory, &[]);
    let path = text_of(&item);

    // The applications: the usual one first, each named without its ending.
    let openers = post_json(
        &server,
        "/api/openers",
        serde_json::json!({ "path": path }),
        &[],
    );
    assert_eq!(openers.status, 200);
    match openers.last_line() {
        Line::Openers {
            default_app,
            apps,
            system_chooser,
        } => {
            assert_eq!(default_app.expect("a usual application").name, "Editor");
            let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
            assert_eq!(names, ["Editor", "Viewer"]);
            assert!(!system_chooser);
        }
        other => panic!("not the applications: {other:?}"),
    }
    assert!(!asked_for.exists(), "asking which applications opened one");

    // Opened with the usual one, and with one that was named.
    let usual = post_json(
        &server,
        "/api/open",
        serde_json::json!({ "path": path }),
        &[],
    );
    assert_eq!(usual.status, 200);
    match usual.last_line() {
        Line::Opened { path: opened } => assert_eq!(opened.as_str(), path),
        other => panic!("not opened: {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(&asked_for).expect("the program ran"),
        format!("{path}\n")
    );
    let chosen = serde_json::json!({ "path": path, "app": "/Applications/Viewer.app" });
    let with_viewer = post_json(&server, "/api/open", chosen, &[]);
    assert!(matches!(with_viewer.last_line(), Line::Opened { .. }));
    assert_eq!(
        std::fs::read_to_string(&asked_for).expect("the program ran"),
        format!("{path}\n/Applications/Viewer.app\n")
    );
    std::fs::remove_file(&asked_for).expect("forget what ran");

    // A program the desktop does not name for the item is not started.
    let not_named = serde_json::json!({ "path": path, "app": "/bin/sh" });
    let refused = post_json(&server, "/api/open", not_named, &[]);
    assert_eq!(refused.status, 200);
    let said = error_text_of(&refused.last_line(), FailureKind::Other);
    assert!(said.starts_with("/bin/sh is not an application"), "{said}");
    assert!(!asked_for.exists(), "a program that was not named ran");

    let missing = serde_json::json!({ "path": text_of(&directory.join("missing.txt")) });
    let answer = post_json(&server, "/api/open", missing, &[]);
    assert!(is_error_of(&answer.last_line(), FailureKind::NotFound));
}

#[test]
fn nothing_is_opened_for_a_request_that_is_not_the_commanders_own() {
    let directory = common::fresh_directory("open-http-refused").real();
    let item = directory.join("notes.txt");
    std::fs::write(&item, "x").expect("write the item");
    let (server, asked_for) = server_that_notes_what_it_opens(&directory, &[]);
    // A server that allows a host which is not a name of this machine.
    let (reached_by_name, _) =
        server_that_notes_what_it_opens(&directory, &["--allowed-host", "router.example"]);
    let path = text_of(&item);
    let valid = serde_json::json!({ "path": path });

    for address in ["/api/openers", "/api/open"] {
        // Only a body of type application/json is a request; another site can send the others.
        let plain = [("Content-Type", "text/plain")];
        let as_text = server.request("POST", address, &plain, valid.to_string().as_bytes());
        assert_eq!(as_text.status, 400, "{address}");
        assert_eq!(
            error_text_of(&as_text.last_line(), FailureKind::Other),
            "a path is required",
            "{address}"
        );
        let no_path = post_json(&server, address, serde_json::json!({}), &[]);
        assert_eq!(no_path.status, 400, "{address}");
        // A host that is not this machine's own name is refused at the gate.
        let other_site = post_json(&server, address, valid.clone(), &[("Host", "evil.example")]);
        assert_eq!(other_site.status, 403, "{address}");
        // A host the server allows, which is not a name of this machine: the application
        // would start where the reader of the page does not see it.
        let from_elsewhere = [("Host", "router.example")];
        let elsewhere = post_json(&reached_by_name, address, valid.clone(), &from_elsewhere);
        assert_eq!(elsewhere.status, 400, "{address}");
        assert_eq!(
            error_text_of(&elsewhere.last_line(), FailureKind::Other),
            "an item is opened only for a browser on the machine the Commander runs on",
            "{address}"
        );
    }

    // What to open with must be one thing, of the kind it is.
    for body in [
        serde_json::json!({ "path": path, "app": "/Applications/Viewer.app", "chooser": true }),
        serde_json::json!({ "path": path, "app": 7 }),
        serde_json::json!({ "path": path, "chooser": "yes" }),
    ] {
        let answer = post_json(&server, "/api/open", body.clone(), &[]);
        assert_eq!(answer.status, 400, "{body}");
        let said = error_text_of(&answer.last_line(), FailureKind::Other);
        assert!(said.starts_with("an item is opened with the id"), "{said}");
    }
    assert!(!asked_for.exists(), "the program ran for a refused request");
}

#[test]
fn an_item_is_revealed_over_http() {
    let directory = common::fresh_directory("reveal-http").real();
    let item = directory.join("my notes.txt");
    std::fs::write(&item, "x").expect("write the item");
    let (server, asked_for) = server_that_notes_what_it_reveals(&directory);
    let answer = reveal_request(&server, text_of(&item), &[]);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Revealed { path } => assert_eq!(path.as_str(), text_of(&item)),
        other => panic!("not revealed: {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(&asked_for).expect("the program ran"),
        text_of(&item)
    );
    let missing = reveal_request(&server, text_of(&directory.join("missing.txt")), &[]);
    assert_eq!(missing.status, 200);
    assert!(is_error_of(&missing.last_line(), FailureKind::NotFound));
}

#[test]
fn nothing_is_revealed_for_a_request_that_is_not_the_commanders_own() {
    let directory = common::fresh_directory("reveal-http-refused").real();
    let item = directory.join("notes.txt");
    std::fs::write(&item, "x").expect("write the item");
    let (server, asked_for) = server_that_notes_what_it_reveals(&directory);
    let valid = serde_json::json!({ "path": text_of(&item) }).to_string();
    // Only a body of type application/json is a request; another site can send the others.
    for headers in [
        vec![("Content-Type", "text/plain")],
        vec![("Content-Type", "application/x-www-form-urlencoded")],
        vec![],
    ] {
        let answer = server.request("POST", "/api/reveal", &headers, valid.as_bytes());
        assert_eq!(answer.status, 400, "{headers:?}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path is required",
            "{headers:?}"
        );
    }
    let no_path = server.request(
        "POST",
        "/api/reveal",
        &[("Content-Type", "application/json")],
        b"{}",
    );
    assert_eq!(no_path.status, 400);
    // A host that is not this machine's own name is refused at the gate.
    let other_site = reveal_request(&server, text_of(&item), &[("Host", "evil.example")]);
    assert_eq!(other_site.status, 403);
    assert!(!asked_for.exists(), "the program ran for a refused request");
}

#[test]
fn an_item_is_revealed_only_for_a_browser_on_this_machine() {
    let directory = common::fresh_directory("reveal-http-elsewhere").real();
    let item = directory.join("notes.txt");
    std::fs::write(&item, "x").expect("write the item");
    use std::os::unix::fs::PermissionsExt;
    let asked_for = directory.join("asked-for.txt");
    let program = directory.join("reveal-program.sh");
    let script = format!("#!/bin/sh\ntouch '{}'\n", asked_for.display());
    std::fs::write(&program, script).expect("write the program");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
        .expect("make it runnable");
    // The host is one the server allows, but it is not a name of this machine.
    let server = TestServer::start_with(
        &["--allowed-host", "router.example"],
        &[("COMMANDER_REVEAL_PROGRAM", text_of(&program))],
    );
    let answer = reveal_request(&server, text_of(&item), &[("Host", "router.example")]);
    assert_eq!(answer.status, 400);
    assert_eq!(
        error_text_of(&answer.last_line(), FailureKind::Other),
        "an item is revealed only for a browser on the machine the Commander runs on"
    );
    assert!(
        !asked_for.exists(),
        "the program ran for a browser elsewhere"
    );
}

/// POST `address` (`/api/assess` or `/api/trash`) for the items called `names` in `directory`.
fn items_request(
    server: &TestServer,
    address: &str,
    directory: &Path,
    names: &[&str],
) -> common::TestAnswer {
    let body = serde_json::json!({ "directory": text_of(directory), "names": names }).to_string();
    let headers = [("Content-Type", "application/json")];
    server.request("POST", address, &headers, body.as_bytes())
}

/// A server whose workers move items into `trash` instead of the desktop's Trash.
fn server_with_a_stand_in_trash(directory: &Path, trash: &Path) -> TestServer {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(trash).expect("make the stand-in Trash");
    let program = directory.join("trash-program.sh");
    let script = format!("#!/bin/sh\nmv \"$1\" '{}/'\n", trash.display());
    std::fs::write(&program, script).expect("write the program");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
        .expect("make it runnable");
    TestServer::start_with(&[], &[("COMMANDER_TRASH_PROGRAM", text_of(&program))])
}

#[test]
fn a_delete_is_assessed_and_then_done_over_http() {
    let outer = common::fresh_directory("delete-http").real();
    let trash = outer.join("stand-in-trash");
    let directory = outer.join("work");
    std::fs::create_dir_all(directory.join("folder")).expect("make a directory");
    std::fs::write(directory.join("folder/inside.txt"), "x").expect("write a file");
    std::fs::write(directory.join("notes.txt"), "x").expect("write a file");
    std::fs::write(directory.join("untouched.txt"), "x").expect("write a file");
    let server = server_with_a_stand_in_trash(&outer, &trash);

    let assessed = items_request(&server, "/api/assess", &directory, &["folder", "notes.txt"]);
    assert_eq!(assessed.status, 200);
    match assessed.last_line() {
        Line::Assessment {
            directories,
            files,
            others,
            closed,
            kept,
            ..
        } => {
            assert_eq!((directories, files, others), (1, 2, 0));
            assert_eq!(closed, None);
            assert!(kept.is_empty(), "{kept:?}");
        }
        other => panic!("not an assessment: {other:?}"),
    }
    // Assessing moved nothing.
    assert!(directory.join("folder/inside.txt").exists());

    let trashed = items_request(&server, "/api/trash", &directory, &["folder", "notes.txt"]);
    assert_eq!(trashed.status, 200);
    match trashed.last_line() {
        Line::Trashed { moved, kept } => {
            assert_eq!(moved, 2);
            assert!(kept.is_empty(), "{kept:?}");
        }
        other => panic!("not trashed: {other:?}"),
    }
    assert!(trash.join("folder/inside.txt").exists() && trash.join("notes.txt").exists());
    assert!(!directory.join("folder").exists() && !directory.join("notes.txt").exists());
    assert!(directory.join("untouched.txt").exists());
}

#[test]
fn nothing_is_moved_for_a_request_that_is_not_the_commanders_own() {
    let outer = common::fresh_directory("delete-http-refused").real();
    let trash = outer.join("stand-in-trash");
    let directory = outer.join("work");
    std::fs::create_dir_all(directory.join("sub")).expect("make a directory");
    std::fs::write(directory.join("notes.txt"), "x").expect("write a file");
    std::fs::write(outer.join("outside.txt"), "x").expect("write a file");
    let server = server_with_a_stand_in_trash(&outer, &trash);
    let valid =
        serde_json::json!({ "directory": text_of(&directory), "names": ["notes.txt"] }).to_string();
    for address in ["/api/assess", "/api/trash"] {
        // Only a body of type application/json is a request; another site can send the others.
        for headers in [
            vec![("Content-Type", "text/plain")],
            vec![("Content-Type", "application/x-www-form-urlencoded")],
            vec![],
        ] {
            let answer = server.request("POST", address, &headers, valid.as_bytes());
            assert_eq!(answer.status, 400, "{address} {headers:?}");
        }
        // A body that names no directory, no items, or something that is not a name.
        for body in [
            serde_json::json!({ "names": ["notes.txt"] }),
            serde_json::json!({ "directory": text_of(&directory) }),
            serde_json::json!({ "directory": text_of(&directory), "names": [] }),
            serde_json::json!({ "directory": text_of(&directory), "names": "notes.txt" }),
            serde_json::json!({ "directory": text_of(&directory), "names": [1] }),
        ] {
            let answer = server.request(
                "POST",
                address,
                &[("Content-Type", "application/json")],
                body.to_string().as_bytes(),
            );
            assert_eq!(answer.status, 400, "{address} {body}");
            assert_eq!(
                error_text_of(&answer.last_line(), FailureKind::Other),
                "a directory and names are required",
                "{address} {body}"
            );
        }
        // A name that would reach outside the directory.
        for name in ["../outside.txt", "sub/..", "..", ".", ""] {
            let answer = items_request(&server, address, &directory, &["notes.txt", name]);
            assert_eq!(answer.status, 400, "{address} {name:?}");
            let error = error_text_of(&answer.last_line(), FailureKind::Other);
            assert!(error.starts_with("not the name of an item"), "{error}");
        }
        // A host that the server does not allow is refused at the gate.
        let other_site = server.request(
            "POST",
            address,
            &[
                ("Content-Type", "application/json"),
                ("Host", "evil.example"),
            ],
            valid.as_bytes(),
        );
        assert_eq!(other_site.status, 403, "{address}");
    }
    assert!(directory.join("notes.txt").exists());
    assert!(outer.join("outside.txt").exists());
    assert!(std::fs::read_dir(&trash)
        .expect("the stand-in Trash")
        .next()
        .is_none());
}

/// POST `/api/rename` with `body` as `application/json`.
fn rename_request(server: &TestServer, body: &serde_json::Value) -> common::TestAnswer {
    let headers = [("Content-Type", "application/json")];
    server.request("POST", "/api/rename", &headers, body.to_string().as_bytes())
}

#[test]
fn an_item_is_renamed_over_http() {
    let directory = common::fresh_directory("rename-http").real();
    std::fs::write(directory.join("notes.txt"), "the notes").expect("write a file");
    std::fs::write(directory.join("taken.txt"), "taken").expect("write a file");
    let server = TestServer::start();

    let body = serde_json::json!({
        "directory": text_of(&directory), "name": "notes.txt", "to": "my notes.txt"
    });
    let answer = rename_request(&server, &body);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Renamed { path } => assert_eq!(path.as_path(), directory.join("my notes.txt")),
        other => panic!("not renamed: {other:?}"),
    }
    assert!(!directory.join("notes.txt").exists());
    assert_eq!(
        std::fs::read_to_string(directory.join("my notes.txt")).expect("read it"),
        "the notes"
    );

    // A name that another item has is refused, in the worker's words, and nothing changes.
    let body = serde_json::json!({
        "directory": text_of(&directory), "name": "my notes.txt", "to": "taken.txt"
    });
    let answer = rename_request(&server, &body);
    assert_eq!(answer.status, 200);
    let error = error_text_of(&answer.last_line(), FailureKind::Other);
    assert!(
        error.starts_with("there is already an item called taken.txt in "),
        "{error}"
    );
    assert_eq!(
        std::fs::read_to_string(directory.join("taken.txt")).expect("read it"),
        "taken"
    );
    assert!(directory.join("my notes.txt").exists());
}

#[test]
fn nothing_is_renamed_for_a_request_that_is_not_the_commanders_own() {
    let outer = common::fresh_directory("rename-http-refused").real();
    let directory = outer.join("work");
    std::fs::create_dir_all(directory.join("sub")).expect("make a directory");
    std::fs::write(directory.join("notes.txt"), "x").expect("write a file");
    let server = TestServer::start();
    let valid = serde_json::json!({
        "directory": text_of(&directory), "name": "notes.txt", "to": "other.txt"
    });
    // Only a body of type application/json is a request; another site can send the others.
    for headers in [
        vec![("Content-Type", "text/plain")],
        vec![("Content-Type", "application/x-www-form-urlencoded")],
        vec![],
    ] {
        let answer = server.request(
            "POST",
            "/api/rename",
            &headers,
            valid.to_string().as_bytes(),
        );
        assert_eq!(answer.status, 400, "{headers:?}");
    }
    // A body that lacks one of the three.
    for body in [
        serde_json::json!({ "name": "notes.txt", "to": "other.txt" }),
        serde_json::json!({ "directory": text_of(&directory), "to": "other.txt" }),
        serde_json::json!({ "directory": text_of(&directory), "name": "notes.txt" }),
        serde_json::json!({ "directory": text_of(&directory), "name": "notes.txt", "to": 1 }),
    ] {
        let answer = rename_request(&server, &body);
        assert_eq!(answer.status, 400, "{body}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a directory, a name and a new name are required",
            "{body}"
        );
    }
    // A name that would reach outside the directory, as the old name or the new. An empty
    // name is a missing one.
    for bad in ["../other.txt", "sub/other.txt", "..", ".", ""] {
        for (name, to) in [("notes.txt", bad), (bad, "other.txt")] {
            let body =
                serde_json::json!({ "directory": text_of(&directory), "name": name, "to": to });
            let answer = rename_request(&server, &body);
            assert_eq!(answer.status, 400, "{name:?} to {to:?}");
            let error = error_text_of(&answer.last_line(), FailureKind::Other);
            let expected = if bad.is_empty() {
                "a directory, a name and a new name are required"
            } else {
                "not a name an item can have: "
            };
            assert!(error.starts_with(expected), "{error}");
        }
    }
    // A host that the server does not allow is refused at the gate.
    let other_site = server.request(
        "POST",
        "/api/rename",
        &[
            ("Content-Type", "application/json"),
            ("Host", "files.example"),
        ],
        valid.to_string().as_bytes(),
    );
    assert_eq!(other_site.status, 403);
    let mut names: Vec<_> = std::fs::read_dir(&directory)
        .expect("read the directory")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["notes.txt", "sub"]);
    assert_eq!(
        std::fs::read_dir(&outer).expect("read it").count(),
        1,
        "something appeared outside the directory"
    );
}

/// POST `/api/duplicate` with `body` as `application/json`.
fn duplicate_request(server: &TestServer, body: &serde_json::Value) -> common::TestAnswer {
    let headers = [("Content-Type", "application/json")];
    server.request(
        "POST",
        "/api/duplicate",
        &headers,
        body.to_string().as_bytes(),
    )
}

#[test]
fn a_directory_and_a_file_are_created_over_http() {
    let directory = common::fresh_directory("create-http").real();
    let server = TestServer::start();
    let place = text_of(&directory);

    let folder = serde_json::json!({ "directory": place, "name": "drafts", "kind": "directory" });
    let answer = post_json(&server, "/api/create", folder.clone(), &[]);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Created { path } => assert_eq!(path.as_path(), directory.join("drafts")),
        other => panic!("not created: {other:?}"),
    }
    assert!(directory.join("drafts").is_dir());

    let file = serde_json::json!({ "directory": place, "name": "notes.txt", "kind": "file" });
    let answer = post_json(&server, "/api/create", file, &[]);
    assert!(matches!(answer.last_line(), Line::Created { .. }));
    let made = std::fs::metadata(directory.join("notes.txt")).expect("the file is there");
    assert!(made.is_file());
    assert_eq!(made.len(), 0);

    // The same again: the name is taken, and the refusal comes in the worker's words.
    let answer = post_json(&server, "/api/create", folder, &[]);
    assert_eq!(answer.status, 200);
    let error = error_text_of(&answer.last_line(), FailureKind::Other);
    assert!(
        error.starts_with("there is already an item called drafts in "),
        "{error}"
    );
}

#[test]
fn nothing_is_created_for_a_request_that_is_not_the_commanders_own() {
    let outer = common::fresh_directory("create-http-refused").real();
    let directory = outer.join("work");
    std::fs::create_dir(&directory).expect("make a directory");
    let server = TestServer::start();
    let place = text_of(&directory);
    let valid = serde_json::json!({ "directory": place, "name": "notes.txt", "kind": "file" });
    // Only a body of type application/json is a request; another site can send the others.
    for headers in [
        vec![("Content-Type", "text/plain")],
        vec![("Content-Type", "application/x-www-form-urlencoded")],
        vec![],
    ] {
        let body = valid.to_string();
        let answer = server.request("POST", "/api/create", &headers, body.as_bytes());
        assert_eq!(answer.status, 400, "{headers:?}");
    }
    // A body that lacks one of the three, or names a kind there is none of.
    for body in [
        serde_json::json!({ "name": "notes.txt", "kind": "file" }),
        serde_json::json!({ "directory": place, "kind": "file" }),
        serde_json::json!({ "directory": place, "name": "notes.txt" }),
        serde_json::json!({ "directory": place, "name": "notes.txt", "kind": "link" }),
    ] {
        let answer = post_json(&server, "/api/create", body.clone(), &[]);
        assert_eq!(answer.status, 400, "{body}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a directory, a name and a kind, \"directory\" or \"file\", are required",
            "{body}"
        );
    }
    // A name that would put the new item outside the directory.
    for name in ["../escaped.txt", "sub/inside.txt", "..", ""] {
        let body = serde_json::json!({ "directory": place, "name": name, "kind": "file" });
        let answer = post_json(&server, "/api/create", body, &[]);
        assert_eq!(answer.status, 400, "{name:?}");
    }
    // A host that is not one the server allows is refused at the gate.
    let other_site = post_json(&server, "/api/create", valid, &[("Host", "evil.example")]);
    assert_eq!(other_site.status, 403);
    // Nothing was made: not in the directory, and not beside it.
    let count_in = |place: &Path| std::fs::read_dir(place).expect("read it").count();
    assert_eq!(count_in(&directory), 0);
    assert_eq!(count_in(&outer), 1);
}

#[test]
fn a_symlink_is_made_over_http_and_only_for_a_request_that_says_everything() {
    let outer = common::fresh_directory("symlink-http").real();
    let (from, to) = (outer.join("from"), outer.join("to"));
    std::fs::create_dir(&from).expect("make a directory");
    std::fs::create_dir(&to).expect("make a directory");
    std::fs::write(from.join("notes.txt"), "the notes").expect("write a file");
    let server = TestServer::start();
    let valid = serde_json::json!({
        "directory": text_of(&from), "name": "notes.txt",
        "in": text_of(&to), "to": "notes.txt", "target": "relative",
    });

    // Without one of the five, with a target there is none of, or a name that is a path.
    let mut refused = Vec::new();
    for field in ["directory", "name", "in", "to", "target"] {
        let mut body = valid.clone();
        body.as_object_mut().expect("an object").remove(field);
        refused.push(body);
    }
    for (field, value) in [
        ("target", "hard"),
        ("to", "../x"),
        ("name", "a/b"),
        ("in", "to"),
    ] {
        let mut body = valid.clone();
        body[field] = value.into();
        refused.push(body);
    }
    for body in refused {
        let answer = post_json(&server, "/api/symlink", body.clone(), &[]);
        assert_eq!(answer.status, 400, "{body}");
    }
    let headers = [("Content-Type", "text/plain")];
    let answer = server.request(
        "POST",
        "/api/symlink",
        &headers,
        valid.to_string().as_bytes(),
    );
    assert_eq!(answer.status, 400);
    let other_site = post_json(
        &server,
        "/api/symlink",
        valid.clone(),
        &[("Host", "evil.example")],
    );
    assert_eq!(other_site.status, 403);
    assert_eq!(std::fs::read_dir(&to).expect("read it").count(), 0);

    let answer = post_json(&server, "/api/symlink", valid, &[]);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Created { path } => assert_eq!(path.as_path(), to.join("notes.txt")),
        other => panic!("not made: {other:?}"),
    }
    let leads_to = std::fs::read_link(to.join("notes.txt")).expect("a link");
    assert_eq!(leads_to, Path::new("../from/notes.txt"));
}

#[test]
fn an_item_is_duplicated_over_http() {
    let directory = common::fresh_directory("duplicate-http").real();
    std::fs::create_dir_all(directory.join("folder/sub")).expect("make a directory");
    std::fs::write(directory.join("folder/sub/inside.txt"), "inside").expect("write a file");
    let server = TestServer::start();

    let body = serde_json::json!({
        "directory": text_of(&directory), "name": "folder", "to": "folder copy"
    });
    let answer = duplicate_request(&server, &body);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Duplicated { path } => assert_eq!(path.as_path(), directory.join("folder copy")),
        other => panic!("not duplicated: {other:?}"),
    }
    for folder in ["folder", "folder copy"] {
        assert_eq!(
            std::fs::read_to_string(directory.join(folder).join("sub/inside.txt"))
                .expect("read it"),
            "inside",
            "{folder}"
        );
    }

    // The same again: the name is taken, and the refusal comes in the worker's words.
    let answer = duplicate_request(&server, &body);
    assert_eq!(answer.status, 200);
    let error = error_text_of(&answer.last_line(), FailureKind::Other);
    assert!(
        error.starts_with("there is already an item called folder copy in "),
        "{error}"
    );
}

#[test]
fn nothing_is_duplicated_for_a_request_that_is_not_the_commanders_own() {
    let outer = common::fresh_directory("duplicate-http-refused").real();
    let directory = outer.join("work");
    std::fs::create_dir_all(directory.join("sub")).expect("make a directory");
    std::fs::write(directory.join("notes.txt"), "x").expect("write a file");
    let server = TestServer::start();
    let valid = serde_json::json!({
        "directory": text_of(&directory), "name": "notes.txt", "to": "notes copy.txt"
    });
    // Only a body of type application/json is a request; another site can send the others.
    for headers in [
        vec![("Content-Type", "text/plain")],
        vec![("Content-Type", "application/x-www-form-urlencoded")],
        vec![],
    ] {
        let body = valid.to_string();
        let answer = server.request("POST", "/api/duplicate", &headers, body.as_bytes());
        assert_eq!(answer.status, 400, "{headers:?}");
    }
    // A body that lacks one of the three.
    for body in [
        serde_json::json!({ "name": "notes.txt", "to": "notes copy.txt" }),
        serde_json::json!({ "directory": text_of(&directory), "to": "notes copy.txt" }),
        serde_json::json!({ "directory": text_of(&directory), "name": "notes.txt" }),
    ] {
        let answer = duplicate_request(&server, &body);
        assert_eq!(answer.status, 400, "{body}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a directory, a name and a new name are required",
            "{body}"
        );
    }
    // A name that would put the copy outside the directory, or take the item from outside.
    for bad in ["../copy.txt", "sub/copy.txt", "..", "."] {
        for (name, to) in [("notes.txt", bad), (bad, "copy.txt")] {
            let body =
                serde_json::json!({ "directory": text_of(&directory), "name": name, "to": to });
            let answer = duplicate_request(&server, &body);
            assert_eq!(answer.status, 400, "{name:?} to {to:?}");
            let error = error_text_of(&answer.last_line(), FailureKind::Other);
            assert!(
                error.starts_with("not a name an item can have: "),
                "{error}"
            );
        }
    }
    // A host that the server does not allow is refused at the gate.
    let other_site = server.request(
        "POST",
        "/api/duplicate",
        &[
            ("Content-Type", "application/json"),
            ("Host", "files.example"),
        ],
        valid.to_string().as_bytes(),
    );
    assert_eq!(other_site.status, 403);
    let mut names: Vec<_> = std::fs::read_dir(&directory)
        .expect("read the directory")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["notes.txt", "sub"]);
    assert_eq!(
        std::fs::read_dir(&outer).expect("read it").count(),
        1,
        "something appeared outside the directory"
    );
}

/// POST `body` as `application/json` to `address`.
fn posted_json(server: &TestServer, address: &str, body: &serde_json::Value) -> common::TestAnswer {
    let headers = [("Content-Type", "application/json")];
    server.request("POST", address, &headers, body.to_string().as_bytes())
}

#[test]
fn items_are_surveyed_and_then_copied_over_http() {
    let outer = common::fresh_directory("transfer-http").real();
    let (work, other) = (outer.join("work"), outer.join("other"));
    std::fs::create_dir_all(work.join("folder/sub")).expect("make a directory");
    std::fs::create_dir_all(&other).expect("make a directory");
    std::fs::write(work.join("folder/sub/inside.txt"), "inside").expect("write a file");
    std::fs::write(work.join("notes.txt"), "the notes").expect("write a file");
    let server = TestServer::start();
    let body = serde_json::json!({
        "directory": text_of(&work), "names": ["folder", "notes.txt"],
        "to": text_of(&other), "move": false
    });

    // The survey reads, and changes nothing.
    let answer = posted_json(&server, "/api/survey", &body);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Survey {
            directories,
            files,
            bytes,
            by_renaming,
            refused,
            ..
        } => {
            assert_eq!((directories, files, bytes), (2, 2, 15));
            assert!(!by_renaming);
            assert!(refused.is_empty(), "{refused:?}");
        }
        other => panic!("no survey: {other:?}"),
    }
    assert_eq!(std::fs::read_dir(&other).expect("read it").count(), 0);

    let answer = posted_json(&server, "/api/transfer", &body);
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer.last_line(),
        Line::Transferred {
            done: 2,
            kept: Vec::new()
        }
    );
    for directory in [&work, &other] {
        assert_eq!(
            std::fs::read_to_string(directory.join("folder/sub/inside.txt")).expect("read it"),
            "inside"
        );
        assert_eq!(
            std::fs::read_to_string(directory.join("notes.txt")).expect("read it"),
            "the notes"
        );
    }

    // The same again: the names are taken, and nothing is copied.
    let answer = posted_json(&server, "/api/transfer", &body);
    assert_eq!(answer.status, 200);
    assert_eq!(
        error_text_of(&answer.last_line(), FailureKind::Other),
        "nothing is copied: the destination already has items of these 2 names"
    );

    // A move of what is left, on the one disk: a renaming.
    std::fs::write(work.join("more.txt"), "more").expect("write a file");
    let body = serde_json::json!({
        "directory": text_of(&work), "names": ["more.txt"], "to": text_of(&other), "move": true
    });
    let answer = posted_json(&server, "/api/transfer", &body);
    assert_eq!(
        answer.last_line(),
        Line::Transferred {
            done: 1,
            kept: Vec::new()
        }
    );
    assert!(!work.join("more.txt").exists());
    assert_eq!(
        std::fs::read_to_string(other.join("more.txt")).expect("read it"),
        "more"
    );
}

#[test]
fn nothing_is_copied_for_a_request_that_is_not_the_commanders_own() {
    let outer = common::fresh_directory("transfer-http-refused").real();
    let (work, other) = (outer.join("work"), outer.join("other"));
    std::fs::create_dir_all(work.join("sub")).expect("make a directory");
    std::fs::create_dir_all(&other).expect("make a directory");
    std::fs::write(work.join("notes.txt"), "x").expect("write a file");
    let server = TestServer::start();
    let valid = serde_json::json!({
        "directory": text_of(&work), "names": ["notes.txt"], "to": text_of(&other), "move": true
    });
    for address in ["/api/survey", "/api/transfer"] {
        // Only a body of type application/json is a request; another site can send the others.
        for headers in [
            vec![("Content-Type", "text/plain")],
            vec![("Content-Type", "application/x-www-form-urlencoded")],
            vec![],
        ] {
            let body = valid.to_string();
            let answer = server.request("POST", address, &headers, body.as_bytes());
            assert_eq!(answer.status, 400, "{address} {headers:?}");
        }
        // A body that lacks one of the four, or says it in another way than asked.
        for body in [
            serde_json::json!({ "names": ["notes.txt"], "to": text_of(&other), "move": true }),
            serde_json::json!({ "directory": text_of(&work), "to": text_of(&other), "move": true }),
            serde_json::json!({ "directory": text_of(&work), "names": [], "to": text_of(&other), "move": true }),
            serde_json::json!({ "directory": text_of(&work), "names": ["notes.txt"], "move": true }),
            serde_json::json!({ "directory": text_of(&work), "names": ["notes.txt"], "to": text_of(&other) }),
            serde_json::json!({ "directory": text_of(&work), "names": ["notes.txt"], "to": text_of(&other), "move": "yes" }),
        ] {
            let answer = posted_json(&server, address, &body);
            assert_eq!(answer.status, 400, "{address} {body}");
            assert_eq!(
                error_text_of(&answer.last_line(), FailureKind::Other),
                "a directory, names, a destination and whether to move are required",
                "{address} {body}"
            );
        }
        // A name that would take an item from outside the directory.
        for bad in ["../work/notes.txt", "sub/../notes.txt", "..", "."] {
            let body = serde_json::json!({
                "directory": text_of(&work), "names": [bad], "to": text_of(&other), "move": true
            });
            let answer = posted_json(&server, address, &body);
            assert_eq!(answer.status, 400, "{address} {bad:?}");
        }
        // A host that the server does not allow is refused at the gate.
        let other_site = server.request(
            "POST",
            address,
            &[
                ("Content-Type", "application/json"),
                ("Host", "files.example"),
            ],
            valid.to_string().as_bytes(),
        );
        assert_eq!(other_site.status, 403, "{address}");
    }
    assert!(work.join("notes.txt").exists());
    assert_eq!(std::fs::read_dir(&other).expect("read it").count(), 0);
}

#[test]
fn following_needs_a_path() {
    let server = TestServer::start();
    for address in ["/api/follow", "/api/follow?path="] {
        let answer = server.get(address);
        assert_eq!(answer.status, 400, "{address}");
        assert_eq!(
            error_text_of(&answer.last_line(), FailureKind::Other),
            "a path is required",
            "{address}"
        );
    }
}

#[test]
fn a_file_is_followed_over_http_until_the_request_is_closed() {
    let directory = common::fresh_directory("followed-over-http");
    let log = directory.join("app.log");
    std::fs::write(&log, "one\n").expect("write the log");
    let server = TestServer::start();

    let mut answer = server.open(&format!("/api/follow?path={}", encoded(text_of(&log))));
    assert_eq!(answer.status(), 200);
    // The text of the next step that has bytes; the steps without are passed over, and so
    // is a line that says the server waits.
    let next_text = |answer: &mut common::OpenAnswer| -> String {
        for _ in 0..50 {
            match answer.next_line(Duration::from_secs(5)) {
                Some(Line::Followed { data, .. }) if !data.as_str().is_empty() => {
                    return data.as_str().to_string();
                }
                Some(Line::Followed { .. }) | Some(Line::Waiting { .. }) => {}
                other => panic!("expected a step of the following, got {other:?}"),
            }
        }
        panic!("the following told nothing");
    };
    // "one\n" and "two\n" in base64.
    assert_eq!(next_text(&mut answer), "b25lCg==");
    let mut opened = std::fs::OpenOptions::new()
        .append(true)
        .open(&log)
        .expect("open the log");
    std::io::Write::write_all(&mut opened, b"two\n").expect("add a line");
    assert_eq!(next_text(&mut answer), "dHdvCg==");

    // One worker does the following, and it ends with the request.
    assert_eq!(children_of(server.process_id()).len(), 1);
    answer.close();
    assert!(
        eventually(Duration::from_secs(5), || children_of(server.process_id())
            .is_empty()),
        "the worker outlived its request"
    );
}

#[test]
fn a_file_is_read_as_text_and_saved_over_http() {
    let directory = common::fresh_directory("edit-http").real();
    let file = directory.join("notes.txt");
    std::fs::write(&file, "as it was\n").expect("write a file");
    let server = TestServer::start();

    let answer = server.get(&format!("/api/text?path={}", text_of(&file)));
    assert_eq!(answer.status, 200);
    let version = match answer.last_line() {
        Line::Text { text, version, .. } => {
            assert_eq!(text, "as it was\n");
            version
        }
        other => panic!("not a text: {other:?}"),
    };

    // The version goes back as it came, and the save answers with the next one.
    let body = serde_json::json!({
        "path": text_of(&file), "text": "as it is now \u{e9}\n", "expected": version
    });
    let answer = post_json(&server, "/api/save", body.clone(), &[]);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Saved {
            path,
            version: next,
            ..
        } => {
            assert_eq!(path.as_path(), file);
            assert_ne!(next, version);
        }
        other => panic!("not saved: {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(&file).expect("read it"),
        "as it is now \u{e9}\n"
    );

    // The same request again expects a version that the file is not any more.
    let answer = post_json(&server, "/api/save", body, &[]);
    assert_eq!(answer.status, 200);
    let error = error_text_of(&answer.last_line(), FailureKind::ChangedMeanwhile);
    assert!(
        error.ends_with("it was changed on the disk after it was opened"),
        "{error}"
    );

    // Without a version, and with null for one, the text is written whatever is there; an
    // empty text empties the file.
    let body = serde_json::json!({ "path": text_of(&file), "text": "anyway\n" });
    assert!(matches!(
        post_json(&server, "/api/save", body, &[]).last_line(),
        Line::Saved { .. }
    ));
    assert_eq!(std::fs::read_to_string(&file).expect("read it"), "anyway\n");
    let body = serde_json::json!({ "path": text_of(&file), "text": "", "expected": null });
    assert!(matches!(
        post_json(&server, "/api/save", body, &[]).last_line(),
        Line::Saved { .. }
    ));
    assert_eq!(std::fs::read_to_string(&file).expect("read it"), "");
}

#[test]
fn a_save_needs_a_path_and_a_text_and_is_the_commanders_own_request() {
    let directory = common::fresh_directory("edit-http-refused").real();
    let file = directory.join("notes.txt");
    std::fs::write(&file, "as it was\n").expect("write a file");
    let server = TestServer::start();
    let refused = |answer: &common::TestAnswer, with: &str| {
        assert_eq!(answer.status, 400);
        assert_eq!(error_text_of(&answer.last_line(), FailureKind::Other), with);
    };

    // What is missing, or is not what it must be.
    let required = "a path and a text are required";
    for body in [
        serde_json::json!({ "text": "x" }),
        serde_json::json!({ "path": text_of(&file) }),
        serde_json::json!({ "path": text_of(&file), "text": 7 }),
        serde_json::json!({ "path": "", "text": "x" }),
    ] {
        refused(&post_json(&server, "/api/save", body, &[]), required);
    }
    let body = serde_json::json!({ "path": text_of(&file), "text": "x", "expected": "yesterday" });
    refused(
        &post_json(&server, "/api/save", body, &[]),
        "expected must be a version: a size, and the seconds and nanoseconds of a time",
    );

    // A form's POST, which a page of another site could send, is not read, and a GET changes
    // nothing.
    let body = serde_json::json!({ "path": text_of(&file), "text": "x" }).to_string();
    let headers = [("Content-Type", "text/plain")];
    let answer = server.request("POST", "/api/save", &headers, body.as_bytes());
    assert_eq!(answer.status, 400);
    assert_eq!(server.get("/api/save").status, 405);
    assert_eq!(
        std::fs::read_to_string(&file).expect("read it"),
        "as it was\n"
    );

    // Reading a text needs a path, and takes no POST.
    refused(&server.get("/api/text"), "a path is required");
    refused(&server.get("/api/text?path="), "a path is required");
    assert_eq!(
        post_json(&server, "/api/text", serde_json::json!({}), &[]).status,
        405
    );
}

#[test]
fn a_text_as_long_as_is_edited_is_saved_over_http() {
    let directory = common::fresh_directory("edit-http-large").real();
    let file = directory.join("large.txt");
    std::fs::write(&file, "").expect("write a file");
    let server = TestServer::start();
    // Quotation marks take two bytes each in JSON, so the body is twice the text.
    let text = "\"".repeat(commander::protocol::MAX_EDITED as usize);
    let body = serde_json::json!({ "path": text_of(&file), "text": text });
    let answer = post_json(&server, "/api/save", body, &[]);
    assert_eq!(answer.status, 200);
    assert!(
        matches!(answer.last_line(), Line::Saved { .. }),
        "{:?}",
        answer.last_line()
    );
    assert_eq!(
        std::fs::metadata(&file).expect("the file").len(),
        commander::protocol::MAX_EDITED
    );
}

#[test]
fn bytes_of_a_file_are_written_over_http() {
    let directory = common::fresh_directory("patch-http").real();
    let file = directory.join("data.bin");
    std::fs::write(&file, b"0123456789").expect("write a file");
    let server = TestServer::start();

    // A part says which version of the file it is of, and the save sends it back.
    let answer = server.get(&format!("/api/file?path={}&offset=0", text_of(&file)));
    let version = match answer.last_line() {
        Line::FilePart { version, .. } => version,
        other => panic!("not a file part: {other:?}"),
    };
    let body = serde_json::json!({
        "path": text_of(&file),
        "changes": [{ "offset": 1, "bytes": [65, 66] }, { "offset": 9, "bytes": [255] }],
        "expected": version,
    });
    let answer = post_json(&server, "/api/patch", body.clone(), &[]);
    assert_eq!(answer.status, 200);
    assert!(
        matches!(answer.last_line(), Line::Saved { .. }),
        "{:?}",
        answer.last_line()
    );
    assert_eq!(std::fs::read(&file).expect("read it"), b"0AB345678\xff");

    // The same request again expects a version that the file is not any more.
    let answer = post_json(&server, "/api/patch", body, &[]);
    assert_eq!(answer.status, 200);
    let error = error_text_of(&answer.last_line(), FailureKind::ChangedMeanwhile);
    assert!(
        error.ends_with("it was changed on the disk after it was opened"),
        "{error}"
    );
    assert_eq!(std::fs::read(&file).expect("read it"), b"0AB345678\xff");
}

#[test]
fn a_patch_needs_a_path_and_changes_of_bytes() {
    let directory = common::fresh_directory("patch-http-refused").real();
    let file = directory.join("data.bin");
    std::fs::write(&file, b"0123456789").expect("write a file");
    let server = TestServer::start();
    let refused = |body: serde_json::Value, with: &str| {
        let answer = post_json(&server, "/api/patch", body, &[]);
        assert_eq!(answer.status, 400);
        assert_eq!(error_text_of(&answer.last_line(), FailureKind::Other), with);
    };

    let required = "a path and changes are required";
    refused(serde_json::json!({ "changes": [] }), required);
    refused(serde_json::json!({ "path": text_of(&file) }), required);
    // A byte is a number from 0 to 255, and a change has a place.
    let malformed =
        "changes must be a list, each with an offset and its bytes as numbers from 0 to 255";
    for changes in [
        serde_json::json!("AB"),
        serde_json::json!([{ "offset": 0, "bytes": [256] }]),
        serde_json::json!([{ "offset": 0, "bytes": "AB" }]),
        serde_json::json!([{ "offset": -1, "bytes": [1] }]),
        serde_json::json!([{ "bytes": [1] }]),
    ] {
        refused(
            serde_json::json!({ "path": text_of(&file), "changes": changes }),
            malformed,
        );
    }
    assert_eq!(server.get("/api/patch").status, 405);
    assert_eq!(std::fs::read(&file).expect("read it"), b"0123456789");
}

/// The address that uploads a file called `name` into `directory`.
fn upload_address(directory: &Path, name: &str) -> String {
    format!(
        "/api/upload?directory={}&name={}",
        encoded(text_of(directory)),
        encoded(name)
    )
}

/// Uploads `content` as a file called `name` into `directory`.
fn upload(server: &TestServer, directory: &Path, name: &str, content: &[u8]) -> common::TestAnswer {
    let headers = [("Content-Type", "application/octet-stream")];
    server.request("POST", &upload_address(directory, name), &headers, content)
}

#[test]
fn a_file_is_uploaded_over_http() {
    let directory = common::fresh_directory("upload-http").real();
    let server = TestServer::start();
    // Several pieces, and every value a byte can have.
    let content: Vec<u8> = (0..1_500_000u32).map(|index| (index % 256) as u8).collect();

    let answer = upload(&server, &directory, "my photo \u{e9}.jpg", &content);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Received { path } => {
            assert_eq!(path.as_path(), directory.join("my photo \u{e9}.jpg"))
        }
        other => panic!("not received: {other:?}"),
    }
    assert_eq!(
        std::fs::read(directory.join("my photo \u{e9}.jpg")).expect("the file is there"),
        content
    );

    // A file without content: its length is said all the same, as a browser says it.
    let empty = [
        ("Content-Type", "application/octet-stream"),
        ("Content-Length", "0"),
    ];
    let address = upload_address(&directory, "empty.txt");
    let answer = server.request("POST", &address, &empty, b"");
    assert!(matches!(answer.last_line(), Line::Received { .. }));
    assert_eq!(std::fs::read(directory.join("empty.txt")).unwrap(), b"");

    // The same name again: the refusal comes in the worker's words, after the whole body
    // was read, and what is there stays.
    let answer = upload(
        &server,
        &directory,
        "my photo \u{e9}.jpg",
        &content[..1_000_000],
    );
    assert_eq!(answer.status, 200);
    let error = error_text_of(&answer.last_line(), FailureKind::Other);
    assert!(
        error.starts_with("there is already an item called my photo \u{e9}.jpg in "),
        "{error}"
    );
    assert_eq!(
        std::fs::metadata(directory.join("my photo \u{e9}.jpg"))
            .unwrap()
            .len(),
        content.len() as u64
    );
}

#[test]
fn nothing_is_uploaded_for_a_request_that_is_not_the_commanders_own() {
    let directory = common::fresh_directory("upload-http-refused").real();
    let server = TestServer::start();
    let address = upload_address(&directory, "notes.txt");

    // Only a body of type application/octet-stream is an upload; another site can send
    // the types a form has without asking first.
    for headers in [
        vec![("Content-Type", "text/plain")],
        vec![("Content-Type", "multipart/form-data; boundary=x")],
        vec![("Content-Type", "application/x-www-form-urlencoded")],
        vec![],
    ] {
        let answer = server.request("POST", &address, &headers, b"hello");
        assert_eq!(answer.status, 400, "{headers:?}");
    }
    let content = [("Content-Type", "application/octet-stream")];
    // An address that lacks the directory or the name, or names more than one name.
    let place = encoded(text_of(&directory));
    for address in [
        "/api/upload?name=notes.txt".to_string(),
        format!("/api/upload?directory={place}"),
        format!("/api/upload?directory={place}&name="),
        format!("/api/upload?directory={place}&name=..%2Fnotes.txt"),
        format!("/api/upload?directory={place}&name=a%2Fb"),
        format!("/api/upload?directory={place}&name=.."),
    ] {
        let answer = server.request("POST", &address, &content, b"hello");
        assert_eq!(answer.status, 400, "{address}");
    }
    // A body that does not say how long it is.
    let answer = server.request("POST", &address, &content, b"");
    assert_eq!(answer.status, 400);
    // A request from another site.
    let from_elsewhere = [
        ("Content-Type", "application/octet-stream"),
        ("Sec-Fetch-Site", "cross-site"),
    ];
    let answer = server.request("POST", &address, &from_elsewhere, b"hello");
    assert_eq!(answer.status, 403);
    assert_eq!(std::fs::read_dir(&*directory).unwrap().count(), 0);
}

#[test]
fn an_upload_whose_request_closes_leaves_nothing() {
    use std::io::Write;

    let directory = common::fresh_directory("upload-http-closed").real();
    let server = TestServer::start();
    let head = format!(
        "POST {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
         Content-Type: application/octet-stream\r\nContent-Length: 5000000\r\n\r\n",
        upload_address(&directory, "video.mov")
    );
    let mut stream =
        std::os::unix::net::UnixStream::connect(server.socket_path()).expect("connect");
    stream.write_all(head.as_bytes()).expect("write the head");
    stream
        .write_all(&vec![7; 600_000])
        .expect("write a part of the body");
    // The unfinished file is there while the upload goes on.
    assert!(eventually(Duration::from_secs(5), || directory
        .join("video.mov.partial")
        .exists()));
    drop(stream);
    assert!(eventually(Duration::from_secs(5), || {
        std::fs::read_dir(&*directory).unwrap().count() == 0
    }));
}

#[test]
fn a_download_is_the_file_with_the_name_to_save_it_under() {
    let directory = common::fresh_directory("download-http");
    std::fs::write(directory.join("my notes \u{e9}.txt"), "hello\n").expect("write the file");
    let server = TestServer::start();
    let address = format!(
        "{}/{}",
        files_address("", &directory),
        encoded("my notes \u{e9}.txt")
    );

    let shown = server.get(&address);
    assert_eq!(shown.status, 200);
    assert_eq!(shown.header("content-disposition"), None);

    let saved = server.get(&format!("{address}?download"));
    assert_eq!(saved.status, 200);
    assert_eq!(
        saved.header("content-disposition"),
        Some("attachment; filename*=UTF-8''my%20notes%20%C3%A9.txt")
    );
    assert_eq!(saved.text(), "hello\n");
}

/// What `/api/downloads` says about the downloads with these tokens.
fn downloads_told(server: &TestServer, tokens: &str) -> Vec<Download> {
    let answer = server.get(&format!("/api/downloads?tokens={tokens}"));
    assert_eq!(answer.status, 200, "{}", answer.text());
    match answer.last_line() {
        Line::Downloads { downloads } => downloads,
        other => panic!("not a line about downloads: {other:?}"),
    }
}

#[test]
fn a_download_with_a_token_is_followed() {
    const TOKEN: &str = "0123456789abcdef0123456789abcdef";
    const NEVER_ASKED: &str = "ffffffffffffffffffffffffffffffff";
    const OF_NO_FILE: &str = "00000000000000000000000000000000";
    let directory = common::fresh_directory("download-followed");
    std::fs::write(directory.join("data.bin"), vec![7; 9000]).expect("write the file");
    let server = TestServer::start();
    let address = format!("{}/data.bin", files_address("", &directory));

    // Before the browser asks for the file, nothing is known of the download.
    assert_eq!(downloads_told(&server, TOKEN), Vec::new());
    // A download without a token is not followed.
    assert_eq!(server.get(&format!("{address}?download")).status, 200);
    assert_eq!(downloads_told(&server, TOKEN), Vec::new());

    let saved = server.get(&format!("{address}?download={TOKEN}"));
    assert_eq!(saved.status, 200);
    assert_eq!(
        saved.header("content-disposition"),
        Some("attachment; filename*=UTF-8''data.bin")
    );
    assert_eq!(saved.body.len(), 9000);

    // A file that is not there is a download that broke, with the reason.
    let missing = format!("{}/gone.bin", files_address("", &directory));
    assert_eq!(
        server
            .get(&format!("{missing}?download={OF_NO_FILE}"))
            .status,
        400
    );

    let told = downloads_told(&server, &format!("{TOKEN},{NEVER_ASKED},{OF_NO_FILE}"));
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        told[0],
        Download {
            token: TOKEN.to_string(),
            sent: 9000,
            total: 9000,
            state: DownloadState::Whole,
        }
    );
    assert_eq!(told[1].token, OF_NO_FILE);
    assert_eq!((told[1].sent, told[1].total), (0, 0));
    assert!(
        matches!(&told[1].state, DownloadState::Broken { error } if error.contains("gone.bin")),
        "{:?}",
        told[1].state
    );
}

#[test]
fn asking_about_downloads_needs_tokens() {
    let server = TestServer::start();
    for address in [
        "/api/downloads",
        "/api/downloads?tokens=",
        "/api/downloads?tokens=short",
        "/api/downloads?tokens=0123456789abcdef,",
        "/api/downloads?tokens=0123456789ABCDEF",
        "/api/downloads?tokens=0123456789abcde%2F",
    ] {
        let answer = server.get(address);
        assert_eq!(answer.status, 400, "{address}");
        assert!(
            is_error_of(&answer.last_line(), FailureKind::Other),
            "{address}"
        );
    }
}

#[test]
fn a_download_the_browser_stops_taking_is_told_as_broken() {
    use std::io::{Read, Write};

    const TOKEN: &str = "abcdefabcdefabcdefabcdefabcdefab";
    const SIZE: u64 = 64 * 1024 * 1024;
    let directory = common::fresh_directory("download-broken");
    // A file of that size with nothing written to it takes no room on the disk.
    std::fs::File::create(directory.join("large.bin"))
        .and_then(|file| file.set_len(SIZE))
        .expect("make the file");
    let server = TestServer::start();
    let head = format!(
        "GET {}/large.bin?download={TOKEN} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        files_address("", &directory)
    );
    let mut stream =
        std::os::unix::net::UnixStream::connect(server.socket_path()).expect("connect");
    stream.write_all(head.as_bytes()).expect("write the head");
    // The first megabyte is taken, so the server has sent some pieces and waits with the next.
    let mut taken = vec![0u8; 1024 * 1024];
    stream.read_exact(&mut taken).expect("take the first bytes");

    // While the browser takes no more, the download stands where it is.
    assert!(eventually(Duration::from_secs(5), || {
        matches!(
            downloads_told(&server, TOKEN).as_slice(),
            [Download { sent, total: SIZE, state: DownloadState::Sending, .. }] if *sent > 0 && *sent < SIZE
        )
    }));
    drop(stream);
    assert!(eventually(Duration::from_secs(5), || {
        matches!(
            downloads_told(&server, TOKEN).as_slice(),
            [Download { sent, total: SIZE, state: DownloadState::Broken { error }, .. }]
                if *sent < SIZE && error == "the browser stopped taking it"
        )
    }));
}

#[test]
fn items_are_packed_and_unpacked_over_http() {
    let directory = common::fresh_directory("archive-http").real();
    std::fs::create_dir_all(directory.join("folder/sub")).expect("make a directory");
    std::fs::write(directory.join("folder/sub/inside.txt"), "inside").expect("write a file");
    let server = TestServer::start();
    let here = text_of(&directory);

    let body = serde_json::json!({"directory": here, "names": ["folder"], "to": "folder.tgz"});
    let answer = posted_json(&server, "/api/compress", &body);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Compressed { path, bytes } => {
            assert_eq!(path.as_path(), directory.join("folder.tgz"));
            assert!(bytes > 0);
        }
        other => panic!("not compressed: {other:?}"),
    }

    let body = serde_json::json!({"directory": here, "name": "folder.tgz", "to": "unpacked"});
    let answer = posted_json(&server, "/api/extract", &body);
    assert_eq!(answer.status, 200);
    match answer.last_line() {
        Line::Extracted { path } => assert_eq!(path.as_path(), directory.join("unpacked")),
        other => panic!("not extracted: {other:?}"),
    }
    assert_eq!(
        std::fs::read_to_string(directory.join("unpacked/sub/inside.txt")).expect("read it"),
        "inside"
    );

    // The same again: the name is taken, and the refusal comes in the worker's words.
    let answer = posted_json(&server, "/api/extract", &body);
    assert_eq!(answer.status, 200);
    let error = error_text_of(&answer.last_line(), FailureKind::Other);
    assert!(
        error.starts_with("there is already an item called unpacked in "),
        "{error}"
    );

    // A body that does not say what is asked for, or names what is outside the directory.
    for (address, body) in [
        (
            "/api/extract",
            serde_json::json!({"directory": here, "name": "folder.tgz"}),
        ),
        (
            "/api/extract",
            serde_json::json!({"directory": here, "name": "../folder.tgz", "to": "x"}),
        ),
        (
            "/api/extract",
            serde_json::json!({"directory": here, "name": "folder.tgz", "to": "a/x"}),
        ),
        (
            "/api/compress",
            serde_json::json!({"directory": here, "names": ["folder"]}),
        ),
        (
            "/api/compress",
            serde_json::json!({"directory": here, "names": [], "to": "x.zip"}),
        ),
        (
            "/api/compress",
            serde_json::json!({"directory": here, "names": ["../folder"], "to": "x.zip"}),
        ),
        (
            "/api/compress",
            serde_json::json!({"directory": here, "names": ["folder"], "to": "a/x.zip"}),
        ),
    ] {
        let answer = posted_json(&server, address, &body);
        assert_eq!(answer.status, 400, "{address} {body}");
    }
    let mut names: Vec<_> = std::fs::read_dir(&*directory)
        .expect("read the directory")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["folder", "folder.tgz", "unpacked"]);
}
