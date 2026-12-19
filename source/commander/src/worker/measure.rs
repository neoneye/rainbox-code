//! `Measure`: what a directory is made of, by size on the disk.
//!
//! Four threads read the directories. While they read, a `Progress` line goes out every 200 ms;
//! at the end one `Tree` line, or an `Error` when the directory cannot be read at all. Sizes are
//! as `du` counts them (blocks of 512 bytes), and a file with several names is counted once.
//! Other disks, network volumes and directories whose content is still in the cloud are left
//! out, and links are not followed. Of each directory only its largest files are remembered by
//! name, and what is smaller than a part of the whole is gathered into one `Rest` node.
//!
//! It only reads, and it can be killed at any time. When nobody reads its lines any more, the
//! next `Progress` line fails to go out, the threads stop, and the worker ends.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, Line, TreeNode};
use crate::worker::failure_from;

/// More threads than this read no faster and leave less for everyone else.
const THREADS: usize = 4;
/// Of each directory only its largest files are remembered by name, so that millions of files
/// do not fill the memory.
const FILES_PER_DIRECTORY: usize = 200;
/// What is smaller than this part of the whole (one in this many) is not listed by name.
const SMALLEST_PART: u64 = 4000;
/// How often a `Progress` line goes out.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// One directory found by the scan.
#[derive(Default)]
struct Directory {
    /// Its name.
    name: String,
    /// The index of the directory it is in; the root's is 0, its own.
    parent: usize,
    /// Its largest files with their sizes, largest first.
    files: Vec<(String, u64)>,
    /// How many of its files are not in `files`.
    other_files: u64,
    /// The bytes of the files that are not in `files`.
    other_bytes: u64,
    /// The indexes of the directories in it.
    directories: Vec<usize>,
    /// The bytes of everything under it, once the reading is done.
    bytes: u64,
    /// The number of items under it, once the reading is done.
    items: u64,
}

/// What the reading threads share under one lock.
#[derive(Default)]
struct Work {
    /// The directories still to read: the index and the path of each.
    waiting: Vec<(usize, PathBuf)>,
    /// How many threads are reading a directory now.
    busy: usize,
    /// Every directory found; a directory always comes after the one it is in.
    directories: Vec<Directory>,
}

/// One measuring of a directory.
struct Scan {
    /// The directories, and what is left to read.
    work: Mutex<Work>,
    /// Signalled when work is added or finished, and when the scan stops.
    changed: Condvar,
    /// The files with several names that were counted, by device and inode.
    linked: Mutex<HashSet<(u64, u64)>>,
    /// The devices that are read; a directory on any other is left out.
    devices: Vec<u64>,
    /// A directory that is not read a second time.
    skipped: Option<PathBuf>,
    /// The items found so far.
    items: AtomicU64,
    /// The bytes found so far.
    bytes: AtomicU64,
    /// The directories that could not be read.
    unreadable: AtomicU64,
    /// Set when nobody reads the lines any more: the threads stop.
    stopped: AtomicBool,
    /// How many reading threads have ended.
    readers_ended: Mutex<usize>,
    /// Signalled when a reading thread ends.
    reader_ended: Condvar,
}

/// Locks `mutex`, also when a thread panicked while holding it.
fn lock<Value>(mutex: &Mutex<Value>) -> MutexGuard<'_, Value> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the directory's content is still in the cloud, so reading it would download it.
#[cfg(target_os = "macos")]
fn in_the_cloud(metadata: &fs::Metadata) -> bool {
    const SF_DATALESS: u32 = 0x4000_0000;
    std::os::macos::fs::MetadataExt::st_flags(metadata) & SF_DATALESS != 0
}

/// Whether the directory's content is still in the cloud; only macOS has such directories.
#[cfg(not(target_os = "macos"))]
fn in_the_cloud(_metadata: &fs::Metadata) -> bool {
    false
}

/// Measures `directory`, writing `Progress` lines and then a `Tree` line, or one `Error` line
/// when it cannot be read. The exit code is not zero after an error, and when a line cannot be
/// written, which ends the scan.
pub fn measure(directory: &AbsolutePath, output: &mut dyn Write) -> ExitCode {
    let root = directory.as_path();
    let metadata = fs::metadata(root).and_then(|metadata| fs::read_dir(root).map(|_| metadata));
    let metadata = match metadata {
        Ok(metadata) => metadata,
        Err(error) => {
            let _ = write_line(output, &failure_from(&error, "read", directory));
            return ExitCode::FAILURE;
        }
    };
    // The Mac's startup disk is two volumes that look like one. From the top both are read,
    // but not a second time under /System/Volumes.
    let mut devices = vec![metadata.dev()];
    let mut skipped = None;
    if root == Path::new("/") {
        if let Ok(data) = fs::metadata("/System/Volumes/Data") {
            devices.push(data.dev());
            skipped = Some(PathBuf::from("/System/Volumes"));
        }
    }
    let name = directory
        .file_name()
        .unwrap_or(directory.as_str())
        .to_string();
    let scan = Scan {
        work: Mutex::new(Work {
            waiting: vec![(0, root.to_path_buf())],
            busy: 0,
            directories: vec![Directory {
                name,
                ..Directory::default()
            }],
        }),
        changed: Condvar::new(),
        linked: Mutex::default(),
        devices,
        skipped,
        items: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        unreadable: AtomicU64::new(0),
        stopped: AtomicBool::new(false),
        readers_ended: Mutex::new(0),
        reader_ended: Condvar::new(),
    };
    if !scan.read_all(output) {
        return ExitCode::FAILURE;
    }
    let items = scan.items.load(Relaxed);
    let unreadable = scan.unreadable.load(Relaxed);
    let mut directories = scan
        .work
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .directories;
    add_up(&mut directories);
    let bytes = directories[0].bytes;
    let smallest = (bytes / SMALLEST_PART).max(1);
    let tree = Line::Tree {
        items,
        bytes,
        unreadable,
        root: node_of(&directories, 0, smallest),
    };
    match write_line(output, &tree) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

impl Scan {
    /// Reads every directory with `THREADS` threads, writing a `Progress` line to `output`
    /// every `PROGRESS_EVERY` until they are done. Gives `false` when a line could not be
    /// written: the threads are stopped, and have ended when this returns.
    fn read_all(&self, output: &mut dyn Write) -> bool {
        thread::scope(|threads| {
            for _ in 0..THREADS {
                threads.spawn(|| {
                    self.run();
                    *lock(&self.readers_ended) += 1;
                    self.reader_ended.notify_all();
                });
            }
            loop {
                let progress = Line::Progress {
                    items: self.items.load(Relaxed),
                    bytes: self.bytes.load(Relaxed),
                };
                if write_line(output, &progress).is_err() {
                    self.stop();
                    return false;
                }
                let ended = lock(&self.readers_ended);
                let (ended, _) = self
                    .reader_ended
                    .wait_timeout_while(ended, PROGRESS_EVERY, |ended| *ended < THREADS)
                    .unwrap_or_else(PoisonError::into_inner);
                if *ended == THREADS {
                    return true;
                }
            }
        })
    }

    /// Stops the reading threads: each one ends after the entry it is at.
    fn stop(&self) {
        // Set under the lock, so a thread that is about to wait sees it or is woken.
        let work = lock(&self.work);
        self.stopped.store(true, Relaxed);
        drop(work);
        self.changed.notify_all();
    }

    /// One reading thread: takes a directory that waits and reads it, until none waits and no
    /// thread is reading one that could add more, or until the scan is stopped.
    fn run(&self) {
        loop {
            let (index, path) = {
                let mut work = lock(&self.work);
                loop {
                    if self.stopped.load(Relaxed) {
                        return;
                    }
                    if let Some(next) = work.waiting.pop() {
                        work.busy += 1;
                        break next;
                    }
                    if work.busy == 0 {
                        self.changed.notify_all();
                        return;
                    }
                    work = self
                        .changed
                        .wait(work)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            self.read(index, &path);
            lock(&self.work).busy -= 1;
            self.changed.notify_all();
        }
    }

    /// Reads the directory at `path`, which is `directory_index`: counts its files and adds
    /// the directories in it that are on a disk that is read to the work.
    fn read(&self, directory_index: usize, path: &Path) {
        let mut files: Vec<(String, u64)> = Vec::new();
        let mut subdirectories: Vec<(String, PathBuf)> = Vec::new();
        let Ok(entries) = fs::read_dir(path) else {
            self.unreadable.fetch_add(1, Relaxed);
            return;
        };
        for entry in entries.flatten() {
            if self.stopped.load(Relaxed) {
                return;
            }
            // Not followed when it is a link.
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            self.items.fetch_add(1, Relaxed);
            if metadata.is_dir() {
                let subdirectory = entry.path();
                if self.devices.contains(&metadata.dev())
                    && self.skipped.as_deref() != Some(subdirectory.as_path())
                    && !in_the_cloud(&metadata)
                {
                    subdirectories.push((name, subdirectory));
                }
                continue;
            }
            if metadata.nlink() > 1 && !lock(&self.linked).insert((metadata.dev(), metadata.ino()))
            {
                continue;
            }
            let bytes = metadata.blocks() * 512;
            self.bytes.fetch_add(bytes, Relaxed);
            files.push((name, bytes));
        }
        files.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        let others = files.split_off(files.len().min(FILES_PER_DIRECTORY));
        files.shrink_to_fit();

        let mut work = lock(&self.work);
        for (name, subdirectory) in subdirectories {
            let child = work.directories.len();
            work.directories.push(Directory {
                name,
                parent: directory_index,
                ..Directory::default()
            });
            work.directories[directory_index].directories.push(child);
            work.waiting.push((child, subdirectory));
        }
        let directory = &mut work.directories[directory_index];
        directory.other_files = others.len() as u64;
        directory.other_bytes = others.iter().map(|(_, bytes)| bytes).sum();
        directory.files = files;
    }
}

/// Adds each directory's files and everything below it into its `bytes` and `items`. From the
/// last to the first, so a directory is complete before it is added to the one it is in.
fn add_up(directories: &mut [Directory]) {
    for index in (0..directories.len()).rev() {
        let directory = &mut directories[index];
        let file_bytes: u64 = directory.files.iter().map(|(_, bytes)| bytes).sum();
        directory.bytes += file_bytes + directory.other_bytes;
        directory.items += directory.files.len() as u64
            + directory.other_files
            + directory.directories.len() as u64;
        if index > 0 {
            let (parent, bytes, items) = (directory.parent, directory.bytes, directory.items);
            directories[parent].bytes += bytes;
            directories[parent].items += items;
        }
    }
}

/// The tree node of the directory at `index`: its directories, then its files, each of at
/// least `smallest` bytes, and then one `Rest` for everything smaller.
fn node_of(directories: &[Directory], index: usize, smallest: u64) -> TreeNode {
    let directory = &directories[index];
    let mut rest_count = directory.other_files;
    let mut rest_bytes = directory.other_bytes;
    let mut children = Vec::new();
    for &child in &directory.directories {
        let child_bytes = directories[child].bytes;
        if child_bytes < smallest {
            rest_count += 1;
            rest_bytes += child_bytes;
            continue;
        }
        children.push(node_of(directories, child, smallest));
    }
    for (name, bytes) in &directory.files {
        if *bytes < smallest {
            rest_count += 1;
            rest_bytes += bytes;
            continue;
        }
        children.push(TreeNode::File {
            name: name.clone(),
            bytes: *bytes,
        });
    }
    if rest_bytes > 0 {
        children.push(TreeNode::Rest {
            count: rest_count,
            bytes: rest_bytes,
        });
    }
    TreeNode::Directory {
        name: directory.name.clone(),
        bytes: directory.bytes,
        items: directory.items,
        children,
    }
}
