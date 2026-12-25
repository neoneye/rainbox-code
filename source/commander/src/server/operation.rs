//! Operations: each one is a worker process that the request keeps alive. The server relays the
//! worker's lines, writes a `waiting` line while it is silent, and kills it when the request
//! closes. A thread collects the exits of finished and killed workers, so no request's thread
//! ever waits on one.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::locking::{lock, try_lock_within};
use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Line, Operation};
use crate::server::http::{AnswerBody, AnswerHead, BodyLength, IncomingRequest};
use crate::server::stuck::{StuckWorkers, MAX_STUCK};

/// How long a worker may be silent before the server writes a `waiting` line, and again.
pub const WAITING_EVERY: Duration = Duration::from_millis(250);

/// The most operations at a time, counting those whose request is still open.
pub const MAX_OPERATIONS: usize = 64;

/// The longest a panic waits for each lock that holds children, before it ends the server.
const PANIC_LOCK_WAIT: Duration = Duration::from_millis(500);

/// How often the reaper looks for workers that have exited.
const REAP_EVERY: Duration = Duration::from_millis(100);

/// The most bytes the reading thread takes from a worker in one piece.
const PIECE_SIZE: usize = 64 * 1024;

/// The most pieces read from a worker and not taken yet; past them the reading thread waits,
/// and so does the worker, so a slow reader never fills the server's memory.
const PIECES_AHEAD: usize = 4;

/// The most pieces of a file's content taken from a request and not yet written to the worker
/// that receives the file; past them the request is not read further, so a slow disk never
/// fills the server's memory.
const CONTENT_AHEAD: usize = 4;

/// How often a piece of content that the worker has no room for yet is offered again.
const OFFERED_EVERY: Duration = Duration::from_millis(1);

/// The way a file's content goes to the worker that receives it: in pieces, after the
/// operation's line, on the worker's standard input. Dropping it closes that input, which tells
/// the worker that no more comes.
pub struct ContentSender {
    /// The pieces the worker's thread writes to the worker.
    pieces: SyncSender<Vec<u8>>,
}

/// What became of a piece of content given to a `ContentSender`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// It is on its way to the worker.
    Taken,
    /// The worker takes no more: it has ended, or closed its input.
    WorkerEnded,
    /// The worker had no room for it within the time given.
    NoRoom,
}

impl ContentSender {
    /// Gives the worker the next `piece` of the content, waiting at most `within` for it to
    /// have room. The wait is in short steps, because the standard library's channel has no
    /// send that gives up after a while.
    pub fn send(&self, piece: Vec<u8>, within: Duration) -> Sent {
        let deadline = Instant::now() + within;
        let mut piece = piece;
        loop {
            match self.pieces.try_send(piece) {
                Ok(()) => return Sent::Taken,
                Err(TrySendError::Disconnected(_)) => return Sent::WorkerEnded,
                Err(TrySendError::Full(back)) => {
                    if Instant::now() >= deadline {
                        return Sent::NoRoom;
                    }
                    piece = back;
                    std::thread::sleep(OFFERED_EVERY);
                }
            }
        }
    }
}

/// What a wait for a worker's output gave.
#[derive(Debug, PartialEq, Eq)]
pub enum Waited<Value> {
    /// Output.
    Got(Value),
    /// Nothing within the time given.
    Silent,
    /// The worker's output is closed and everything in it has been handed out.
    Ended,
}

/// The operations of one server: the program it starts, how many are open, the workers that
/// were killed and have not exited, and the children that are running or being collected.
pub struct Operations {
    /// The program started as `PROGRAM worker`.
    worker_program: PathBuf,
    /// How many `RunningWorker`s exist.
    open: Mutex<usize>,
    /// The workers that were killed and have not exited.
    stuck: Mutex<StuckWorkers>,
    /// The children of the `RunningWorker`s, and whether the server is closing.
    running: Mutex<Running>,
    /// The children handed to the reaper, finished or killed, by process id.
    reaping: Mutex<HashMap<u32, Child>>,
}

/// The children of the `RunningWorker`s, and whether `kill_all` has run.
#[derive(Default)]
struct Running {
    /// The children, by process id.
    children: HashMap<u32, Child>,
    /// Set by `kill_all`: a child started after it is killed at once.
    closing: bool,
}

/// A worker that is running for one request, with the output it has written so far.
pub struct RunningWorker {
    /// The operations it belongs to, which hold its child.
    operations: Arc<Operations>,
    /// The child's process id.
    worker_id: u32,
    /// The directory the operation is about.
    place: AbsolutePath,
    /// The pieces of output the reading thread sends; closed when the output closes.
    pieces: Receiver<Vec<u8>>,
    /// Output received and not handed out yet.
    buffered: Vec<u8>,
    /// Whether the worker wrote its last line, so it is let end instead of killed.
    finished: bool,
}

impl Operations {
    /// The operations of a server that starts `worker_program`, with the reaper's thread
    /// running; the thread ends when the operations are dropped. An error when the system
    /// cannot make the thread.
    pub fn new(worker_program: PathBuf) -> std::io::Result<Arc<Operations>> {
        let operations = Arc::new(Operations {
            worker_program,
            open: Mutex::new(0),
            stuck: Mutex::new(StuckWorkers::default()),
            running: Mutex::new(Running::default()),
            reaping: Mutex::new(HashMap::new()),
        });
        let weak = Arc::downgrade(&operations);
        std::thread::Builder::new().spawn(move || reap(weak))?;
        Ok(operations)
    }

    /// Starts a worker for `operation`; its reading thread writes the operation to it. Refused
    /// with an `Error` line when a stuck worker holds the operation's place (`Stuck`), when there
    /// are too many stuck workers or open operations, or no thread can be made (`Busy`), or when
    /// the worker cannot be started.
    pub fn start(self: &Arc<Self>, operation: &Operation) -> Result<RunningWorker, Line> {
        self.start_with_content(operation, None)
    }

    /// Starts a worker for `operation`, which is a `Receive`, and gives the way the file's
    /// content goes to it. Refused as `start` refuses.
    pub fn start_receiving(
        self: &Arc<Self>,
        operation: &Operation,
    ) -> Result<(RunningWorker, ContentSender), Line> {
        let (pieces, content) = mpsc::sync_channel(CONTENT_AHEAD);
        let worker = self.start_with_content(operation, Some(content))?;
        Ok((worker, ContentSender { pieces }))
    }

    /// Starts a worker for `operation`; with `content`, the pieces that come through it are
    /// written to the worker after the operation's line.
    fn start_with_content(
        self: &Arc<Self>,
        operation: &Operation,
        content: Option<Receiver<Vec<u8>>>,
    ) -> Result<RunningWorker, Line> {
        let place = operation.place();
        {
            let now = Instant::now();
            let stuck = lock(&self.stuck);
            if let Some(stuck_place) = stuck.blocking(&place, now) {
                return Err(Line::error(
                    FailureKind::Stuck,
                    format!(
                        "an earlier read of {} has not let go yet",
                        stuck_place.as_str()
                    ),
                ));
            }
            if stuck.count(now) >= MAX_STUCK {
                return Err(busy());
            }
        }
        {
            let mut open = lock(&self.open);
            if *open >= MAX_OPERATIONS {
                return Err(busy());
            }
            *open += 1;
        }
        match self.spawn(operation, content) {
            Ok((worker_id, pieces)) => Ok(RunningWorker {
                operations: Arc::clone(self),
                worker_id,
                place,
                pieces,
                buffered: Vec::new(),
                finished: false,
            }),
            Err(line) => {
                *lock(&self.open) -= 1;
                Err(line)
            }
        }
    }

    /// Kills every child still running or still being collected, and every child started
    /// from now on.
    pub fn kill_all(&self) {
        {
            let mut running = lock(&self.running);
            running.closing = true;
            for child in running.children.values_mut() {
                let _ = child.kill();
            }
        }
        for child in lock(&self.reaping).values_mut() {
            let _ = child.kill();
        }
    }

    /// Kills every child as `kill_all` does, for a panic: the panicking thread may hold one of
    /// the two locks itself, and a lock a thread holds cannot be taken again by it, so each lock
    /// is waited for at most `PANIC_LOCK_WAIT`. When one cannot be taken in that time, the
    /// children under it are not killed. That is accepted: none of the server's own code panics
    /// while it holds one of them (they are held only to insert, remove or kill), so it would
    /// take a thread stopped with a lock held for good, and then the server ends all the same.
    pub fn kill_all_in_a_panic(&self) {
        if let Some(mut running) = try_lock_within(&self.running, PANIC_LOCK_WAIT) {
            running.closing = true;
            for child in running.children.values_mut() {
                let _ = child.kill();
            }
        }
        if let Some(mut reaping) = try_lock_within(&self.reaping, PANIC_LOCK_WAIT) {
            for child in reaping.values_mut() {
                let _ = child.kill();
            }
        }
    }

    /// Starts the child and notes it as running, then starts the thread that writes the
    /// operation as one line to the child's standard input, then the pieces of `content` if
    /// there is one, closes the input, and reads the child's output. Gives the child's process
    /// id and the pieces of its output. When the thread cannot be made, the child is killed and
    /// handed to the reaper, and the operation is refused as busy.
    fn spawn(
        &self,
        operation: &Operation,
        content: Option<Receiver<Vec<u8>>>,
    ) -> Result<(u32, Receiver<Vec<u8>>), Line> {
        let mut command = match operation {
            // Reading a whole tree is long work, and so is reading a large file through: they
            // give way to everything else.
            Operation::Measure { .. }
            | Operation::Sizes { .. }
            | Operation::Compare { .. }
            | Operation::Search { .. }
            | Operation::Insight { .. } => {
                let mut command = Command::new("nice");
                command.args(["-n", "10"]).arg(&self.worker_program);
                command
            }
            _ => Command::new(&self.worker_program),
        };
        command
            .arg("worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let operation_line = serde_json::to_vec(operation)
            .map(|mut bytes| {
                bytes.push(b'\n');
                bytes
            })
            .map_err(|error| {
                Line::error(
                    FailureKind::Other,
                    format!("cannot write the operation: {error}"),
                )
            })?;
        let mut child = command.spawn().map_err(|error| {
            Line::error(
                FailureKind::Other,
                format!(
                    "cannot start the worker {}: {error}",
                    self.worker_program.display()
                ),
            )
        })?;
        let worker_id = child.id();
        let input = child.stdin.take();
        let output = child.stdout.take();
        {
            let mut running = lock(&self.running);
            if running.closing {
                let _ = child.kill();
            }
            running.children.insert(worker_id, child);
        }
        let (sender, pieces) = mpsc::sync_channel(PIECES_AHEAD);
        let made = std::thread::Builder::new().spawn(move || {
            if let Some(input) = input {
                write_input(input, &operation_line, content);
            }
            if let Some(output) = output {
                read_output(output, sender);
            }
        });
        if made.is_err() {
            let child = lock(&self.running).children.remove(&worker_id);
            if let Some(mut child) = child {
                let _ = child.kill();
                // As in `Drop` for `RunningWorker`: the stuck entry first, then the reaper, so
                // the reaper cannot see the exit first and leave an entry nothing removes.
                lock(&self.stuck).killed(worker_id, operation.place(), Instant::now());
                lock(&self.reaping).insert(worker_id, child);
            }
            return Err(no_thread());
        }
        Ok((worker_id, pieces))
    }

    /// Collects the exits of the children handed to the reaper and tells the stuck workers;
    /// then kills the finished children that have had `STUCK_AFTER` to exit and have not.
    fn collect_exits(&self) {
        let mut exited = Vec::new();
        lock(&self.reaping).retain(|worker_id, child| match child.try_wait() {
            Ok(None) => true,
            Ok(Some(_)) | Err(_) => {
                exited.push(*worker_id);
                false
            }
        });
        let overdue = {
            let mut stuck = lock(&self.stuck);
            for worker_id in exited {
                stuck.exited(worker_id);
            }
            stuck.overdue(Instant::now())
        };
        if !overdue.is_empty() {
            let mut reaping = lock(&self.reaping);
            for worker_id in overdue {
                if let Some(child) = reaping.get_mut(&worker_id) {
                    let _ = child.kill();
                }
            }
        }
    }
}

/// The `Error` line for an operation refused because too much is still waiting.
fn busy() -> Line {
    Line::error(
        FailureKind::Busy,
        "too many operations are still waiting; stop one and try again",
    )
}

/// The `Error` line for an operation or a request refused because the system makes no more
/// threads.
pub fn no_thread() -> Line {
    Line::error(
        FailureKind::Busy,
        "the server cannot start another thread; try again",
    )
}

/// The reaper: collects exits every `REAP_EVERY` until the operations are dropped.
fn reap(operations: Weak<Operations>) {
    loop {
        match operations.upgrade() {
            Some(operations) => operations.collect_exits(),
            None => return,
        }
        std::thread::sleep(REAP_EVERY);
    }
}

/// Writes the operation's line to the worker's standard input, then every piece that comes
/// through `content`, and closes the input. A worker that has ended or does not read is no
/// error here: its output says what happened. The first piece it does not take ends the
/// writing, and `content` is dropped, which tells whoever sends the pieces.
fn write_input(mut input: ChildStdin, operation_line: &[u8], content: Option<Receiver<Vec<u8>>>) {
    if input.write_all(operation_line).is_err() {
        return;
    }
    let Some(content) = content else {
        return;
    };
    for piece in content {
        if input.write_all(&piece).is_err() {
            return;
        }
    }
}

/// Sends the worker's output in pieces as it comes, until the output closes or nobody receives.
/// `send` waits while `PIECES_AHEAD` pieces are not taken, and fails once the receiver is
/// dropped, which ends the thread.
fn read_output(mut output: ChildStdout, sender: SyncSender<Vec<u8>>) {
    let mut buffer = vec![0; PIECE_SIZE];
    loop {
        match output.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => {
                if sender.send(buffer[..count].to_vec()).is_err() {
                    return;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

impl RunningWorker {
    /// The next line the worker wrote, with its '\n', waiting at most `within`. Output that
    /// ends without a '\n' is given as a last line with one added.
    pub fn read_line(&mut self, within: Duration) -> Waited<Vec<u8>> {
        let deadline = Instant::now() + within;
        loop {
            if let Some(end) = self.buffered.iter().position(|&byte| byte == b'\n') {
                let rest = self.buffered.split_off(end + 1);
                return Waited::Got(std::mem::replace(&mut self.buffered, rest));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.pieces.recv_timeout(remaining) {
                Ok(piece) => self.buffered.extend_from_slice(&piece),
                Err(RecvTimeoutError::Timeout) => return Waited::Silent,
                Err(RecvTimeoutError::Disconnected) => {
                    if self.buffered.is_empty() {
                        return Waited::Ended;
                    }
                    let mut line = std::mem::take(&mut self.buffered);
                    line.push(b'\n');
                    return Waited::Got(line);
                }
            }
        }
    }

    /// Whatever output is buffered, or the next piece the worker writes within `within`.
    pub fn read_bytes(&mut self, within: Duration) -> Waited<Vec<u8>> {
        if !self.buffered.is_empty() {
            return Waited::Got(std::mem::take(&mut self.buffered));
        }
        match self.pieces.recv_timeout(within) {
            Ok(piece) => Waited::Got(piece),
            Err(RecvTimeoutError::Timeout) => Waited::Silent,
            Err(RecvTimeoutError::Disconnected) => Waited::Ended,
        }
    }

    /// The worker wrote its last line: it is let end, and the reaper collects its exit; one that
    /// has not exited `STUCK_AFTER` later is killed, and is stuck from `STUCK_AFTER` after that.
    pub fn finished(mut self) {
        self.finished = true;
        // The work is done by `Drop`, when `self` is dropped at the end of this function.
    }

    /// Kills the worker without waiting for it; the reaper collects its exit, and until then,
    /// from `STUCK_AFTER` on, it is stuck.
    pub fn abandon(self) {
        // The work is done by `Drop`, when `self` is dropped here.
        drop(self);
    }
}

impl Drop for RunningWorker {
    /// Hands the child to the reaper, killing it first unless it finished, notes it with the
    /// stuck workers, and counts the operation as closed. However the request ends, this is
    /// where its worker goes. No lock is held while another is taken.
    fn drop(&mut self) {
        let operations = &self.operations;
        let child = lock(&operations.running).children.remove(&self.worker_id);
        if let Some(mut child) = child {
            let now = Instant::now();
            let place = self.place.clone();
            if self.finished {
                lock(&operations.stuck).finished(self.worker_id, place, now);
            } else {
                let _ = child.kill();
                lock(&operations.stuck).killed(self.worker_id, place, now);
            }
            // The stuck entry is noted before the reaper has the child, so the reaper cannot
            // see its exit first and leave an entry behind that nothing ever removes.
            lock(&operations.reaping).insert(self.worker_id, child);
        }
        let mut open = lock(&operations.open);
        *open = open.saturating_sub(1);
    }
}

/// A change made to the lines of one type on their way to the page, such as the `Page` line of
/// `/api/run`, which becomes a `RunAddress`.
pub struct LineChange<'change> {
    /// The `type` of the lines it changes, as on the wire.
    pub line_type: &'static str,
    /// What such a line becomes.
    pub change: &'change dyn Fn(Line) -> Line,
}

/// The `type` of a line, read without the rest of it; the other fields are skipped, though
/// the whole line must still be JSON.
#[derive(Deserialize)]
struct TypeOfLine<'line> {
    /// The `type` field, borrowed from the line's bytes.
    #[serde(rename = "type")]
    line_type: &'line str,
}

/// Answers a request with an operation's lines: 200 in lines at once, then the worker's lines
/// as they come, a `waiting` line every `WAITING_EVERY` while it is silent. A line is relayed as
/// the worker wrote it, unless `change` is for its type. A write that fails means the request
/// has closed, and the worker is killed.
pub fn answer_in_lines(
    operations: &Arc<Operations>,
    operation: Operation,
    request: IncomingRequest,
    change: Option<LineChange>,
) {
    let started = Instant::now();
    let worker = operations.start(&operation);
    relay_lines(worker, request, started, change)
}

/// Answers a request with the lines of `worker`, which was started at `started`, or with the
/// line it was refused with: what `answer_in_lines` does once the worker is started.
pub fn relay_lines(
    worker: Result<RunningWorker, Line>,
    request: IncomingRequest,
    started: Instant,
    change: Option<LineChange>,
) {
    let head = AnswerHead {
        status: 200,
        headers: vec![
            ("Content-Type", "application/x-ndjson".to_string()),
            ("Cache-Control", "no-store".to_string()),
        ],
        length: BodyLength::InLines,
    };
    let Ok(mut body) = request.answer(head) else {
        return;
    };
    let mut worker = match worker {
        Ok(worker) if !body.discards() => worker,
        Ok(_) => {
            let _ = body.finish();
            return;
        }
        Err(line) => return write_last(body, &line),
    };
    loop {
        let bytes = match worker.read_line(WAITING_EVERY) {
            Waited::Got(bytes) => bytes,
            Waited::Silent => {
                let seconds = started.elapsed().as_millis() as f64 / 1000.0;
                if write_one(&mut body, &Line::Waiting { seconds }).is_err() {
                    return worker.abandon();
                }
                continue;
            }
            Waited::Ended => {
                worker.abandon();
                let line = Line::error(
                    FailureKind::WorkerEnded,
                    "the worker ended without an answer",
                );
                return write_last(body, &line);
            }
        };
        let Ok(TypeOfLine { line_type }) = serde_json::from_slice::<TypeOfLine>(&bytes) else {
            worker.abandon();
            return write_last(body, &Line::not_of_the_protocol());
        };
        let is_last = Line::is_last_type(line_type);
        let change_of_this_line = change
            .as_ref()
            .filter(|change| change.line_type == line_type);
        let written = match change_of_this_line {
            None => body.write_line(&bytes),
            Some(change) => {
                let Ok(line) = serde_json::from_slice::<Line>(&bytes) else {
                    worker.abandon();
                    return write_last(body, &Line::not_of_the_protocol());
                };
                write_one(&mut body, &(change.change)(line))
            }
        };
        if written.is_err() {
            return worker.abandon();
        }
        if is_last {
            worker.finished();
            let _ = body.finish();
            return;
        }
    }
}

/// Writes one line to the body as one chunk.
fn write_one(body: &mut AnswerBody, line: &Line) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    write_line(&mut bytes, line)?;
    body.write_line(&bytes)
}

/// Writes the last line and ends the body; a request that has closed is not an error.
fn write_last(mut body: AnswerBody, line: &Line) {
    if write_one(&mut body, line).is_ok() {
        let _ = body.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A directory that is removed, with everything in it, when this is dropped, also when the
    /// test fails.
    struct RemovedWhenDropped(PathBuf);

    impl Drop for RemovedWhenDropped {
        /// Removes the directory and what is in it.
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Writes a shell script with `body` after its `#!/bin/sh` line into a fresh directory named
    /// for `test_name`, with mode 0755; gives the directory and the script.
    fn stand_in_worker(test_name: &str, body: &str) -> (RemovedWhenDropped, PathBuf) {
        let directory =
            std::env::temp_dir().join(format!("commander-unit-{}-{test_name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let script = directory.join("worker.sh");
        std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        (RemovedWhenDropped(directory), script)
    }

    #[test]
    fn a_reader_that_takes_nothing_holds_the_worker_back() {
        let (_directory, script) = stand_in_worker("holds-back", "exec head -c 8388608 /dev/zero");
        let operations = Operations::new(script).unwrap();
        let operation = Operation::List {
            directory: AbsolutePath::try_from("/".to_string()).unwrap(),
        };
        let mut worker = operations.start(&operation).unwrap();

        assert!(matches!(
            worker.read_bytes(Duration::from_secs(2)),
            Waited::Got(_)
        ));
        std::thread::sleep(Duration::from_millis(500));
        let state = lock(&operations.running)
            .children
            .get_mut(&worker.worker_id)
            .map(|child| child.try_wait().ok());
        assert_eq!(state, Some(Some(None)), "the worker wrote everything");

        worker.abandon();
    }
}
