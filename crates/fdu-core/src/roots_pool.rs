//! Several roots sharing one bounded pool of workers, and the promotion that hands one of
//! them all the caller's workers.
//!
//! A report over at least as many roots as it has workers runs them on a pool of that
//! many threads, each root on one thread with one scan worker and one analysis worker
//! (`H222`): many small roots then share the machine instead of each starting a thread
//! pool of its own. While roots are left to claim, a worker that finishes one takes the
//! next, so a large root on one worker leaves nobody idle. Once none is left, a worker
//! that finishes has nothing to do, and a large root still running is **promoted**: its
//! walk, reconciliation, or analysis continues where it is, from the state it has, with
//! the caller's own worker policy, the one it would have had walked alone. Nothing a
//! pooled root has read is discarded or read again. A narrowed population without
//! analysis is not pooled: its walk has one worker on either route, and each pool thread's
//! allocator would only hold memory of its own beside the indexes it built.
//!
//! The pool never runs more workers than the caller's budget. Every pooled root holds a
//! share of one [`Gate`] while it runs, and a promoted root gives its share up and takes
//! the gate whole: it waits until no other root holds a share, runs with every worker
//! while the other threads wait, and the pool resumes when it is done. Every other large
//! root is promoted too, at its next step, so it waits beside the first rather than
//! keeping it waiting on one worker, and the large roots then take every worker in turn.
//! A thread never upgrades a share it holds, and a waiting promotion stops new shares from
//! being taken, so neither a promotion nor a share can starve. A guard returns whatever a
//! root holds when the root ends, unwinding included, so a panic or failure in one root
//! never leaves another waiting.
//!
//! Which roots promote is operational only, as [`crate::ScanConfig::threads`] is: it
//! decides how many workers carry on a walk, never what the walk observes. So it is no
//! part of [`crate::query::Delivery`], [`crate::query::Workers`], a scan scope, or a
//! snapshot: a pooled root runs with a delivery of one worker each, and the root's thread
//! carries the caller's workers and its place in the pool in a per-thread context
//! ([`Claimed`]) that the routes ask when they choose their workers. Pool threads are
//! fresh scoped threads, the context lives exactly as long as the root's run, and a walk's
//! own worker threads never see it.

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Entries a pooled root walks on its one worker, the root not counted, before its walk is
/// promoted once no root is left to claim, if it has directories still to read; a
/// snapshot holding more is promoted before it is reconciled.
///
/// A promotion waits for the other roots running to finish or be promoted, with its own
/// worker idle, so it is worth it only for a root with more to read than they have.
/// Measured on a virtualized four-processor Linux host against v0.8.0, over 40 roots of
/// 1,200 and of 6,000 entries, six uneven roots, the 24 top-level directories of a kernel
/// tree, and 586 crates: 1,024, 2,048, and 4,096 were within the noise of each other; 2,048
/// was never slower than v0.8.0, where 4,096 and 1,024 each were by 1 to 3% once, and
/// 16,384 left the uneven roots 9% slower, a large root's tail running on one worker.
pub(crate) const PROMOTE_ENTRIES: u64 = 2048;

/// Candidates a pooled root analyzes on its one worker, once no root is left to claim;
/// with more left to read, its analysis is promoted to the caller's analysis workers.
///
/// 256 and 1,024 measured alike; 4,096 with 64 MiB left six uneven roots 12% slower than
/// v0.8.0.
pub(crate) const PROMOTE_CANDIDATES: u64 = 1024;

/// Bytes a pooled root's candidates left to read may hold, once no root is left to claim,
/// and still be analyzed on its one worker.
///
/// Analysis costs per byte as well as per file, so a root of few large files is promoted
/// on its bytes: 600 source files of 300 KB each took about twice as long on one worker
/// as v0.8.0 took with all of them. 4 MiB and 16 MiB measured alike.
pub(crate) const PROMOTE_BYTES: u64 = 16 * 1024 * 1024;

/// The workers the caller asked for, which a promoted root runs with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CallerWorkers {
    /// [`crate::query::Workers::scan`]: `None` for the adaptive pool.
    pub(crate) scan: Option<usize>,
    /// [`crate::query::Workers::analysis`]: zero for every available processor.
    pub(crate) analysis: usize,
}

/// Shares for the pooled roots, and the whole of it for one promoted root.
///
/// A mutex and a condition variable rather than [`std::sync::RwLock`], whose priority
/// policy the standard library leaves to each platform: here a waiting promotion is
/// explicitly preferred, so a steady supply of new roots cannot keep it waiting, and no
/// share is ever upgraded in place.
#[derive(Default)]
struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

#[derive(Default)]
struct GateState {
    /// Roots running in the pool on one worker each.
    shared: usize,
    /// Whether a promoted root holds every worker.
    whole: bool,
    /// Promotions waiting for the shares to drain.
    waiting: usize,
}

impl Gate {
    /// The gate's state; nothing panics while holding it, and its counts stay whole if
    /// something ever did.
    fn lock(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(
        &self,
        state: std::sync::MutexGuard<'a, GateState>,
    ) -> std::sync::MutexGuard<'a, GateState> {
        self.changed.wait(state).unwrap_or_else(PoisonError::into_inner)
    }

    /// Take a share, once no root holds or waits for the whole gate.
    fn share(&self) {
        let mut state = self.lock();
        while state.whole || state.waiting > 0 {
            state = self.wait(state);
        }
        state.shared += 1;
    }

    fn unshare(&self) {
        let mut state = self.lock();
        state.shared -= 1;
        if state.shared == 0 {
            self.changed.notify_all();
        }
    }

    /// Take the whole gate, once no share and no other promotion holds it. The caller holds
    /// no share.
    fn take_whole(&self) {
        let mut state = self.lock();
        state.waiting += 1;
        while state.whole || state.shared > 0 {
            state = self.wait(state);
        }
        state.waiting -= 1;
        state.whole = true;
    }

    fn release_whole(&self) {
        self.lock().whole = false;
        self.changed.notify_all();
    }
}

/// One report's pool: which roots are still to claim, which ran, and the gate.
pub(crate) struct Pool {
    gate: Gate,
    count: usize,
    /// The next position to claim.
    next: AtomicUsize,
    /// The lowest position whose run failed or found another root, after which no root is
    /// claimed, since the sequential route would never reach it.
    first_failure: AtomicUsize,
    caller: CallerWorkers,
    progress: Option<crate::Progress>,
    /// The positions of the roots claimed and not yet finished, so that the progress
    /// names one of them rather than one that has finished.
    running: Mutex<std::collections::BTreeSet<usize>>,
}

impl Pool {
    /// A pool over `count` roots for a caller that asked for `caller`'s workers, reporting
    /// which root holds them all through `progress`.
    pub(crate) fn new(
        count: usize,
        caller: CallerWorkers,
        progress: Option<&crate::Progress>,
    ) -> Arc<Self> {
        Arc::new(Self {
            gate: Gate::default(),
            count,
            next: AtomicUsize::new(0),
            first_failure: AtomicUsize::new(usize::MAX),
            caller,
            progress: progress.cloned(),
            running: Mutex::default(),
        })
    }

    /// Claim the next root for this thread, waiting while a promoted root holds every
    /// worker, or `None` once no root is left that the sequential route would reach.
    ///
    /// The claim installs this thread's context for the root's run and holds a share of
    /// the gate until it drops. The progress, if any, names the root once it has begun,
    /// unless a later one has.
    pub(crate) fn claim(self: &Arc<Self>) -> Option<Claimed> {
        let position = self.next.fetch_add(1, Ordering::SeqCst);
        if position >= self.count || position > self.first_failure.load(Ordering::SeqCst) {
            return None;
        }
        self.gate.share();
        {
            let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            running.insert(position);
            if let Some(progress) = &self.progress {
                progress.enter_root(position, self.count);
            }
        }
        CURRENT.with(|current| {
            let previous = current.borrow_mut().replace(Current {
                pool: Arc::clone(self),
                position,
                hold: Hold::Share,
            });
            debug_assert!(previous.is_none(), "one root at a time on a pool thread");
        });
        Some(Claimed { position, _thread: std::marker::PhantomData })
    }

    /// The root at `position` has finished: if the progress names it, name the latest
    /// root still running instead, which may be an earlier one, so that a poller is never
    /// shown a root nothing is working on while another runs.
    fn finish(&self, position: usize) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.remove(&position);
        if let Some(progress) = &self.progress
            && progress.names_root(position, self.count)
            && let Some(&latest) = running.last()
        {
            progress.work_on_root(latest, self.count);
        }
    }

    /// Claim no root after `position`: its run failed, or found another root.
    pub(crate) fn fail_at(&self, position: usize) {
        self.first_failure.fetch_min(position, Ordering::SeqCst);
    }

    /// Whether no root is left to claim, so a worker that finishes its root has nothing
    /// else to do: the pool's tail, where a large root is worth every worker.
    fn in_tail(&self) -> bool {
        let next = self.next.load(Ordering::SeqCst);
        next >= self.count || next > self.first_failure.load(Ordering::SeqCst)
    }
}

/// What a pooled root holds of the gate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hold {
    /// A share: the root runs on one worker beside the others.
    Share,
    /// Nothing, between giving a share up and taking the gate whole.
    Waiting,
    /// The whole gate: the root runs with every worker the caller asked for.
    Whole,
}

/// The root a pool thread is running, which every route on the thread asks.
struct Current {
    pool: Arc<Pool>,
    position: usize,
    hold: Hold,
}

std::thread_local! {
    /// The pooled root this thread is running, if any ([`Pool::claim`] to [`Claimed`]'s
    /// drop).
    static CURRENT: RefCell<Option<Current>> = const { RefCell::new(None) };
}

/// One root claimed from the pool, for as long as the root runs on this thread.
///
/// Dropping it, unwinding included, returns what the root holds of the gate and lifts
/// this thread's context; a root that unwinds also stops the pool claiming roots after it.
#[must_use = "the root's context lasts as long as the claim"]
pub(crate) struct Claimed {
    position: usize,
    /// The context is this thread's, so the claim stays on it.
    _thread: std::marker::PhantomData<*const ()>,
}

impl Claimed {
    /// The root's zero-based position in the report.
    pub(crate) const fn position(&self) -> usize {
        self.position
    }
}

impl Drop for Claimed {
    fn drop(&mut self) {
        let Some(current) = CURRENT.with(|current| current.borrow_mut().take()) else {
            return;
        };
        current.pool.finish(current.position);
        match current.hold {
            Hold::Share => current.pool.gate.unshare(),
            Hold::Whole => current.pool.gate.release_whole(),
            Hold::Waiting => {}
        }
        if std::thread::panicking() {
            current.pool.fail_at(current.position);
        }
    }
}

/// Whether the work on this thread is a pooled root's that may still be promoted: in a
/// pool, and not promoted yet.
pub(crate) fn may_promote() -> bool {
    CURRENT.with(|current| {
        current.borrow().as_ref().is_some_and(|current| current.hold == Hold::Share)
    })
}

/// Whether a pooled walk that has read `entries` and has directories left should be
/// promoted ([`walk_wants_workers`]).
pub(crate) fn walk_due(entries: u64) -> bool {
    due(|pool| walk_wants_workers(entries, pool.in_tail()))
}

/// Promote this thread's pooled root before it reconciles a snapshot of `entries`, the
/// root not counted, when one worker should not reconcile it ([`walk_wants_workers`]).
pub(crate) fn promote_to_reconcile(entries: u64) {
    if due(|pool| walk_wants_workers(entries, pool.in_tail())) {
        promote();
    }
}

/// Promote this thread's pooled root while `candidates` files of `bytes` are left for its
/// analysis to read, when one worker should not read them ([`analysis_wants_workers`]).
pub(crate) fn promote_to_analyze(candidates: u64, bytes: u64) {
    if due(|pool| analysis_wants_workers(candidates, bytes, pool.in_tail())) {
        promote();
    }
}

/// The analysis workers the caller asked for, while this thread's pooled root may still be
/// promoted: how many an analysis pass may yet run, to size what it shares with them.
pub(crate) fn promotable_analysis_workers() -> Option<usize> {
    CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .filter(|current| current.hold == Hold::Share)
            .map(|current| current.pool.caller.analysis)
    })
}

/// Whether a walk or reconciliation of `entries` should have every worker: past
/// [`PROMOTE_ENTRIES`], in the pool's tail, where the other workers have nothing to do.
const fn walk_wants_workers(entries: u64, tail: bool) -> bool {
    tail && entries > PROMOTE_ENTRIES
}

/// Whether analysis of `candidates` files of `bytes` should have every worker: past
/// [`PROMOTE_CANDIDATES`] or [`PROMOTE_BYTES`], in the pool's tail.
const fn analysis_wants_workers(candidates: u64, bytes: u64, tail: bool) -> bool {
    tail && (candidates > PROMOTE_CANDIDATES || bytes > PROMOTE_BYTES)
}

fn due(rule: impl FnOnce(&Pool) -> bool) -> bool {
    CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .is_some_and(|current| current.hold == Hold::Share && rule(&current.pool))
    })
}

/// Hand this thread's pooled root every worker the caller asked for: give its share up,
/// wait until no other root holds one, and take the gate whole until the root ends.
///
/// The run carries on where it is: from here, [`scan_threads`] and [`analysis_workers`]
/// answer with the caller's workers. Nothing outside a pool, or already promoted, changes.
pub(crate) fn promote() {
    let Some((pool, position)) = CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        let current = current.as_mut().filter(|current| current.hold == Hold::Share)?;
        current.hold = Hold::Waiting;
        Some((Arc::clone(&current.pool), current.position))
    }) else {
        return;
    };
    pool.gate.unshare();
    pool.gate.take_whole();
    CURRENT.with(|current| {
        if let Some(current) = current.borrow_mut().as_mut() {
            current.hold = Hold::Whole;
        }
    });
    // No other root runs now, so this is the one a poller should be shown.
    if let Some(progress) = &pool.progress {
        progress.work_on_root(position, pool.count);
    }
}

/// The scan workers a walk on this thread runs with, given the ones its configuration
/// names: the caller's once a pooled root is promoted, otherwise `configured`.
pub(crate) fn scan_threads(configured: Option<usize>) -> Option<usize> {
    promoted().map_or(configured, |caller| caller.scan)
}

/// The analysis workers a pass on this thread runs with, given the ones its request
/// names: the caller's once a pooled root is promoted, otherwise `configured`.
pub(crate) fn analysis_workers(configured: usize) -> usize {
    promoted().map_or(configured, |caller| caller.analysis)
}

fn promoted() -> Option<CallerWorkers> {
    CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .filter(|current| current.hold == Hold::Whole)
            .map(|current| current.pool.caller)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const CALLER: CallerWorkers = CallerWorkers { scan: Some(3), analysis: 5 };

    /// The progress names the furthest root begun, and when the root it names finishes, the
    /// furthest still running: never one that has finished while another runs.
    #[test]
    fn the_progress_names_a_root_still_running() {
        let progress = crate::Progress::new();
        let pool = Pool::new(3, CALLER, Some(&progress));
        let named = || progress.snapshot().root;
        let (finish, finished): (Vec<_>, Vec<_>) =
            (0..3).map(|_| std::sync::mpsc::channel::<()>()).unzip();
        let (began_tx, began_rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let finish = finish;
            let mut roots = Vec::new();
            for finished in finished {
                let (pool, began) = (&pool, began_tx.clone());
                roots.push(scope.spawn(move || {
                    let claimed = pool.claim().expect("a root");
                    began.send(()).expect("began");
                    finished.recv().ok();
                    drop(claimed);
                    began.send(()).expect("finished");
                }));
                began_rx.recv().expect("the root began");
            }
            assert_eq!(named(), Some((2, 3)), "the furthest begun");
            let end = |position: usize| {
                finish[position].send(()).expect("finish");
                began_rx.recv().expect("the root finished");
            };
            end(2);
            assert_eq!(named(), Some((1, 3)), "the furthest still running");
            end(0);
            assert_eq!(named(), Some((1, 3)), "a root before it finished");
            end(1);
            assert_eq!(named(), Some((1, 3)), "the last root to finish, with none running");
            for root in roots {
                root.join().expect("root");
            }
        });
    }

    /// The context exists only while a claim lives, on its own thread, and a promotion
    /// changes the workers only there.
    #[test]
    fn the_context_lives_as_long_as_the_claim_and_only_on_its_thread() {
        assert!(!may_promote());
        assert_eq!((scan_threads(Some(1)), analysis_workers(1)), (Some(1), 1));
        let pool = Pool::new(2, CALLER, None);
        let claimed = pool.claim().expect("a root");
        assert_eq!(claimed.position(), 0);
        assert!(may_promote());
        assert_eq!((scan_threads(Some(1)), analysis_workers(1)), (Some(1), 1), "not promoted");
        std::thread::scope(|scope| {
            scope.spawn(|| assert!(!may_promote(), "another thread sees no context"));
        });
        promote();
        assert!(!may_promote(), "promoted once");
        assert_eq!((scan_threads(Some(1)), analysis_workers(1)), (Some(3), 5));
        drop(claimed);
        assert!(!may_promote());
        assert_eq!((scan_threads(Some(1)), analysis_workers(1)), (Some(1), 1));
        let next = pool.claim().expect("the second root");
        assert_eq!(next.position(), 1);
        assert_eq!(scan_threads(None), None, "a fresh claim starts unpromoted");
        drop(next);
        assert!(pool.claim().is_none(), "no third root");
    }

    /// A root that unwinds lifts its context and returns its share, and the pool claims
    /// nothing after it.
    #[test]
    fn a_panicking_root_returns_its_hold_and_stops_later_claims() {
        let pool = Pool::new(4, CALLER, None);
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _claimed = pool.claim().expect("root 0");
            promote();
            panic!("a root's run panicked");
        }));
        assert!(unwound.is_err());
        assert!(!may_promote());
        assert_eq!(scan_threads(Some(1)), Some(1));
        assert!(pool.claim().is_none(), "nothing after the root that panicked");
        // The whole gate was returned: a share can be taken again at once.
        pool.gate.share();
        pool.gate.unshare();
    }

    /// A promotion waits for every share to go, takes the gate whole, and holds off new
    /// shares while it waits, so it cannot starve; once it is done the shares resume.
    #[test]
    fn a_promotion_waits_for_the_shares_and_holds_new_ones_off() {
        use std::sync::atomic::AtomicBool;
        let pool = Pool::new(3, CALLER, None);
        let (whole, late_shared) = (AtomicBool::new(false), AtomicBool::new(false));
        let (shared_tx, shared_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|scope| {
            // Owned here, so that a failed assertion lets root 0 finish rather than hang.
            let release_tx = release_tx;
            // Root 0 holds a share until told to finish.
            let pool_ref = &pool;
            scope.spawn(move || {
                let _claimed = pool_ref.claim().expect("root 0");
                shared_tx.send(()).expect("shared");
                release_rx.recv().expect("release");
            });
            shared_rx.recv().expect("root 0 is running");
            // Root 1 promotes and waits on root 0's share.
            let promoter = scope.spawn(|| {
                let _claimed = pool.claim().expect("root 1");
                promote();
                whole.store(true, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                whole.store(false, Ordering::SeqCst);
            });
            while pool.gate.lock().waiting == 0 {
                std::thread::yield_now();
            }
            // Root 2 cannot take a share while the promotion waits.
            let late = scope.spawn(|| {
                let _claimed = pool.claim().expect("root 2");
                late_shared.store(true, Ordering::SeqCst);
                assert!(!whole.load(Ordering::SeqCst), "a share beside the whole gate");
            });
            std::thread::sleep(Duration::from_millis(20));
            assert!(!late_shared.load(Ordering::SeqCst), "a share taken while a promotion waits");
            assert!(!whole.load(Ordering::SeqCst), "promoted while a share was held");
            assert_eq!(pool.gate.lock().shared, 1, "only root 0's share");
            release_tx.send(()).expect("finish root 0");
            promoter.join().expect("the promotion ran");
            late.join().expect("root 2 ran after it");
        });
        assert!(late_shared.load(Ordering::SeqCst), "root 2 took its share in the end");
        let state = pool.gate.lock();
        assert_eq!((state.shared, state.whole, state.waiting), (0, false, 0));
    }

    /// The thresholds: in the pool's tail, a walk past [`PROMOTE_ENTRIES`] and an analysis
    /// past either bound want every worker; nothing at a bound does, and nothing does
    /// while roots are left to claim.
    #[test]
    fn the_thresholds_decide_who_promotes() {
        assert!(!walk_wants_workers(PROMOTE_ENTRIES, true));
        assert!(walk_wants_workers(PROMOTE_ENTRIES + 1, true));
        assert!(!walk_wants_workers(u64::MAX, false));
        assert!(!analysis_wants_workers(PROMOTE_CANDIDATES, PROMOTE_BYTES, true));
        assert!(analysis_wants_workers(PROMOTE_CANDIDATES + 1, 0, true));
        assert!(analysis_wants_workers(1, PROMOTE_BYTES + 1, true));
        assert!(!analysis_wants_workers(u64::MAX, u64::MAX, false));
    }

    /// The tail begins once the last root is claimed, or once a root has failed and the
    /// roots after it will never be.
    #[test]
    fn the_tail_begins_once_no_root_is_left_to_claim() {
        let pool = Pool::new(3, CALLER, None);
        let first = pool.claim().expect("root 0");
        assert!(!pool.in_tail(), "roots 1 and 2 are still to claim");
        pool.fail_at(1);
        let second = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let claimed = pool.claim().expect("root 1, at the failure");
                    (claimed.position(), pool.in_tail())
                })
                .join()
                .expect("root 1")
        });
        assert_eq!(second, (1, true), "root 2 is after the failure");
        assert!(pool.claim().is_none());
        drop(first);
    }
}
