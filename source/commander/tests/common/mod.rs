//! Helpers shared by the integration tests: scratch directories, a running worker, and a
//! running server with a small HTTP client for it.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use commander::protocol::{Line, Operation};

/// A directory made for one test. It is removed, with everything in it, when this is dropped,
/// which happens also when the test fails. It stands for its path wherever a `Path` is taken.
pub struct TestDirectory {
    path: PathBuf,
}

impl TestDirectory {
    /// An empty directory at `path`; one that is already there is removed first.
    fn fresh_at(path: PathBuf) -> TestDirectory {
        if path.exists() {
            let _ = std::fs::remove_dir_all(&path);
        }
        std::fs::create_dir_all(&path).expect("create the test directory");
        TestDirectory { path }
    }

    /// The same directory, named by its real path, with every link resolved, as a worker
    /// that follows links names it.
    pub fn real(self) -> TestDirectory {
        let real_path = self.path.canonicalize().expect("a real path");
        let mut directory = self;
        directory.path = real_path;
        directory
    }
}

impl std::ops::Deref for TestDirectory {
    type Target = Path;

    /// The directory's path.
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TestDirectory {
    /// The directory's path.
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDirectory {
    /// Removes the directory and what is in it.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// An empty directory under the system's temporary directory, named for the test, removed when
/// what is given is dropped; one that is already there is removed first. The process id is in
/// the name, so two runs of the suite at once do not meet.
pub fn fresh_directory(test_name: &str) -> TestDirectory {
    TestDirectory::fresh_at(
        std::env::temp_dir().join(format!("commander-test-{}-{test_name}", std::process::id())),
    )
}

/// Runs the worker with `input` as its standard input; gives its lines and exit code.
pub fn run_worker_with_input(input: &[u8]) -> (Vec<Line>, Option<i32>) {
    run_worker_with_input_and_environment(input, &[])
}

/// The same, with `environment` added to the worker's own.
pub fn run_worker_with_input_and_environment(
    input: &[u8],
    environment: &[(&str, &str)],
) -> (Vec<Line>, Option<i32>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_commander"))
        .arg("worker")
        .envs(environment.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start the worker");
    child
        .stdin
        .take()
        .expect("worker standard input")
        .write_all(input)
        .expect("write the operation");
    let output = child.wait_with_output().expect("wait for the worker");
    let text = String::from_utf8(output.stdout).expect("worker output is text");
    let lines = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line of the protocol"))
        .collect();
    (lines, output.status.code())
}

/// Runs the worker on one operation and gives the lines it wrote.
pub fn run_worker(operation: &Operation) -> Vec<Line> {
    let mut input = serde_json::to_vec(operation).expect("serialize the operation");
    input.push(b'\n');
    run_worker_with_input(&input).0
}

/// Runs the worker on one operation with `environment` added to its own, and gives the lines
/// it wrote.
pub fn run_worker_with_environment(
    operation: &Operation,
    environment: &[(&str, &str)],
) -> Vec<Line> {
    let mut input = serde_json::to_vec(operation).expect("serialize the operation");
    input.push(b'\n');
    run_worker_with_input_and_environment(&input, environment).0
}

/// Runs the worker on one operation and gives its first line and every byte after it.
pub fn run_worker_for_bytes(operation: &Operation) -> (Line, Vec<u8>) {
    let mut input = serde_json::to_vec(operation).expect("serialize the operation");
    input.push(b'\n');
    let mut child = Command::new(env!("CARGO_BIN_EXE_commander"))
        .arg("worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start the worker");
    child
        .stdin
        .take()
        .expect("worker standard input")
        .write_all(&input)
        .expect("write the operation");
    let output = child
        .wait_with_output()
        .expect("wait for the worker")
        .stdout;
    let cut = output
        .iter()
        .position(|&byte| byte == b'\n')
        .expect("a first line");
    let line = serde_json::from_slice(&output[..cut]).expect("a line of the protocol");
    (line, output[cut + 1..].to_vec())
}

/// A place for a server's socket: a fresh directory, or a short one under `/tmp` when the
/// socket's path would be longer than a Unix socket's path may be. Drop removes the directory.
pub struct SocketPlace {
    /// The directory, removed when the place is dropped.
    _directory: TestDirectory,
    /// The socket's path inside it.
    path: PathBuf,
}

/// Counts socket places, so each one in a run has a name of its own.
static SOCKET_PLACES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl SocketPlace {
    /// A place named for `test_name`, with no socket in it yet.
    pub fn new(test_name: &str) -> SocketPlace {
        let number = SOCKET_PLACES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let directory = fresh_directory(&format!("{test_name}-{number}"));
        let path = directory.join("commander.sock");
        if path.as_os_str().len() <= 100 {
            return SocketPlace {
                _directory: directory,
                path,
            };
        }
        drop(directory);
        let directory = TestDirectory::fresh_at(PathBuf::from(format!(
            "/tmp/cmd-{}-{number}",
            std::process::id()
        )));
        let path = directory.join("s.sock");
        SocketPlace {
            _directory: directory,
            path,
        }
    }

    /// The socket's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The socket's path as text, for the command line.
    pub fn path_text(&self) -> &str {
        self.path.to_str().expect("a UTF-8 socket path")
    }
}

/// Where a test server takes requests.
#[derive(Clone, Debug)]
enum ServerAddress {
    /// A Unix socket.
    Socket(PathBuf),
    /// A loopback port.
    Port(SocketAddr),
}

/// A connection to a test server, over either kind of address.
enum Connection {
    /// Over a Unix socket.
    Unix(UnixStream),
    /// Over TCP.
    Tcp(TcpStream),
}

impl Connection {
    /// Connects to `address`.
    fn open(address: &ServerAddress) -> Connection {
        match address {
            ServerAddress::Socket(path) => {
                Connection::Unix(UnixStream::connect(path).expect("connect to the socket"))
            }
            ServerAddress::Port(address) => {
                Connection::Tcp(TcpStream::connect(address).expect("connect to the port"))
            }
        }
    }

    /// Sets how long one read may wait.
    fn set_read_timeout(&self, timeout: Option<Duration>) {
        let result = match self {
            Connection::Unix(stream) => stream.set_read_timeout(timeout),
            Connection::Tcp(stream) => stream.set_read_timeout(timeout),
        };
        result.expect("set the read timeout");
    }
}

impl Read for Connection {
    /// Reads from the stream underneath.
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Connection::Unix(stream) => stream.read(buffer),
            Connection::Tcp(stream) => stream.read(buffer),
        }
    }
}

impl Write for Connection {
    /// Writes to the stream underneath.
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        match self {
            Connection::Unix(stream) => stream.write(bytes),
            Connection::Tcp(stream) => stream.write(bytes),
        }
    }

    /// Flushes the stream underneath.
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Connection::Unix(stream) => stream.flush(),
            Connection::Tcp(stream) => stream.flush(),
        }
    }
}

/// `commander serve` running as a child process; Drop kills it.
pub struct TestServer {
    child: Arc<Mutex<Child>>,
    process_id: u32,
    standard_input: Option<ChildStdin>,
    address: ServerAddress,
    first_line: String,
    place: Option<SocketPlace>,
}

/// An answer read to its end, with chunks already joined.
pub struct TestAnswer {
    /// The status code.
    pub status: u16,
    /// The headers, in the order sent.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

/// An answer whose head is read and whose body is read a line at a time.
pub struct OpenAnswer {
    status: u16,
    headers: Vec<(String, String)>,
    reader: BufReader<Connection>,
}

impl TestServer {
    /// Starts a server on a socket in a fresh directory, with `--exit-with-parent`.
    pub fn start() -> TestServer {
        TestServer::start_with(&[], &[])
    }

    /// Starts a server with `arguments` after `serve` and `--exit-with-parent`; with neither
    /// `--listen` nor `--socket` among them, it listens on a socket in a fresh directory.
    /// Returns once the server has said it is listening.
    pub fn start_with(arguments: &[&str], environment: &[(&str, &str)]) -> TestServer {
        TestServer::start_limited(None, arguments, environment)
    }

    /// Starts a server as `start_with` does, through `/bin/sh` with `ulimit -n open_files`, so
    /// it may hold at most that many open files.
    pub fn start_with_open_file_limit(
        open_files: u32,
        arguments: &[&str],
        environment: &[(&str, &str)],
    ) -> TestServer {
        TestServer::start_limited(Some(open_files), arguments, environment)
    }

    /// Starts a server as `start_with` does; with `open_files`, through `/bin/sh` with
    /// `ulimit -n` set to it.
    fn start_limited(
        open_files: Option<u32>,
        arguments: &[&str],
        environment: &[(&str, &str)],
    ) -> TestServer {
        let mut all_arguments: Vec<String> = vec!["serve".into(), "--exit-with-parent".into()];
        let names_an_address = arguments
            .iter()
            .any(|argument| *argument == "--listen" || *argument == "--socket");
        let place = if names_an_address {
            None
        } else {
            let place = SocketPlace::new("server");
            all_arguments.push("--socket".into());
            all_arguments.push(place.path_text().to_string());
            Some(place)
        };
        all_arguments.extend(arguments.iter().map(|argument| argument.to_string()));
        let program = env!("CARGO_BIN_EXE_commander");
        let mut command = match open_files {
            None => Command::new(program),
            Some(limit) => {
                // `exec` replaces the shell, so the process id is the server's.
                let mut command = Command::new("/bin/sh");
                command
                    .arg("-c")
                    .arg(format!("ulimit -n {limit}; exec \"$0\" \"$@\""))
                    .arg(program);
                command
            }
        };
        command
            .args(&all_arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for (name, value) in environment {
            command.env(name, value);
        }
        let mut child = command.spawn().expect("start the server");
        let standard_input = child.stdin.take();
        let mut standard_error =
            BufReader::new(child.stderr.take().expect("server standard error"));
        let mut first_line = String::new();
        standard_error
            .read_line(&mut first_line)
            .expect("read the server's standard error");
        let first_line = first_line.trim_end().to_string();
        let Some(address_text) = first_line.strip_prefix("listening on ") else {
            let mut rest = String::new();
            let _ = standard_error.read_to_string(&mut rest);
            let _ = child.kill();
            let _ = child.wait();
            panic!("the server did not start: {first_line}\n{rest}");
        };
        let address = match address_text
            .strip_prefix("http://")
            .and_then(|rest| rest.strip_suffix('/'))
        {
            Some(port_address) => {
                ServerAddress::Port(port_address.parse().expect("a socket address"))
            }
            None => ServerAddress::Socket(PathBuf::from(address_text)),
        };
        std::thread::spawn(move || {
            let mut rest = String::new();
            while let Ok(count) = standard_error.read_line(&mut rest) {
                if count == 0 {
                    break;
                }
                eprint!("server: {rest}");
                rest.clear();
            }
        });
        let process_id = child.id();
        let child = Arc::new(Mutex::new(child));
        let reaped = Arc::clone(&child);
        std::thread::spawn(move || loop {
            match reaped.lock().expect("the child").try_wait() {
                Ok(None) => {}
                _ => break,
            }
            std::thread::sleep(Duration::from_millis(20));
        });
        TestServer {
            child,
            process_id,
            standard_input,
            address,
            first_line,
            place,
        }
    }

    /// The first line the server wrote to standard error.
    pub fn first_line(&self) -> &str {
        &self.first_line
    }

    /// The socket's path; panics for a server on a port.
    pub fn socket_path(&self) -> PathBuf {
        match &self.address {
            ServerAddress::Socket(path) => path.clone(),
            ServerAddress::Port(_) => panic!("the server listens on a port"),
        }
    }

    /// The server's process id.
    pub fn process_id(&self) -> u32 {
        self.process_id
    }

    /// Closes the server's standard input, as a parent that ends does.
    pub fn close_standard_input(&mut self) {
        self.standard_input = None;
    }

    /// Kills the server with SIGKILL and waits for it, leaving its socket file behind.
    pub fn kill(&self) {
        let mut child = self.child.lock().expect("the child");
        let _ = child.kill();
        let _ = child.wait();
    }

    /// GET `path`, read to the end.
    pub fn get(&self, path: &str) -> TestAnswer {
        self.request("GET", path, &[], b"")
    }

    /// Sends a request and reads its answer to the end. `Host: localhost` and
    /// `Connection: close` are added unless `headers` names them.
    pub fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> TestAnswer {
        let mut answer = self.send(method, path, headers, body);
        let mut body = Vec::new();
        if method != "HEAD" && answer.status != 304 && answer.status != 204 {
            if answer.is_chunked() {
                while let Some(chunk) = read_chunk(&mut answer.reader) {
                    body.extend_from_slice(&chunk);
                }
            } else if let Some(length) = answer.header("content-length") {
                let length: u64 = length.parse().expect("a Content-Length");
                let _ = answer.reader.by_ref().take(length).read_to_end(&mut body);
            } else {
                answer.reader.read_to_end(&mut body).expect("read the body");
            }
        }
        TestAnswer {
            status: answer.status,
            headers: answer.headers,
            body,
        }
    }

    /// GET `path`, with the head read and the body left to read a line at a time.
    pub fn open(&self, path: &str) -> OpenAnswer {
        self.send("GET", path, &[], b"")
    }

    /// Writes a request and reads the answer's head.
    fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> OpenAnswer {
        let mut connection = Connection::open(&self.address);
        connection.set_read_timeout(Some(Duration::from_secs(10)));
        let mut request = format!("{method} {path} HTTP/1.1\r\n");
        let names = |wanted: &str| {
            headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(wanted))
        };
        if !names("host") {
            request.push_str("Host: localhost\r\n");
        }
        if !names("connection") {
            request.push_str("Connection: close\r\n");
        }
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if !body.is_empty() && !names("content-length") {
            request.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        request.push_str("\r\n");
        let mut bytes = request.into_bytes();
        bytes.extend_from_slice(body);
        connection.write_all(&bytes).expect("write the request");
        connection.flush().expect("flush the request");
        let mut reader = BufReader::new(connection);
        let status_line = read_header_line(&mut reader);
        let status = status_line
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or_else(|| panic!("a status line: {status_line:?}"));
        let mut headers = Vec::new();
        loop {
            let line = read_header_line(&mut reader);
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(':').expect("a header line");
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
        OpenAnswer {
            status,
            headers,
            reader,
        }
    }
}

impl Drop for TestServer {
    /// Closes the server's standard input, so it ends as with a parent that ends and takes its
    /// workers with it; kills it if it is still running two seconds later, and waits for it.
    fn drop(&mut self) {
        self.standard_input = None;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) {
            match self.child.lock().map(|mut child| child.try_wait()) {
                Ok(Ok(None)) => std::thread::sleep(Duration::from_millis(20)),
                _ => break,
            }
        }
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.place = None;
    }
}

/// Reads one line of an answer's head, without its CRLF.
fn read_header_line(reader: &mut impl BufRead) -> String {
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .expect("read a line of the head");
    line.trim_end_matches(['\r', '\n']).to_string()
}

/// Reads one chunk of a chunked body; `None` at the last chunk, at the end, or on a timeout.
fn read_chunk(reader: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut size_line = String::new();
    match reader.read_line(&mut size_line) {
        Ok(0) | Err(_) => return None,
        Ok(_) => {}
    }
    let size = usize::from_str_radix(size_line.trim(), 16).expect("a chunk size");
    let mut chunk = vec![0; size + 2];
    reader.read_exact(&mut chunk).expect("read a chunk");
    chunk.truncate(size);
    if size == 0 {
        None
    } else {
        Some(chunk)
    }
}

/// The value of the header `name`, in any case.
fn header_in<'headers>(headers: &'headers [(String, String)], name: &str) -> Option<&'headers str> {
    headers
        .iter()
        .find(|(header, _)| header.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

impl TestAnswer {
    /// The value of the header `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        header_in(&self.headers, name)
    }

    /// The body as text.
    pub fn text(&self) -> String {
        String::from_utf8(self.body.clone()).expect("the body is text")
    }

    /// The body as lines of the protocol.
    pub fn lines(&self) -> Vec<Line> {
        self.body
            .split(|&byte| byte == b'\n')
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice(line).expect("a line of the protocol"))
            .collect()
    }

    /// The last line of the body.
    pub fn last_line(&self) -> Line {
        self.lines().pop().expect("at least one line")
    }
}

impl OpenAnswer {
    /// The status code.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// The value of the header `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        header_in(&self.headers, name)
    }

    /// Whether the body comes in chunks.
    fn is_chunked(&self) -> bool {
        self.header("transfer-encoding")
            .is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
    }

    /// The next line of the body, waiting at most `within`; `None` at the end or on a timeout.
    pub fn next_line(&mut self, within: Duration) -> Option<Line> {
        self.reader.get_ref().set_read_timeout(Some(within));
        let bytes = if self.is_chunked() {
            read_chunk(&mut self.reader)?
        } else {
            let mut line = Vec::new();
            match self.reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return None,
                Ok(_) => line,
            }
        };
        let text = std::str::from_utf8(&bytes).expect("a line is text");
        Some(serde_json::from_str(text.trim_end()).expect("a line of the protocol"))
    }

    /// Closes the connection, as a browser that stops does.
    pub fn close(self) {
        drop(self.reader);
    }
}

/// Runs `commander serve` with `arguments`, expecting it to end within five seconds; gives its
/// exit code and standard error.
pub fn run_serve_to_end(arguments: &[&str]) -> (Option<i32>, String) {
    run_serve_to_end_with_home(arguments, std::env::var("HOME").ok().as_deref())
}

/// Runs `commander serve` as `run_serve_to_end` does, with `HOME` set to `home`, or not set at
/// all for `None`.
pub fn run_serve_to_end_with_home(arguments: &[&str], home: Option<&str>) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_commander"));
    match home {
        Some(home) => command.env("HOME", home),
        None => command.env_remove("HOME"),
    };
    let mut child = command
        .arg("serve")
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the server");
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("wait for the server") {
            let mut text = String::new();
            child
                .stderr
                .take()
                .expect("server standard error")
                .read_to_string(&mut text)
                .expect("read standard error");
            return (status.code(), text);
        }
        if started.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("serve {arguments:?} did not end");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether a process with this id exists (`kill -0`).
pub fn is_alive(process_id: u32) -> bool {
    Command::new("kill")
        .args(["-0", &process_id.to_string()])
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
