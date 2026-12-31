//! Independent jobs on several threads, results taken in job order.
//!
//! # Contract
//!
//! - **Identical output.** A job's result is a function of its index alone,
//!   and results are handed over strictly in index order, so a caller sees
//!   the same values in the same order at every thread count and with the
//!   `parallel` Cargo feature on or off. Nothing is shared between jobs:
//!   every page render owns its budgets ([`crate::page_budget`]) and its
//!   [`crate::Diagnostics`].
//! - **`threads`.** `1` runs every job on the calling thread, each one when
//!   its result is asked for and not before. `0` asks for one worker per
//!   available core. Any other value is the number of workers. Never more
//!   workers than jobs.
//! - **Feature off, or `wasm32`.** Every request is treated as `1`: no thread
//!   is spawned and no threading item is named.
//! - **Bounded look-ahead.** Workers run at most [`LOOK_AHEAD`] jobs per
//!   worker ahead of the result last taken, so the results held at once do
//!   not grow with the job count.
//! - **Early stop.** When the consumer returns before taking every result,
//!   jobs not yet started are dropped; a job already running finishes and
//!   its result is discarded.
//! - **Panics.** A job that panics on a worker is run again on the calling
//!   thread when its result is asked for, so the panic surfaces where a
//!   serial run raises it. So is a job that caught its own panic, when the
//!   process's panic hook asked [`withhold_panic_on_worker`].
//! - **Stack.** Each worker has [`WORKER_STACK_BYTES`] of stack. A worker
//!   that cannot be spawned is done without; with none, the run is serial.

use pdfcer_model::page_tree::Page;
use pdfcer_model::view::DocumentView;

use crate::{RenderError, RenderOptions, RenderedPage, render_page_with_view};

/// Stack size of each worker thread, in bytes.
pub const WORKER_STACK_BYTES: usize = 64 << 20;

/// Jobs each worker may run ahead of the result last taken.
pub const LOOK_AHEAD: usize = 2;

/// The number of threads a request for `threads` runs `jobs` jobs on: `1`
/// when the calling thread does all the work, otherwise the worker count.
///
/// `threads == 0` asks for every available core. The answer is `1` without
/// the `parallel` feature, on `wasm32`, and for fewer than two jobs.
#[must_use]
pub fn worker_count(threads: usize, jobs: usize) -> usize {
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    {
        let wanted = if threads == 0 {
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
        } else {
            threads
        };
        wanted.min(jobs).max(1)
    }
    #[cfg(not(all(feature = "parallel", not(target_arch = "wasm32"))))]
    {
        let _ = (threads, jobs);
        1
    }
}

/// For a panic hook: whether to keep this panic's message off stderr.
///
/// `true` on a worker spawned by [`in_order`], and the worker's current job
/// is then run again on the calling thread when its result is asked for, so
/// a hook that prints only when this returns `false` prints each message
/// once, where a serial run prints it. Always `false` on any other thread,
/// without the `parallel` feature and on `wasm32`.
pub fn withhold_panic_on_worker() -> bool {
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    {
        let worker = pool::ON_WORKER.with(std::cell::Cell::get);
        if worker {
            pool::WITHHELD.with(|flag| flag.set(true));
        }
        worker
    }
    #[cfg(not(all(feature = "parallel", not(target_arch = "wasm32"))))]
    {
        false
    }
}

/// Whether the calling thread is a worker spawned by [`in_order`]. Always
/// `false` without the `parallel` feature and on `wasm32`.
#[must_use]
pub fn on_worker_thread() -> bool {
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    {
        pool::ON_WORKER.with(std::cell::Cell::get)
    }
    #[cfg(not(all(feature = "parallel", not(target_arch = "wasm32"))))]
    {
        false
    }
}

/// The results of the jobs [`in_order`] runs, yielded in job order: the
/// `n`th call to `next` returns job `n`'s result, blocking until it exists.
pub struct InOrder<'a, R> {
    next: usize,
    jobs: usize,
    work: &'a (dyn Fn(usize) -> R + Sync),
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    pool: Option<&'a pool::Shared<R>>,
}

impl<R> std::fmt::Debug for InOrder<'_, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InOrder")
            .field("next", &self.next)
            .field("jobs", &self.jobs)
            .finish_non_exhaustive()
    }
}

impl<R> Iterator for InOrder<'_, R> {
    type Item = R;

    fn next(&mut self) -> Option<R> {
        if self.next >= self.jobs {
            return None;
        }
        let index = self.next;
        self.next = index.saturating_add(1);
        #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
        if let Some(pool) = self.pool {
            return Some(match pool.take(index) {
                Ok(result) => result,
                // Raised again here, where a serial run raises it.
                Err(_) => (self.work)(index),
            });
        }
        Some((self.work)(index))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.jobs.saturating_sub(self.next);
        (left, Some(left))
    }
}

/// Run `work(0)`, `work(1)`, … `work(jobs - 1)` on up to `threads` threads
/// and hand `consume` their results in job order.
///
/// `consume` runs on the calling thread and takes results from the
/// [`InOrder`] iterator; what it returns is returned. `work` must give the
/// same result for an index however often and on whichever thread it is
/// called, and must not write to a stream `consume` also writes to. See the
/// module documentation for the meaning of `threads`, the look-ahead bound,
/// early stop and panics.
///
/// # Examples
///
/// ```
/// let squares =
///     pdfcer_render::parallel::in_order(4, 5, |i| i * i, |results| results.collect::<Vec<_>>());
/// assert_eq!(squares, [0, 1, 4, 9, 16]);
/// ```
pub fn in_order<R, T>(
    threads: usize,
    jobs: usize,
    work: impl Fn(usize) -> R + Sync,
    consume: impl FnOnce(&mut InOrder<'_, R>) -> T,
) -> T
where
    R: Send,
{
    #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
    {
        let workers = worker_count(threads, jobs);
        if workers > 1 {
            return pool::run(workers, jobs, &work, consume);
        }
    }
    #[cfg(not(all(feature = "parallel", not(target_arch = "wasm32"))))]
    let _ = threads;
    consume(&mut InOrder {
        next: 0,
        jobs,
        work: &work,
        #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
        pool: None,
    })
}

/// Rasterize `pages` of one document view on up to `threads` threads; the
/// result at index `i` is `pages[i]`'s, exactly as
/// [`render_page_with_view`] returns it.
///
/// Pixels, diagnostics and errors are identical at every `threads` value
/// (`1` is fully serial, `0` is every available core). All results are held
/// at once; a caller that writes each page out and drops it should drive
/// [`in_order`] itself.
#[must_use]
pub fn render_pages(
    view: &DocumentView<'_>,
    pages: &[Page],
    scale: f32,
    options: &RenderOptions,
    threads: usize,
) -> Vec<Result<RenderedPage, RenderError>> {
    in_order(
        threads,
        pages.len(),
        |index| {
            pages
                .get(index)
                .map(|page| render_page_with_view(view, page, scale, options))
        },
        |results| results.flatten().collect(),
    )
}

#[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
mod pool {
    use std::any::Any;
    use std::collections::BTreeMap;
    use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

    use super::{InOrder, LOOK_AHEAD, WORKER_STACK_BYTES};

    thread_local! {
        pub(super) static ON_WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// A panic message was withheld on this worker during its current job.
        pub(super) static WITHHELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    type Outcome<R> = Result<R, Box<dyn Any + Send>>;

    struct State<R> {
        /// The next job index no worker has started.
        claimed: usize,
        /// The number of results the consumer has taken.
        taken: usize,
        done: BTreeMap<usize, Outcome<R>>,
        stop: bool,
    }

    pub(super) struct Shared<R> {
        state: Mutex<State<R>>,
        /// Signalled when a result lands in `done`.
        ready: Condvar,
        /// Signalled when the consumer takes a result or stops.
        room: Condvar,
        jobs: usize,
        window: usize,
    }

    impl<R> Shared<R> {
        fn lock(&self) -> MutexGuard<'_, State<R>> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// The next job this worker may start, or `None` when the run is over.
        fn claim(&self) -> Option<usize> {
            let mut state = self.lock();
            loop {
                if state.stop || state.claimed >= self.jobs {
                    return None;
                }
                if state.claimed < state.taken.saturating_add(self.window) {
                    let index = state.claimed;
                    state.claimed = index.saturating_add(1);
                    return Some(index);
                }
                state = self
                    .room
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }

        fn work_loop(&self, work: &(dyn Fn(usize) -> R + Sync)) {
            ON_WORKER.with(|flag| flag.set(true));
            crate::declare_thread_stack(WORKER_STACK_BYTES);
            while let Some(index) = self.claim() {
                WITHHELD.with(|flag| flag.set(false));
                let outcome =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(index)));
                // A panic the job caught itself: run it again in its turn.
                let outcome = match outcome {
                    Ok(_) if WITHHELD.with(std::cell::Cell::get) => Err(Box::new(()) as _),
                    other => other,
                };
                self.lock().done.insert(index, outcome);
                self.ready.notify_all();
            }
        }

        /// Job `index`'s outcome, waiting for it. `index` must be the count
        /// of results taken so far, which keeps it inside the window.
        pub(super) fn take(&self, index: usize) -> Outcome<R> {
            let mut state = self.lock();
            let outcome = loop {
                if let Some(outcome) = state.done.remove(&index) {
                    break outcome;
                }
                state = self
                    .ready
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            };
            state.taken = index.saturating_add(1);
            drop(state);
            self.room.notify_all();
            outcome
        }
    }

    /// Ends the run when the consumer returns or unwinds, so the scope's
    /// join cannot wait on a worker parked for room.
    struct StopOnDrop<'a, R>(&'a Shared<R>);

    impl<R> Drop for StopOnDrop<'_, R> {
        fn drop(&mut self) {
            self.0.lock().stop = true;
            self.0.room.notify_all();
        }
    }

    /// Spawn up to `workers` threads over `jobs` jobs, give `consume` the
    /// ordered results, and return what it returns; serial when none spawns.
    pub(super) fn run<R: Send, T>(
        workers: usize,
        jobs: usize,
        work: &(dyn Fn(usize) -> R + Sync),
        consume: impl FnOnce(&mut InOrder<'_, R>) -> T,
    ) -> T {
        let shared = Shared {
            state: Mutex::new(State {
                claimed: 0,
                taken: 0,
                done: BTreeMap::new(),
                stop: false,
            }),
            ready: Condvar::new(),
            room: Condvar::new(),
            jobs,
            window: workers.saturating_mul(LOOK_AHEAD),
        };
        std::thread::scope(|scope| {
            let _stop = StopOnDrop(&shared);
            let spawned = (0..workers)
                .filter(|_| {
                    std::thread::Builder::new()
                        .stack_size(WORKER_STACK_BYTES)
                        .spawn_scoped(scope, || shared.work_loop(work))
                        .is_ok()
                })
                .count();
            consume(&mut InOrder {
                next: 0,
                jobs,
                work,
                pool: (spawned > 0).then_some(&shared),
            })
        })
    }
}
