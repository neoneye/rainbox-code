//! The command line of `serve`, as a type, with what it reads from the environment.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use crate::server::address::is_host_name;

/// Where the server takes requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListenOn {
    /// A loopback address and port, for a server that runs alone.
    Loopback(SocketAddr),
    /// A Unix socket, for a server behind a host.
    Socket(PathBuf),
}

/// How long a worker may take: to say its first line, and to send its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The longest wait for a worker's first line.
    pub header: Duration,
    /// The longest a worker may take to send a file's bytes.
    pub bytes: Duration,
}

/// Everything `serve` needs to know, read once at the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServeOptions {
    /// Where requests come in.
    pub listen_on: ListenOn,
    /// The prefix a host forwards: empty, or beginning with '/' and without '/' at the end.
    pub base_path: String,
    /// The names, in lower case, that a browser may address the server by.
    pub allowed_hosts: Vec<String>,
    /// Whether the server ends when its standard input closes.
    pub exit_with_parent: bool,
    /// A directory the page's files are read from instead of the program.
    pub web_directory: Option<PathBuf>,
    /// The program started for each operation.
    pub worker_program: PathBuf,
    /// How long a worker may take.
    pub limits: Limits,
}

impl ServeOptions {
    /// Reads the options that follow `serve`, and the environment; the error names the
    /// option that is wrong.
    pub fn parse(arguments: &[String]) -> Result<ServeOptions, String> {
        let mut listen: Option<SocketAddr> = None;
        let mut socket: Option<PathBuf> = None;
        let mut base_path = String::new();
        let mut allowed_hosts: Vec<String> = Vec::new();
        let mut exit_with_parent = false;
        let mut web_directory: Option<PathBuf> = None;
        let mut remaining = arguments.iter();
        while let Some(option) = remaining.next() {
            let mut value = || {
                remaining
                    .next()
                    .cloned()
                    .ok_or_else(|| format!("{option} needs a value"))
            };
            match option.as_str() {
                "--listen" => {
                    let text = value()?;
                    let address: SocketAddr = text
                        .parse()
                        .map_err(|_| format!("--listen takes an address and a port, not {text}"))?;
                    if !address.ip().is_loopback() {
                        return Err(format!(
                            "--listen takes only a loopback address, not {text}"
                        ));
                    }
                    listen = Some(address);
                }
                "--socket" => socket = Some(PathBuf::from(value()?)),
                "--base-path" => base_path = checked_base_path(&value()?)?,
                "--allowed-host" => {
                    let name = value()?.to_ascii_lowercase();
                    let name = name.strip_suffix('.').unwrap_or(&name).to_string();
                    if name.is_empty() {
                        return Err("--allowed-host takes a name, not nothing".to_string());
                    }
                    if name.ends_with(".localhost") {
                        return Err(
                            "a name ending in .localhost is a run host and cannot be an allowed host"
                                .to_string(),
                        );
                    }
                    if !is_host_name(&name) {
                        return Err(
                            "an allowed host is a name without a port, such as files.example"
                                .to_string(),
                        );
                    }
                    allowed_hosts.push(name);
                }
                "--exit-with-parent" => exit_with_parent = true,
                "--web-directory" => web_directory = Some(PathBuf::from(value()?)),
                other => return Err(format!("unknown option: {other}")),
            }
        }
        let listen_on = match (listen, socket) {
            (Some(_), Some(_)) => {
                return Err("--listen and --socket cannot be given together".to_string())
            }
            (None, None) => return Err("one of --listen and --socket is needed".to_string()),
            (Some(address), None) => ListenOn::Loopback(address),
            (None, Some(path)) => ListenOn::Socket(path),
        };
        if allowed_hosts.is_empty() {
            allowed_hosts = ["localhost", "127.0.0.1", "[::1]"]
                .iter()
                .map(|name| name.to_string())
                .collect();
        }
        let worker_program = match std::env::var_os("COMMANDER_WORKER") {
            Some(program) => PathBuf::from(program),
            None => std::env::current_exe()
                .map_err(|error| format!("cannot find this program: {error}"))?,
        };
        let limits = Limits {
            header: duration_from_environment("COMMANDER_HEADER_LIMIT_MS", 10_000)?,
            bytes: duration_from_environment("COMMANDER_BYTES_LIMIT_MS", 30_000)?,
        };
        Ok(ServeOptions {
            listen_on,
            base_path,
            allowed_hosts,
            exit_with_parent,
            web_directory,
            worker_program,
            limits,
        })
    }
}

/// The base path as given, without '/' at the end; it must begin with '/' and hold only
/// letters, digits and `-._~/`, so it can stand in a page's address unescaped.
fn checked_base_path(text: &str) -> Result<String, String> {
    let allowed = |character: char| {
        character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_' | '~' | '/')
    };
    let names_are_plain = text
        .trim_end_matches('/')
        .split('/')
        .skip(1)
        .all(|name| !matches!(name, "" | "." | ".."));
    if !text.starts_with('/') || !text.chars().all(allowed) || !names_are_plain {
        return Err(format!(
            "--base-path takes a prefix that begins with '/' and holds only letters, digits and -._~/, not {text}"
        ));
    }
    Ok(text.trim_end_matches('/').to_string())
}

/// The milliseconds in the environment variable `name`, or `default_ms` when it is not set.
fn duration_from_environment(name: &str, default_ms: u64) -> Result<Duration, String> {
    match std::env::var(name) {
        Ok(text) => text
            .parse::<u64>()
            .map(Duration::from_millis)
            .map_err(|_| format!("{name} takes milliseconds, not {text}")),
        Err(_) => Ok(Duration::from_millis(default_ms)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses `arguments` given as text.
    fn parse(arguments: &[&str]) -> Result<ServeOptions, String> {
        let arguments: Vec<String> = arguments.iter().map(|text| text.to_string()).collect();
        ServeOptions::parse(&arguments)
    }

    #[test]
    fn defaults_with_a_socket() {
        let options = parse(&["--socket", "/tmp/c.sock"]).unwrap();
        assert_eq!(options.listen_on, ListenOn::Socket("/tmp/c.sock".into()));
        assert_eq!(options.base_path, "");
        assert_eq!(options.allowed_hosts, ["localhost", "127.0.0.1", "[::1]"]);
        assert!(!options.exit_with_parent);
        assert_eq!(options.web_directory, None);
    }

    #[test]
    fn every_option_is_read() {
        let options = parse(&[
            "--listen",
            "[::1]:7878",
            "--base-path",
            "/commander/",
            "--allowed-host",
            "Router.Example.",
            "--allowed-host",
            "localhost",
            "--exit-with-parent",
            "--web-directory",
            "/tmp/web",
        ])
        .unwrap();
        assert_eq!(
            options.listen_on,
            ListenOn::Loopback("[::1]:7878".parse().unwrap())
        );
        assert_eq!(options.base_path, "/commander");
        assert_eq!(options.allowed_hosts, ["router.example", "localhost"]);
        assert!(options.exit_with_parent);
        assert_eq!(options.web_directory, Some("/tmp/web".into()));
    }

    #[test]
    fn a_root_base_path_is_none() {
        let options = parse(&["--socket", "/tmp/c.sock", "--base-path", "/"]).unwrap();
        assert_eq!(options.base_path, "");
    }

    #[test]
    fn wrong_options_are_named() {
        for (arguments, named) in [
            (vec!["--socket"], "--socket needs a value"),
            (vec!["--listen", "localhost"], "--listen"),
            (vec!["--listen", "10.0.0.1:80"], "only a loopback address"),
            (
                vec!["--socket", "/tmp/c.sock", "--base-path", "/a\"b"],
                "--base-path",
            ),
            (
                vec!["--socket", "/tmp/c.sock", "--base-path", "/a//b"],
                "--base-path",
            ),
            (
                vec!["--socket", "/tmp/c.sock", "--base-path", "/../x"],
                "--base-path",
            ),
            (
                vec!["--socket", "/tmp/c.sock", "--base-path", "/a/./b"],
                "--base-path",
            ),
            (
                vec!["--socket", "/tmp/c.sock", "--allowed-host", "."],
                "--allowed-host",
            ),
        ] {
            let error = parse(&arguments).unwrap_err();
            assert!(error.contains(named), "{arguments:?}: {error}");
        }
    }

    #[test]
    fn an_allowed_host_is_a_name_without_a_port() {
        for name in [
            "files.example:80",
            "[::1]:7878",
            "[::1",
            "a b",
            "user@files.example",
            "files.example/x",
            "files_example",
        ] {
            let error = parse(&["--socket", "/tmp/c.sock", "--allowed-host", name]).unwrap_err();
            assert_eq!(
                error, "an allowed host is a name without a port, such as files.example",
                "{name}"
            );
        }
        let options = parse(&[
            "--socket",
            "/tmp/c.sock",
            "--allowed-host",
            "[::1]",
            "--allowed-host",
            "Files-1.Example.",
        ])
        .unwrap();
        assert_eq!(options.allowed_hosts, ["[::1]", "files-1.example"]);
    }

    #[test]
    fn a_run_host_name_is_not_an_allowed_host() {
        for name in ["run-abc.localhost", "files.localhost", "A.LOCALHOST."] {
            let error = parse(&["--socket", "/tmp/c.sock", "--allowed-host", name]).unwrap_err();
            assert_eq!(
                error, "a name ending in .localhost is a run host and cannot be an allowed host",
                "{name}"
            );
        }
        assert!(parse(&["--socket", "/tmp/c.sock", "--allowed-host", "localhost"]).is_ok());
    }
}
