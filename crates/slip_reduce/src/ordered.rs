//! Items made on several threads and used on the caller's, in order.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// What the threads of [`in_order`] share.
struct Shared<T> {
    /// The next item to make: `..started` have been handed out.
    started: usize,
    /// How many items have been used and dropped.
    dropped: usize,
    ready: BTreeMap<usize, T>,
    /// Used items: a maker drops them, for that is much of an item's cost.
    spent: Vec<T>,
    stop: bool,
}

struct Desk<T> {
    shared: Mutex<Shared<T>>,
    wake: Condvar,
}

impl<T> Desk<T> {
    fn lock(&self) -> MutexGuard<'_, Shared<T>> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, held: MutexGuard<'a, Shared<T>>) -> MutexGuard<'a, Shared<T>> {
        self.wake.wait(held).unwrap_or_else(PoisonError::into_inner)
    }
}

/// Ends the hand-out when the caller leaves, and when a maker panics, so that no thread
/// waits for one that is gone.
struct Leave<'a, T> {
    desk: &'a Desk<T>,
    maker: bool,
}

impl<T> Drop for Leave<'_, T> {
    fn drop(&mut self) {
        if !self.maker || std::thread::panicking() {
            self.desk.lock().stop = true;
            self.desk.wake.notify_all();
        }
    }
}

/// `each(i, make(i))` for each `i` below `count`, in that order and on the caller's thread,
/// up to the first error. The order of use is that of `i`, whichever thread ends first.
///
/// At most `threads` threads run, the caller's among them: `make` has the others. With one
/// it runs on the caller's, just before the item's use. An item is begun only when fewer
/// than `threads` begun before it are left, one in use or not dropped yet included. So
/// there are never more than `threads` at once.
///
/// # Errors
///
/// The first error of `each`. What was made after that item is dropped unused.
pub fn in_order<T: Send, E>(
    threads: usize,
    count: usize,
    make: impl Fn(usize) -> T + Sync,
    mut each: impl FnMut(usize, &mut T) -> Result<(), E>,
) -> Result<(), E> {
    let threads = threads.min(count + 1);
    if threads <= 1 {
        return (0..count).try_for_each(|i| each(i, &mut make(i)));
    }
    let shared =
        Shared { started: 0, dropped: 0, ready: BTreeMap::new(), spent: Vec::new(), stop: false };
    let desk = Desk { shared: Mutex::new(shared), wake: Condvar::new() };
    let work = || {
        let _leave = Leave { desk: &desk, maker: true };
        let mut held = desk.lock();
        while !held.stop {
            let i = held.started;
            if let Some(item) = held.spent.pop() {
                drop(held);
                drop(item);
                held = desk.lock();
                held.dropped += 1;
            } else if i < count && i < held.dropped + threads {
                held.started += 1;
                drop(held);
                let item = make(i);
                held = desk.lock();
                held.ready.insert(i, item);
            } else {
                held = desk.wait(held);
                continue;
            }
            desk.wake.notify_all();
        }
    };
    std::thread::scope(|scope| {
        let _leave = Leave { desk: &desk, maker: false };
        for _ in 1..threads {
            super::spawn(scope, work);
        }
        for i in 0..count {
            let mut held = desk.lock();
            let mut item = loop {
                if let Some(item) = held.ready.remove(&i) {
                    break item;
                }
                // Only a maker's panic stops the hand-out here. The scope raises it.
                if held.stop {
                    return Ok(());
                }
                held = desk.wait(held);
            };
            drop(held);
            each(i, &mut item)?;
            desk.lock().spent.push(item);
            desk.wake.notify_all();
        }
        Ok(())
    })
}

/// Runs `jobs`, each on a thread of its own when `apart`, while the caller's waits, else
/// one after the other.
pub fn all<const N: usize>(apart: bool, jobs: [Box<dyn FnOnce() + Send + '_>; N]) {
    if !apart {
        return jobs.into_iter().for_each(|job| job());
    }
    std::thread::scope(|scope| jobs.into_iter().for_each(|job| super::spawn(scope, job)));
}

#[cfg(test)]
mod tests {
    use super::in_order;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn items_are_used_in_order_and_few_are_there() {
        struct Item<'a>(usize, &'a AtomicUsize);
        impl Drop for Item<'_> {
            fn drop(&mut self) {
                self.1.fetch_sub(1, Ordering::SeqCst);
            }
        }
        for threads in [0, 1, 2, 7, 64] {
            for count in [0, 1, 2, 50] {
                let there = AtomicUsize::new(0);
                let mut seen = Vec::new();
                let make = |i| {
                    let others = there.fetch_add(1, Ordering::SeqCst);
                    assert!(others < threads.max(1), "{others} of {threads}");
                    Item(i * i, &there)
                };
                let done = in_order(threads, count, make, |i, item| {
                    seen.push((i, item.0));
                    Ok::<_, ()>(())
                });
                assert_eq!(done, Ok(()));
                assert_eq!(seen, (0..count).map(|i| (i, i * i)).collect::<Vec<_>>());
            }
        }
    }

    /// The first item is ready some time after the second, whose thread is at the third by
    /// then: the order of use is the same.
    #[test]
    fn a_later_item_that_is_ready_first_waits() {
        let (tell, third) = std::sync::mpsc::sync_channel(1);
        let third = std::sync::Mutex::new(third);
        let make = |i| {
            match i {
                0 => {
                    third.lock().unwrap().recv().unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                1 => (),
                _ => tell.send(()).unwrap(),
            }
            i
        };
        let mut seen = Vec::new();
        let done = in_order(3, 3, make, |i, item| {
            seen.push((i, *item));
            Ok::<_, ()>(())
        });
        assert_eq!((done, seen), (Ok(()), vec![(0, 0), (1, 1), (2, 2)]));
    }

    #[test]
    fn the_first_error_ends_it_and_a_panic_reaches_the_caller() {
        for threads in [1, 4] {
            let mut last = 0;
            let done = in_order(
                threads,
                100,
                |i| i,
                |i, _| {
                    last = i;
                    if i >= 5 { Err(i) } else { Ok(()) }
                },
            );
            assert_eq!((done, last), (Err(5), 5));
            let make = |i| assert_ne!(i, 7);
            let ended = catch_unwind(AssertUnwindSafe(|| {
                in_order(threads, 100, make, |_, ()| Ok::<_, ()>(()))
            }));
            assert!(ended.is_err());
        }
    }
}
