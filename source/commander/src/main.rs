//! Commander: browse a disk through a small HTTP server and short-lived worker processes.

#![forbid(unsafe_code)]
// Later tasks call what the modules below declare; they remove this attribute.
#![allow(dead_code)]

mod base64;
mod content_type;
mod path;
mod protocol;

/// Prints the usage line; the server and worker commands arrive in later tasks.
fn main() {
    println!("usage: commander (server | worker)");
}
