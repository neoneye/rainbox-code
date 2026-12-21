//! Commander: a file manager for the browser, as a small HTTP server and short-lived worker
//! processes that do the work on the disk.

#![forbid(unsafe_code)]

pub mod base64;
pub mod checksum;
pub mod content_type;
pub mod locking;
pub mod path;
pub mod protocol;
pub mod server;
pub mod worker;
