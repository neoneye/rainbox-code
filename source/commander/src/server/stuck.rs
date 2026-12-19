//! Workers that have not exited after their operation ended: those that were killed, and those
//! that wrote their last line and are given `STUCK_AFTER` to exit before they are killed. Which
//! places the stuck ones block (each its own place only), and how many there are. Pure: the
//! caller says what time it is.

use std::time::{Duration, Instant};

use crate::path::AbsolutePath;

/// How long after its kill a worker that has not exited counts as stuck; also how long a worker
/// that wrote its last line has to exit before it is killed.
pub const STUCK_AFTER: Duration = Duration::from_millis(500);

/// The most stuck workers there may be before every operation is refused as busy. Each one
/// holds a pipe and a thread of the server; this many, with `MAX_OPERATIONS` open, fit in the 256
/// open files that macOS gives a process started by launchd.
pub const MAX_STUCK: usize = 32;

/// How a worker that has not exited ended its operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    /// It wrote its last line and is let end.
    Finished,
    /// It was killed.
    Killed,
}

/// One worker whose operation ended and that has not exited yet.
struct EndedWorker {
    /// The worker's process id.
    worker_id: u32,
    /// The directory its operation was about.
    place: AbsolutePath,
    /// How its operation ended.
    ending: Ending,
    /// When it finished or was killed.
    since: Instant,
}

/// The workers whose operation ended and that have not exited yet, oldest first.
#[derive(Default)]
pub struct StuckWorkers {
    ended: Vec<EndedWorker>,
}

impl StuckWorkers {
    /// Notes that the worker `worker_id`, whose operation was about `place`, was killed `now`.
    pub fn killed(&mut self, worker_id: u32, place: AbsolutePath, now: Instant) {
        self.ended.push(EndedWorker {
            worker_id,
            place,
            ending: Ending::Killed,
            since: now,
        });
    }

    /// Notes that the worker `worker_id`, whose operation was about `place`, wrote its last
    /// line `now` and is let end.
    pub fn finished(&mut self, worker_id: u32, place: AbsolutePath, now: Instant) {
        self.ended.push(EndedWorker {
            worker_id,
            place,
            ending: Ending::Finished,
            since: now,
        });
    }

    /// The finished workers that have had `STUCK_AFTER` to exit and have not: from `now` on they
    /// count as killed, and the caller kills them.
    pub fn overdue(&mut self, now: Instant) -> Vec<u32> {
        let mut overdue = Vec::new();
        for worker in &mut self.ended {
            if worker.ending == Ending::Finished
                && now.saturating_duration_since(worker.since) >= STUCK_AFTER
            {
                worker.ending = Ending::Killed;
                worker.since = now;
                overdue.push(worker.worker_id);
            }
        }
        overdue
    }

    /// Notes that the worker `worker_id` has exited: its oldest entry goes.
    pub fn exited(&mut self, worker_id: u32) {
        if let Some(index) = self
            .ended
            .iter()
            .position(|worker| worker.worker_id == worker_id)
        {
            self.ended.remove(index);
        }
    }

    /// The place of a stuck worker when it is `place` itself, if there is one. Directories
    /// above and below a stuck worker's place are not blocked: the operation that hangs is
    /// usually on the parent of what is dead, so blocking what is below it could refuse a whole
    /// disk after one treemap of `/`. Each other directory tried on a dead volume costs one more
    /// process instead, up to `MAX_STUCK`.
    pub fn blocking(&self, place: &AbsolutePath, now: Instant) -> Option<&AbsolutePath> {
        self.stuck_at(now)
            .map(|worker| &worker.place)
            .find(|stuck_place| *stuck_place == place)
    }

    /// How many workers are stuck: killed at least `STUCK_AFTER` ago and not exited.
    pub fn count(&self, now: Instant) -> usize {
        self.stuck_at(now).count()
    }

    /// The workers that are stuck `now`.
    fn stuck_at(&self, now: Instant) -> impl Iterator<Item = &EndedWorker> {
        self.ended.iter().filter(move |worker| {
            worker.ending == Ending::Killed
                && now.saturating_duration_since(worker.since) >= STUCK_AFTER
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that must be absolute already.
    fn path(text: &str) -> AbsolutePath {
        AbsolutePath::try_from(text.to_string()).unwrap()
    }

    #[test]
    fn a_killed_worker_is_stuck_after_half_a_second() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/mnt/dead"), start);
        let place = path("/mnt/dead");

        assert_eq!(
            stuck.blocking(&place, start + Duration::from_millis(400)),
            None
        );
        assert_eq!(stuck.count(start + Duration::from_millis(400)), 0);
        assert_eq!(
            stuck.blocking(&place, start + Duration::from_millis(600)),
            Some(&place)
        );
        assert_eq!(stuck.count(start + Duration::from_millis(600)), 1);

        stuck.exited(7);
        assert_eq!(
            stuck.blocking(&place, start + Duration::from_millis(600)),
            None
        );
        assert_eq!(stuck.count(start + Duration::from_millis(600)), 0);
    }

    #[test]
    fn it_blocks_its_own_place() {
        let start = Instant::now();
        let later = start + Duration::from_secs(1);
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/mnt/dead/a"), start);

        assert_eq!(
            stuck.blocking(&path("/mnt/dead/a"), later),
            Some(&path("/mnt/dead/a"))
        );
    }

    #[test]
    fn it_does_not_block_a_directory_below_its_place() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/mnt/dead/a"), start);

        let later = start + Duration::from_secs(1);
        assert_eq!(stuck.blocking(&path("/mnt/dead/a/b"), later), None);
    }

    #[test]
    fn it_does_not_block_a_directory_above_its_place() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/mnt/dead/a"), start);

        let later = start + Duration::from_secs(1);
        assert_eq!(stuck.blocking(&path("/mnt/dead"), later), None);
        assert_eq!(stuck.blocking(&path("/"), later), None);
    }

    #[test]
    fn it_does_not_block_a_sibling_of_its_place() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/mnt/dead/a"), start);

        let later = start + Duration::from_secs(1);
        assert_eq!(stuck.blocking(&path("/mnt/dead/ab"), later), None);
        assert_eq!(stuck.blocking(&path("/mnt/dead/b"), later), None);
    }

    #[test]
    fn a_stuck_root_blocks_only_the_root() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/"), start);

        let later = start + Duration::from_secs(1);
        assert_eq!(stuck.blocking(&path("/"), later), Some(&path("/")));
        assert_eq!(stuck.blocking(&path("/Users/you"), later), None);
    }

    #[test]
    fn a_finished_worker_past_its_time_becomes_stuck() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        let place = path("/mnt/dead");
        stuck.finished(7, place.clone(), start);

        assert_eq!(
            stuck.overdue(start + Duration::from_millis(400)),
            Vec::<u32>::new()
        );
        assert_eq!(
            stuck.blocking(&place, start + Duration::from_millis(400)),
            None
        );
        let killed_at = start + Duration::from_millis(600);
        assert_eq!(stuck.overdue(killed_at), vec![7]);
        assert_eq!(stuck.overdue(killed_at), Vec::<u32>::new(), "killed once");
        assert_eq!(stuck.blocking(&place, killed_at), None);
        let later = killed_at + STUCK_AFTER;
        assert_eq!(stuck.blocking(&place, later), Some(&place));
        assert_eq!(stuck.count(later), 1);
    }

    #[test]
    fn a_finished_worker_that_exits_in_time_never_does() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        let place = path("/mnt/dead");
        stuck.finished(7, place.clone(), start);

        stuck.exited(7);
        let later = start + Duration::from_secs(5);
        assert_eq!(stuck.overdue(later), Vec::<u32>::new());
        assert_eq!(stuck.blocking(&place, later), None);
        assert_eq!(stuck.count(later), 0);
    }

    #[test]
    fn an_exit_takes_only_the_oldest_entry_of_its_id() {
        let start = Instant::now();
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/mnt/old"), start);
        stuck.killed(7, path("/mnt/new"), start + Duration::from_millis(100));

        stuck.exited(7);
        let later = start + Duration::from_secs(1);
        assert_eq!(stuck.blocking(&path("/mnt/old"), later), None);
        assert_eq!(
            stuck.blocking(&path("/mnt/new"), later),
            Some(&path("/mnt/new"))
        );
        assert_eq!(stuck.count(later), 1);
    }
}
