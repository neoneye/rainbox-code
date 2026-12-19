//! The `commander` program: picks a command from the first word and calls into the library.

#![forbid(unsafe_code)]

/// Runs the command named on the command line: `serve` takes requests until it ends, and the
/// worker serves one operation on the standard streams.
fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().collect();
    match arguments.get(1).map(String::as_str) {
        Some("serve") => match commander::server::options::ServeOptions::parse(&arguments[2..]) {
            Ok(options) => commander::server::serve(options),
            Err(message) => {
                eprintln!("{message}");
                std::process::ExitCode::from(2)
            }
        },
        Some("worker") => {
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            commander::worker::run(&mut stdin.lock(), &mut stdout.lock())
        }
        _ => {
            eprintln!("usage: commander (serve | worker)");
            std::process::ExitCode::from(2)
        }
    }
}
