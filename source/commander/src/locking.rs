//! Taking a lock that a panicking thread may have left poisoned, and taking one without waiting
//! for it longer than a given time.

use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

/// Locks `mutex`, also when a thread panicked while holding it: what it guards stays usable.
pub fn lock<Value>(mutex: &Mutex<Value>) -> MutexGuard<'_, Value> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Locks `mutex` if that can be done within `within`, trying again every millisecond; `None`
/// when another thread held it all that time. Also a poisoned lock is taken. It never waits for
/// the lock itself, so a thread that already holds it gets `None` instead of waiting forever.
pub fn try_lock_within<Value>(
    mutex: &Mutex<Value>,
    within: Duration,
) -> Option<MutexGuard<'_, Value>> {
    let deadline = Instant::now() + within;
    loop {
        match mutex.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => {}
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_held_by_this_thread_is_not_waited_for() {
        let mutex = Mutex::new(7);
        let held = lock(&mutex);
        assert!(try_lock_within(&mutex, Duration::from_millis(20)).is_none());
        drop(held);
        assert_eq!(
            try_lock_within(&mutex, Duration::from_millis(20)).map(|value| *value),
            Some(7)
        );
    }
}
