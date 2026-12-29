//! `--threads`: how many threads the verbs that draw several pages use, and
//! the ordered feed they take page results from.
//!
//! What a verb prints and writes is the same at every count: a job only
//! computes, results are consumed in page order on the thread that runs the
//! verb, and a panic a renderer catches on a worker prints nothing there —
//! the job runs again on the verb's thread in its turn, where a serial run
//! prints it.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The `--threads` value; 0 is every available core.
static REQUESTED: AtomicUsize = AtomicUsize::new(0);

/// Store `--threads`. Called once, before any subcommand runs.
pub(crate) fn set(threads: usize) {
    REQUESTED.store(threads, Ordering::Relaxed);
}

/// The `--threads` value: 0 is every available core, 1 is serial.
pub(crate) fn requested() -> usize {
    REQUESTED.load(Ordering::Relaxed)
}

/// Run `work(0)` … `work(jobs - 1)` on the `--threads` threads and give
/// `consume` the results in job order, on the calling thread.
///
/// `work` must only compute: no printing, no file writes. With one thread
/// each job runs when `consume` asks for its result, as a plain loop would.
pub(crate) fn in_order<R: Send, T>(
    jobs: usize,
    work: impl Fn(usize) -> R + Sync,
    consume: impl FnOnce(&mut dyn Iterator<Item = R>) -> T,
) -> T {
    pdfcer_render::parallel::in_order(requested(), jobs, work, |results| consume(results))
}

#[cfg(test)]
mod tests {
    use super::in_order;

    #[test]
    fn results_come_in_job_order_and_stop_when_the_consumer_does() {
        let all = in_order(40, |i| i * 3, |r| r.collect::<Vec<_>>());
        assert_eq!(all, (0..40).map(|i| i * 3).collect::<Vec<_>>());
        let some = in_order(40, |i| i, |r| r.take(5).collect::<Vec<_>>());
        assert_eq!(some, [0, 1, 2, 3, 4]);
    }
}
