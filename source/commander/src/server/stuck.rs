//! Workers that were killed and have not exited: which places they block, and how many there
//! are. Pure: the caller says what time it is.

use std::time::{Duration, Instant};

use crate::path::AbsolutePath;

/// How long after its kill a worker that has not exited counts as stuck.
pub const STUCK_AFTER: Duration = Duration::from_millis(500);

/// The most stuck workers there may be before every operation is refused as busy.
pub const MAX_STUCK: usize = 256;

/// One worker that was killed and has not exited yet.
struct KilledWorker {
    /// The worker's process id.
    worker_id: u32,
    /// The directory its operation was about.
    place: AbsolutePath,
    /// When it was killed.
    killed_at: Instant,
}

/// The workers that were killed and have not exited yet.
#[derive(Default)]
pub struct StuckWorkers {
    killed: Vec<KilledWorker>,
}

impl StuckWorkers {
    /// Notes that the worker `worker_id`, whose operation was about `place`, was killed `now`.
    pub fn killed(&mut self, worker_id: u32, place: AbsolutePath, now: Instant) {
        self.killed.push(KilledWorker {
            worker_id,
            place,
            killed_at: now,
        });
    }

    /// Notes that the worker `worker_id` has exited.
    pub fn exited(&mut self, worker_id: u32) {
        self.killed.retain(|worker| worker.worker_id != worker_id);
    }

    /// The place of a stuck worker that `place` is inside, if there is one.
    pub fn blocking(&self, place: &AbsolutePath, now: Instant) -> Option<&AbsolutePath> {
        self.stuck_at(now)
            .map(|worker| &worker.place)
            .find(|stuck_place| place.is_inside(stuck_place))
    }

    /// How many workers are stuck: killed more than `STUCK_AFTER` ago and not exited.
    pub fn count(&self, now: Instant) -> usize {
        self.stuck_at(now).count()
    }

    /// The workers that are stuck `now`.
    fn stuck_at(&self, now: Instant) -> impl Iterator<Item = &KilledWorker> {
        self.killed
            .iter()
            .filter(move |worker| now.saturating_duration_since(worker.killed_at) >= STUCK_AFTER)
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
    fn it_blocks_its_place_and_below_and_nothing_else() {
        let start = Instant::now();
        let later = start + Duration::from_secs(1);
        let mut stuck = StuckWorkers::default();
        stuck.killed(7, path("/mnt/dead/a"), start);

        for blocked in ["/mnt/dead/a", "/mnt/dead/a/b"] {
            assert_eq!(
                stuck.blocking(&path(blocked), later),
                Some(&path("/mnt/dead/a")),
                "{blocked}"
            );
        }
        for free in ["/mnt/dead", "/mnt/dead/ab", "/home"] {
            assert_eq!(stuck.blocking(&path(free), later), None, "{free}");
        }
    }
}
