//! Helpers shared by the integration tests: scratch directories and a running worker.

#![allow(dead_code)]

#[path = "../../src/base64.rs"]
pub mod base64;
#[path = "../../src/path.rs"]
pub mod path;
#[path = "../../src/protocol.rs"]
pub mod protocol;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use protocol::{Line, Operation};

/// An empty directory under the system's temporary directory, named for the test; one that
/// is already there is removed first.
pub fn fresh_directory(test_name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("commander-test-{test_name}"));
    if directory.exists() {
        let _ = std::fs::remove_dir_all(&directory);
    }
    std::fs::create_dir_all(&directory).expect("create the test directory");
    directory
}

/// Runs the worker with `input` as its standard input; gives its lines and exit code.
pub fn run_worker_with_input(input: &[u8]) -> (Vec<Line>, Option<i32>) {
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
