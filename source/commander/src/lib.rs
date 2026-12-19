//! Commander: browse a disk through a small HTTP server and short-lived worker processes.

#![forbid(unsafe_code)]

pub mod base64;
pub mod content_type;
pub mod locking;
pub mod path;
pub mod protocol;
pub mod server;
pub mod worker;
