//! The `commander` program: picks a command from the first word and calls into the library.

#![forbid(unsafe_code)]

/// Runs the command named on the command line; the worker serves one operation on the
/// standard streams.
fn main() -> std::process::ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("worker") => {
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            commander::worker::run(&mut stdin.lock(), &mut stdout.lock())
        }
        _ => {
            eprintln!("usage: commander (server | worker)");
            std::process::ExitCode::from(2)
        }
    }
}
