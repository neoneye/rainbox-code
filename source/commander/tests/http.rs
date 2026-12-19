//! The server, run for real: the page, its files, and how it listens and ends.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use common::{is_alive, run_serve_to_end, SocketPlace, TestServer};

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
        assert!(!line.eq_ignore_ascii_case("connection: close"), "{line}");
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
fn files_are_only_for_an_allowed_browser() {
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
    let answer = server.get("/api/run");
    assert_eq!(answer.status, 405);
    assert_eq!(answer.header("allow"), Some("POST"));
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
    let _ = std::fs::remove_dir_all(&directory);
}
