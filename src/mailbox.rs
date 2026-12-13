//! Hands work to a background thread. Only the newest item waits, so a slow moment never
//! builds up a delay.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

pub fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Mailbox<T> {
    slot: Mutex<(Option<T>, bool)>,
    wake: Condvar,
}

impl<T> Default for Mailbox<T> {
    fn default() -> Self {
        Mailbox { slot: Mutex::new((None, false)), wake: Condvar::new() }
    }
}

impl<T> Mailbox<T> {
    pub fn put(&self, item: T) {
        locked(&self.slot).0 = Some(item);
        self.wake.notify_one();
    }

    /// No more items: `take` answers `None` from now on.
    pub fn close(&self) {
        locked(&self.slot).1 = true;
        self.wake.notify_one();
    }

    /// Wait for the next item.
    pub fn take(&self) -> Option<T> {
        let mut slot = self
            .wake
            .wait_while(locked(&self.slot), |(item, closed)| item.is_none() && !*closed)
            .unwrap_or_else(PoisonError::into_inner);
        if slot.1 {
            return None;
        }
        slot.0.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_newest_and_ends_when_closed() {
        let mail = Mailbox::default();
        mail.put(1);
        mail.put(2);
        assert_eq!(mail.take(), Some(2));
        mail.close();
        assert_eq!(mail.take(), None);
    }
}
