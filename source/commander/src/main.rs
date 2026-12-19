//! Commander: browse a disk through a small HTTP server and short-lived worker processes.

#![forbid(unsafe_code)]
// Later tasks call what the modules below declare; they remove this attribute.
#![allow(dead_code)]

mod base64;
mod content_type;
mod path;
mod protocol;
mod worker;

/// Runs the command named on the command line; the worker serves one operation on the
/// standard streams.
fn main() -> std::process::ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("worker") => {
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            worker::run(&mut stdin.lock(), &mut stdout.lock())
        }
        _ => {
            eprintln!("usage: commander (server | worker)");
            std::process::ExitCode::from(2)
        }
    }
}
