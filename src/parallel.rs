//! Deterministic data parallelism on plain `std` threads (no extra dependency).
//!
//! Contract: every item is processed by exactly one thread and independently of
//! the others, so the outcome never depends on the thread count or on scheduling.
//! Callers that need to combine results must do it afterwards, in a fixed order.
//! Work is handed out in small chunks from a shared queue, so uneven items
//! (some countries cost much more than others) still balance across cores.
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

static OVERRIDE: AtomicUsize = AtomicUsize::new(0);
const MAX_AUTO_THREADS: usize = 8;
/// Worker stack, sized like a main thread's: script parsing and evaluation recurse.
const WORKER_STACK_BYTES: usize = 16 << 20;

/// Force a thread count (`None` = automatic). Used by tests to compare 1 vs N.
pub fn set_thread_override(threads: Option<usize>) {
    OVERRIDE.store(threads.unwrap_or(0), Ordering::Relaxed);
}

/// Threads to use: the test override, else `HOI4_THREADS`, else the core count
/// (at most 8; an Exynos 9611 has 4 fast and 4 slow cores).
pub fn thread_budget() -> usize {
    let forced = OVERRIDE.load(Ordering::Relaxed);
    if forced > 0 {
        return forced.min(64);
    }
    if let Some(n) = std::env::var("HOI4_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
    {
        return n.min(64);
    }
    std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_AUTO_THREADS)
}

pub fn for_each_mut<T: Send>(items: &mut [T], f: impl Fn(&mut T) + Sync) {
    for_each_mut_with(thread_budget(), items, f);
}

pub fn for_each_mut_with<T: Send>(threads: usize, items: &mut [T], f: impl Fn(&mut T) + Sync) {
    let threads = threads.min(items.len()).max(1);
    if threads == 1 {
        items.iter_mut().for_each(f);
        return;
    }
    let chunk = (items.len() / (threads * 4)).max(1);
    let queue = Mutex::new(items.chunks_mut(chunk));
    let work = || {
        loop {
            let part = queue.lock().unwrap_or_else(|e| e.into_inner()).next();
            match part {
                Some(part) => part.iter_mut().for_each(&f),
                None => break,
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            // If a thread cannot be started the others (and this one) take its chunks.
            let _ = std::thread::Builder::new()
                .stack_size(WORKER_STACK_BYTES)
                .spawn_scoped(scope, work);
        }
        work();
    });
}

/// Below this many items the work is done on the calling thread: starting threads
/// costs more than it saves.
pub const MIN_PARALLEL_ITEMS: usize = 256;

/// `items.iter().map(f).collect()` on several threads. Output order is the input
/// order, so the result is identical for any thread count.
pub fn map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    map_with(thread_budget(), items, f)
}

pub fn map_with<T: Sync, R: Send>(threads: usize, items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if threads <= 1 || items.len() < MIN_PARALLEL_ITEMS {
        return items.iter().map(f).collect();
    }
    let mut jobs: Vec<(&T, Option<R>)> = items.iter().map(|t| (t, None)).collect();
    for_each_mut_with(threads, &mut jobs, |(item, out)| *out = Some(f(item)));
    jobs.into_iter()
        .map(|(_, r)| r.expect("every item is processed exactly once"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost(n: u64) -> u64 {
        // Deliberately uneven work.
        (0..(n % 7) * 1000).fold(n, |a, b| a.wrapping_mul(31).wrapping_add(b))
    }

    #[test]
    fn results_are_identical_for_any_thread_count() {
        let reference: Vec<u64> = (0..1000u64).map(cost).collect();
        for threads in [1, 2, 3, 4, 8, 64, 5000] {
            let mut data: Vec<u64> = (0..1000).collect();
            for_each_mut_with(threads, &mut data, |x| *x = cost(*x));
            assert_eq!(data, reference, "{threads} threads");
        }
    }

    #[test]
    fn empty_and_tiny_inputs_work() {
        let mut empty: Vec<u32> = Vec::new();
        for_each_mut_with(8, &mut empty, |x| *x += 1);
        let mut one = vec![1u32];
        for_each_mut_with(8, &mut one, |x| *x += 1);
        assert_eq!(one, [2]);
    }

    #[test]
    fn every_item_is_visited_exactly_once() {
        let mut data = vec![0u32; 777];
        for_each_mut_with(6, &mut data, |x| *x += 1);
        assert!(data.iter().all(|x| *x == 1));
    }

    #[test]
    fn map_keeps_input_order_for_any_thread_count() {
        let items: Vec<u64> = (0..2000).collect();
        let reference: Vec<u64> = items.iter().map(|x| cost(*x)).collect();
        for threads in [1, 2, 4, 8] {
            assert_eq!(map_with(threads, &items, |x| cost(*x)), reference, "{threads} threads");
        }
        // Below the threshold the work stays on the calling thread.
        let few: Vec<u64> = (0..10).collect();
        assert_eq!(map_with(8, &few, |x| x + 1), (1..=10).collect::<Vec<u64>>());
    }

    #[test]
    fn thread_budget_is_always_at_least_one() {
        // Not asserting the override here: it is process-wide and tests run concurrently.
        assert!(thread_budget() >= 1);
    }
}
