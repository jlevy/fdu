//! Copy-on-write chunked arena and pin-budget coordination for retained indexes.
//!
//! Detached indexes (one-shot CLI reports, snapshot loads, and standalone library indexes)
//! use [`Arena::Owned`] (`Vec<Slot>`) with zero additional indirection or synchronization.
//! Opened roots use [`Arena::Shared`], storing slots in fixed-size `Arc`-shared chunks
//! ([`CHUNK_SIZE`] = 256 slots per chunk, ~24 KiB inline at 96 B/slot) alongside
//! [`TrackedCow`] wrappers for auxiliary index metadata (`ControlTable`, extension
//! interner names, freshness marks, issues, and verified intervals).
//!
//! # Normal-Load Guarantee and Pressure Policy
//!
//! - **Zero-copy unpinned mutation:** When no [`PinnedIndex`](super::PinnedIndex) is live,
//!   every chunk and [`TrackedCow`] has `Arc::strong_count == 1`, so mutations modify
//!   storage in-place via `Arc::get_mut` with zero allocations and zero budget charges.
//! - **Normal load:** Concurrent report reads (bounded by
//!   [`PinPolicy::max_concurrent_pins`], default 8) take the index read guard only long
//!   enough to clone `O(len / CHUNK_SIZE)` chunk `Arc`s (`Index::pin`), release the read
//!   guard immediately, and execute both `volumes` capacity I/O and full report walks off
//!   the lock. Commits and lookups proceed concurrently without waiting while
//!   `retained_cow_bytes <= copy_budget_bytes` (default 64 MiB).
//! - **Pressure policy (pin cap and transitive copy budget):**
//!   - Every chunk or auxiliary structure forked away from a live pin records its exact
//!     transitive heap footprint (`TransitiveBytes`) on the detached `Arc<Tracked<T>>`.
//!     That charge is released automatically in `Drop` the moment the last pin referencing
//!     the historical allocation drops, so overlapping pins charge each historical chunk
//!     once and never leak bytes on early return or panic.
//!   - Writers reserve budget **before** acquiring the index `RwLock::write` guard via
//!     [`PinCoordinator::acquire_write_permit`]. Under budget exhaustion while pins are
//!     active, writers wait on the coordinator's leaf condvar with **no index lock held**
//!     (so active pins, point lookups, pin drops, and `close()` never block or deadlock),
//!     while pausing new pin admissions until either enough bytes free or active pins drain
//!     to zero (in which case the writer runs under [`WritePermit`] exclusive mode with
//!     zero copies).
//!   - Cancellation (`PinCoordinator::cancel`, invoked on `OpenedIndex::close`) wakes every
//!     waiting reader and writer immediately so shutdown can never stall behind a pinned
//!     walk or stalled capacity I/O.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, Index as OpsIndex, IndexMut as OpsIndexMut};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use crate::engine_contract::Issue;

/// Bit shift defining [`CHUNK_SIZE`] (`1 << 8 == 256` slots per chunk).
pub(crate) const CHUNK_SHIFT: usize = 8;

/// Fixed slot count per shared chunk (`256 * 96 B = 24 KiB` inline slot array).
pub(crate) const CHUNK_SIZE: usize = 1 << CHUNK_SHIFT;

const CHUNK_MASK: usize = CHUNK_SIZE - 1;

/// Default maximum number of concurrently active pinned reads on one opened root.
pub(crate) const DEFAULT_MAX_CONCURRENT_PINS: usize = 8;

/// Default transient copy-on-write heap budget across pinned versions (64 MiB).
pub(crate) const DEFAULT_PIN_COPY_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// Concurrency and memory bounds governing pinned reads on one opened root.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PinPolicy {
    /// Maximum number of concurrent active pins admitted at once.
    pub(crate) max_concurrent_pins: usize,
    /// Maximum transitive heap bytes retained by copy-on-write historical allocations
    /// before writers wait for active pins to drain.
    pub(crate) copy_budget_bytes: usize,
}

impl Default for PinPolicy {
    fn default() -> Self {
        Self {
            max_concurrent_pins: DEFAULT_MAX_CONCURRENT_PINS,
            copy_budget_bytes: DEFAULT_PIN_COPY_BUDGET_BYTES,
        }
    }
}

/// Snapshot of coordinator counters for stress verification and telemetry.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PinStats {
    pub(crate) active_pins: usize,
    pub(crate) retained_cow_bytes: usize,
    pub(crate) peak_retained_cow_bytes: usize,
    pub(crate) cow_forks: u64,
    pub(crate) budget_waits: u64,
    pub(crate) pin_waits: u64,
}

/// Returned by [`PinCoordinator::acquire_pin`] when the opened root is closing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PinCancelled;

#[derive(Debug, Default)]
struct PinCoordinatorState {
    active_pins: usize,
    retained_cow_bytes: usize,
    peak_retained_cow_bytes: usize,
    cow_forks: u64,
    budget_waits: u64,
    pin_waits: u64,
    exclusive_waiters: usize,
    exclusive_active: bool,
    cancelled: bool,
}

/// Leaf synchronization coordinator shared between an opened `IndexHandle`, its live
/// `Arena::Shared` / `TrackedCow` allocations, and every active `PinnedIndex`.
///
/// Lock order invariant: `PinCoordinator::state` is ALWAYS a leaf mutex. No code ever
/// acquires the index `RwLock` while holding `PinCoordinator::state`, and no code waits
/// on `PinCoordinator::changed` while holding the index `RwLock`.
#[derive(Debug)]
pub(crate) struct PinCoordinator {
    policy: PinPolicy,
    state: Mutex<PinCoordinatorState>,
    changed: Condvar,
}

impl PinCoordinator {
    pub(crate) fn new(policy: PinPolicy) -> Arc<Self> {
        let policy = PinPolicy {
            max_concurrent_pins: policy.max_concurrent_pins.max(1),
            copy_budget_bytes: policy.copy_budget_bytes,
        };
        Arc::new(Self {
            policy,
            state: Mutex::new(PinCoordinatorState::default()),
            changed: Condvar::new(),
        })
    }

    #[cfg(test)]
    pub(crate) fn policy(&self) -> PinPolicy {
        self.policy
    }

    #[cfg(test)]
    pub(crate) fn stats(&self) -> PinStats {
        let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        PinStats {
            active_pins: state.active_pins,
            retained_cow_bytes: state.retained_cow_bytes,
            peak_retained_cow_bytes: state.peak_retained_cow_bytes,
            cow_forks: state.cow_forks,
            budget_waits: state.budget_waits,
            pin_waits: state.pin_waits,
        }
    }

    /// Wake all threads waiting on pin concurrency or copy-budget pressure (shutdown).
    pub(crate) fn cancel(&self) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.cancelled = true;
        self.changed.notify_all();
    }

    /// Admit one pinned read before acquiring the index read guard.
    pub(crate) fn acquire_pin(self: &Arc<Self>) -> Result<PinLease, PinCancelled> {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut waited = false;
        while !state.cancelled
            && (state.active_pins >= self.policy.max_concurrent_pins
                || state.exclusive_waiters > 0
                || state.exclusive_active)
        {
            if !waited {
                state.pin_waits = state.pin_waits.saturating_add(1);
                waited = true;
            }
            state = self.changed.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        if state.cancelled {
            return Err(PinCancelled);
        }
        state.active_pins += 1;
        Ok(PinLease { coordinator: Arc::clone(self) })
    }

    /// Reserve copy-on-write headroom **before** acquiring the index write guard.
    ///
    /// Never called while holding `RwLock`. Under budget exhaustion while pins are active,
    /// waits off-lock until either enough historical bytes drop or all active pins exit
    /// (acquiring an exclusive permit that holds off new pins until the write completes).
    pub(crate) fn acquire_write_permit(self: &Arc<Self>, estimated_bytes: usize) -> WritePermit {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.cancelled {
            return WritePermit::concurrent();
        }
        if state.active_pins == 0 && state.exclusive_waiters == 0 && !state.exclusive_active {
            return WritePermit::concurrent();
        }
        let budget = self.policy.copy_budget_bytes;
        if state.exclusive_waiters == 0
            && !state.exclusive_active
            && state.retained_cow_bytes.saturating_add(estimated_bytes) <= budget
        {
            return WritePermit::concurrent();
        }

        // Budget pressure or another exclusive writer ahead: pause new pins and wait off-lock.
        state.budget_waits = state.budget_waits.saturating_add(1);
        state.exclusive_waiters += 1;
        while !state.cancelled
            && (state.exclusive_active
                || (state.active_pins > 0
                    && state.retained_cow_bytes.saturating_add(estimated_bytes) > budget))
        {
            state = self.changed.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        state.exclusive_waiters -= 1;

        if state.cancelled {
            self.changed.notify_all();
            return WritePermit::concurrent();
        }
        if state.active_pins == 0 {
            // Drain complete: hold new pins briefly across this commit for zero-copy write.
            state.exclusive_active = true;
            return WritePermit { coordinator: Some(Arc::clone(self)), exclusive: true };
        }
        // Enough historical bytes freed while pins remain active: proceed concurrently.
        self.changed.notify_all();
        WritePermit::concurrent()
    }

    fn charge(&self, bytes: usize) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.cow_forks = state.cow_forks.saturating_add(1);
        state.retained_cow_bytes = state.retained_cow_bytes.saturating_add(bytes);
        if state.retained_cow_bytes > state.peak_retained_cow_bytes {
            state.peak_retained_cow_bytes = state.retained_cow_bytes;
        }
    }

    fn release(&self, bytes: usize) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.retained_cow_bytes = state.retained_cow_bytes.saturating_sub(bytes);
        self.changed.notify_all();
    }
}

/// RAII lease representing one active [`PinnedIndex`](super::PinnedIndex).
///
/// Always declared LAST on `PinnedIndex` so every pinned `Arc<Tracked<...>>` drops and
/// releases its retained bytes *before* `active_pins` decrements and wakes waiters.
#[derive(Debug)]
pub(crate) struct PinLease {
    coordinator: Arc<PinCoordinator>,
}

impl Drop for PinLease {
    fn drop(&mut self) {
        let mut state =
            self.coordinator.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.active_pins = state.active_pins.saturating_sub(1);
        self.coordinator.changed.notify_all();
    }
}

/// RAII permit acquired before `RwLock::write`.
#[derive(Debug)]
pub(crate) struct WritePermit {
    coordinator: Option<Arc<PinCoordinator>>,
    exclusive: bool,
}

impl WritePermit {
    pub(crate) const fn concurrent() -> Self {
        Self { coordinator: None, exclusive: false }
    }
}

impl Drop for WritePermit {
    fn drop(&mut self) {
        if self.exclusive
            && let Some(coordinator) = &self.coordinator
        {
            let mut state =
                coordinator.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            state.exclusive_active = false;
            coordinator.changed.notify_all();
        }
    }
}

/// Exact transitive heap footprint of a copy-on-write value.
pub(super) trait TransitiveBytes {
    fn transitive_bytes(&self) -> usize;
}

impl TransitiveBytes for crate::control::ControlTable {
    fn transitive_bytes(&self) -> usize {
        self.transitive_heap_bytes()
    }
}

impl TransitiveBytes for Vec<Option<String>> {
    fn transitive_bytes(&self) -> usize {
        let heap: usize = self.iter().filter_map(|opt| opt.as_ref()).map(String::capacity).sum();
        std::mem::size_of::<Self>()
            .saturating_add(self.capacity().saturating_mul(std::mem::size_of::<Option<String>>()))
            .saturating_add(heap)
    }
}

impl TransitiveBytes for Vec<(PathBuf, i64)> {
    fn transitive_bytes(&self) -> usize {
        let heap: usize = self.iter().map(|(path, _)| path.capacity()).sum();
        std::mem::size_of::<Self>()
            .saturating_add(self.capacity().saturating_mul(std::mem::size_of::<(PathBuf, i64)>()))
            .saturating_add(heap)
    }
}

impl TransitiveBytes for BTreeSet<PathBuf> {
    fn transitive_bytes(&self) -> usize {
        let entries: usize = self
            .iter()
            .map(|path| path.capacity().saturating_add(std::mem::size_of::<PathBuf>() + 32))
            .sum();
        std::mem::size_of::<Self>().saturating_add(entries)
    }
}

impl<V> TransitiveBytes for BTreeMap<PathBuf, V> {
    fn transitive_bytes(&self) -> usize {
        let entries: usize = self
            .keys()
            .map(|path| path.capacity().saturating_add(std::mem::size_of::<(PathBuf, V)>() + 48))
            .sum();
        std::mem::size_of::<Self>().saturating_add(entries)
    }
}

impl TransitiveBytes for Vec<Issue> {
    fn transitive_bytes(&self) -> usize {
        let heap: usize = self
            .iter()
            .map(|issue| {
                issue
                    .message
                    .capacity()
                    .saturating_add(issue.path.as_ref().map_or(0, PathBuf::capacity))
            })
            .sum();
        std::mem::size_of::<Self>()
            .saturating_add(self.capacity().saturating_mul(std::mem::size_of::<Issue>()))
            .saturating_add(heap)
    }
}

impl<T: TransitiveBytes> TransitiveBytes for Vec<T> {
    fn transitive_bytes(&self) -> usize {
        let elements: usize = self.iter().map(TransitiveBytes::transitive_bytes).sum();
        std::mem::size_of::<Self>()
            .saturating_add(self.capacity().saturating_mul(std::mem::size_of::<T>()))
            .saturating_add(elements)
    }
}

/// Shared allocation carrying optional copy-on-write byte accounting.
#[derive(Debug)]
pub(super) struct Tracked<T> {
    value: T,
    coordinator: Option<Arc<PinCoordinator>>,
    /// Zero while owned by the live index; populated once if the writer forks away from
    /// this allocation while at least one pin shares it.
    detached_bytes: AtomicUsize,
}

impl<T> Tracked<T> {
    fn new(value: T, coordinator: Option<Arc<PinCoordinator>>) -> Arc<Self> {
        Arc::new(Self { value, coordinator, detached_bytes: AtomicUsize::new(0) })
    }

    /// Mark this allocation as detached historical state held by live pins.
    fn charge_detached(&self, bytes: usize) {
        if bytes > 0
            && let Some(coordinator) = &self.coordinator
            && self
                .detached_bytes
                .compare_exchange(0, bytes, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            coordinator.charge(bytes);
        }
    }
}

impl<T> Deref for Tracked<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl<T> Drop for Tracked<T> {
    fn drop(&mut self) {
        let bytes = *self.detached_bytes.get_mut();
        if bytes > 0
            && let Some(coordinator) = &self.coordinator
        {
            coordinator.release(bytes);
        }
    }
}

/// Copy-on-write cell for auxiliary index metadata (`ControlTable`, `ext_names`, etc.).
///
/// Cloning via `Clone` produces an independent untracked copy (for `Index::clone` /
/// detached snapshots) so a detached snapshot never shares or charges a live opened root's
/// [`PinCoordinator`]. Pinned reads share the underlying `Arc` via [`Self::pin`].
#[derive(Debug)]
pub(super) struct TrackedCow<T> {
    inner: Arc<Tracked<T>>,
}

impl<T> TrackedCow<T> {
    pub(super) fn new(value: T, coordinator: Option<Arc<PinCoordinator>>) -> Self {
        Self { inner: Tracked::new(value, coordinator) }
    }

    /// O(1) structural share for [`Index::pin`](super::Index::pin).
    pub(super) fn pin(&self) -> Arc<Tracked<T>> {
        Arc::clone(&self.inner)
    }

    /// Zero-copy mutable borrow when unshared; accounted copy-on-write fork when pinned.
    pub(super) fn make_mut(&mut self) -> &mut T
    where
        T: Clone + TransitiveBytes,
    {
        if Arc::strong_count(&self.inner) > 1 {
            let bytes = self.inner.value.transitive_bytes();
            self.inner.charge_detached(bytes);
            let cloned = self.inner.value.clone();
            let coordinator = self.inner.coordinator.clone();
            self.inner = Tracked::new(cloned, coordinator);
        }
        &mut Arc::get_mut(&mut self.inner)
            .expect("TrackedCow has unique ownership after copy-on-write fork")
            .value
    }

    /// Replace the value outright, charging the old allocation if a pin still holds it.
    pub(super) fn replace(&mut self, value: T)
    where
        T: TransitiveBytes,
    {
        if Arc::strong_count(&self.inner) > 1 {
            let bytes = self.inner.value.transitive_bytes();
            self.inner.charge_detached(bytes);
            let coordinator = self.inner.coordinator.clone();
            self.inner = Tracked::new(value, coordinator);
        } else {
            Arc::get_mut(&mut self.inner).expect("TrackedCow has unique ownership").value = value;
        }
    }
}

impl<T> Deref for TrackedCow<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner.value
    }
}

impl<T: Clone> Clone for TrackedCow<T> {
    fn clone(&self) -> Self {
        Self::new(self.inner.value.clone(), None)
    }
}

impl<T: Default> Default for TrackedCow<T> {
    fn default() -> Self {
        Self::new(T::default(), None)
    }
}

impl<T: PartialEq> PartialEq for TrackedCow<T> {
    fn eq(&self, other: &Self) -> bool {
        self.inner.value == other.inner.value
    }
}

impl<T: Eq> Eq for TrackedCow<T> {}

/// Chunked copy-on-write slot storage used by opened roots.
#[derive(Debug)]
pub(super) struct ChunkedArena<T> {
    chunks: Vec<Arc<Tracked<Vec<T>>>>,
    len: usize,
    coordinator: Option<Arc<PinCoordinator>>,
}

impl<T> ChunkedArena<T> {
    fn new(coordinator: Option<Arc<PinCoordinator>>) -> Self {
        Self { chunks: Vec::new(), len: 0, coordinator }
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }

    #[cfg(test)]
    fn capacity(&self) -> usize {
        self.chunks.iter().map(|chunk| chunk.value.capacity()).sum()
    }

    #[inline]
    fn get(&self, idx: usize) -> Option<&T> {
        if idx >= self.len {
            return None;
        }
        let chunk_idx = idx >> CHUNK_SHIFT;
        let offset = idx & CHUNK_MASK;
        self.chunks.get(chunk_idx).and_then(|chunk| chunk.value.get(offset))
    }

    fn chunk_mut(&mut self, chunk_idx: usize) -> &mut Vec<T>
    where
        T: Clone + TransitiveBytes,
    {
        if Arc::strong_count(&self.chunks[chunk_idx]) > 1 {
            let old = &self.chunks[chunk_idx];
            let bytes = old.value.transitive_bytes();
            old.charge_detached(bytes);
            let mut cloned =
                Vec::with_capacity(old.value.len().max(CHUNK_SIZE.min(old.value.capacity())));
            cloned.extend(old.value.iter().cloned());
            self.chunks[chunk_idx] = Tracked::new(cloned, self.coordinator.clone());
        }
        &mut Arc::get_mut(&mut self.chunks[chunk_idx])
            .expect("chunk has unique ownership after copy-on-write fork")
            .value
    }

    #[inline]
    fn get_mut(&mut self, idx: usize) -> Option<&mut T>
    where
        T: Clone + TransitiveBytes,
    {
        if idx >= self.len {
            return None;
        }
        let chunk_idx = idx >> CHUNK_SHIFT;
        let offset = idx & CHUNK_MASK;
        self.chunk_mut(chunk_idx).get_mut(offset)
    }

    fn push(&mut self, value: T)
    where
        T: Clone + TransitiveBytes,
    {
        let chunk_idx = self.len >> CHUNK_SHIFT;
        let offset = self.len & CHUNK_MASK;
        if offset == 0 {
            debug_assert_eq!(chunk_idx, self.chunks.len());
            let mut fresh = Vec::with_capacity(CHUNK_SIZE.min(16));
            fresh.push(value);
            self.chunks.push(Tracked::new(fresh, self.coordinator.clone()));
        } else {
            let chunk = self.chunk_mut(chunk_idx);
            if chunk.len() == chunk.capacity() && chunk.capacity() < CHUNK_SIZE {
                let next_cap = (chunk.capacity().saturating_mul(2)).clamp(16, CHUNK_SIZE);
                chunk.reserve_exact(next_cap - chunk.len());
            }
            chunk.push(value);
        }
        self.len += 1;
    }

    fn try_reserve_exact(&mut self, additional: usize) -> Result<(), ()> {
        let total = self.len.checked_add(additional).ok_or(())?;
        let target_chunks = total.div_ceil(CHUNK_SIZE);
        self.chunks
            .try_reserve_exact(target_chunks.saturating_sub(self.chunks.len()))
            .map_err(|_| ())
    }

    fn shrink_to_fit_tail(&mut self) {
        if let Some(last) = self.chunks.last_mut()
            && let Some(tracked) = Arc::get_mut(last)
        {
            tracked.value.shrink_to_fit();
        }
    }

    /// `O(len / CHUNK_SIZE)` structural share for [`Index::pin`](super::Index::pin).
    fn pin(&self) -> Self {
        Self {
            chunks: self.chunks.iter().map(Arc::clone).collect(),
            len: self.len,
            coordinator: self.coordinator.clone(),
        }
    }

    fn iter(&self) -> ChunkedIter<'_, T> {
        ChunkedIter { chunks: self.chunks.iter(), current: [].iter() }
    }

    fn for_each_mut(&mut self, mut visit: impl FnMut(&mut T))
    where
        T: Clone + TransitiveBytes,
    {
        for chunk_idx in 0..self.chunks.len() {
            for slot in self.chunk_mut(chunk_idx) {
                visit(slot);
            }
        }
    }
}

impl<T: Clone> Clone for ChunkedArena<T> {
    fn clone(&self) -> Self {
        // Detached clone: never share or charge the live index's coordinator.
        let chunks =
            self.chunks.iter().map(|chunk| Tracked::new(chunk.value.clone(), None)).collect();
        Self { chunks, len: self.len, coordinator: None }
    }
}

pub(super) struct ChunkedIter<'a, T> {
    chunks: std::slice::Iter<'a, Arc<Tracked<Vec<T>>>>,
    current: std::slice::Iter<'a, T>,
}

impl<'a, T> Iterator for ChunkedIter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(item) = self.current.next() {
                return Some(item);
            }
            let next_chunk = self.chunks.next()?;
            self.current = next_chunk.value.iter();
        }
    }
}

/// Slot storage for [`Index`](super::Index) and [`PinnedIndex`](super::PinnedIndex).
///
/// Detached indexes hold `Owned(Vec<T>)`; opened roots hold `Shared(ChunkedArena<T>)`.
#[derive(Clone, Debug)]
pub(super) enum Arena<T> {
    Owned(Vec<T>),
    Shared(ChunkedArena<T>),
}

impl<T> Arena<T> {
    pub(super) fn new_owned() -> Self {
        Self::Owned(Vec::new())
    }

    pub(super) fn new_shared(coordinator: Option<Arc<PinCoordinator>>) -> Self {
        Self::Shared(ChunkedArena::new(coordinator))
    }

    #[cfg(test)]
    pub(super) const fn is_shared(&self) -> bool {
        matches!(self, Self::Shared(_))
    }

    pub(super) fn coordinator(&self) -> Option<&Arc<PinCoordinator>> {
        match self {
            Self::Owned(_) => None,
            Self::Shared(chunked) => chunked.coordinator.as_ref(),
        }
    }

    #[inline]
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Owned(vec) => vec.len(),
            Self::Shared(chunked) => chunked.len(),
        }
    }

    #[cfg(test)]
    pub(super) fn capacity(&self) -> usize {
        match self {
            Self::Owned(vec) => vec.capacity(),
            Self::Shared(chunked) => chunked.capacity(),
        }
    }

    #[inline]
    pub(super) fn get(&self, idx: usize) -> Option<&T> {
        match self {
            Self::Owned(vec) => vec.get(idx),
            Self::Shared(chunked) => chunked.get(idx),
        }
    }

    #[inline]
    pub(super) fn get_mut(&mut self, idx: usize) -> Option<&mut T>
    where
        T: Clone + TransitiveBytes,
    {
        match self {
            Self::Owned(vec) => vec.get_mut(idx),
            Self::Shared(chunked) => chunked.get_mut(idx),
        }
    }

    pub(super) fn push(&mut self, value: T)
    where
        T: Clone + TransitiveBytes,
    {
        match self {
            Self::Owned(vec) => vec.push(value),
            Self::Shared(chunked) => chunked.push(value),
        }
    }

    pub(super) fn try_reserve_exact(&mut self, additional: usize) -> Result<(), ()> {
        match self {
            Self::Owned(vec) => vec.try_reserve_exact(additional).map_err(|_| ()),
            Self::Shared(chunked) => chunked.try_reserve_exact(additional),
        }
    }

    pub(super) fn shrink_to_fitted(&mut self, fitted: usize) {
        match self {
            Self::Owned(vec) => vec.shrink_to(fitted),
            Self::Shared(chunked) => chunked.shrink_to_fit_tail(),
        }
    }

    pub(super) fn split_at_mut_detached(&mut self, mid: usize) -> (&mut [T], &mut [T]) {
        match self {
            Self::Owned(vec) => vec.split_at_mut(mid),
            Self::Shared(_) => {
                unreachable!("merge_detached_descendants runs only on detached Owned arenas")
            }
        }
    }

    pub(super) fn iter(&self) -> ArenaIter<'_, T> {
        match self {
            Self::Owned(vec) => ArenaIter::Owned(vec.iter()),
            Self::Shared(chunked) => ArenaIter::Shared(chunked.iter()),
        }
    }

    pub(super) fn for_each_mut(&mut self, mut visit: impl FnMut(&mut T))
    where
        T: Clone + TransitiveBytes,
    {
        match self {
            Self::Owned(vec) => {
                for slot in vec {
                    visit(slot);
                }
            }
            Self::Shared(chunked) => chunked.for_each_mut(visit),
        }
    }

    /// Pin this arena for a concurrent off-lock read.
    ///
    /// On `Shared`, clones only the chunk pointer table (`O(len / CHUNK_SIZE)`).
    pub(super) fn pin(&self) -> Self
    where
        T: Clone,
    {
        match self {
            Self::Owned(vec) => Self::Owned(vec.clone()),
            Self::Shared(chunked) => Self::Shared(chunked.pin()),
        }
    }
}

pub(super) enum ArenaIter<'a, T> {
    Owned(std::slice::Iter<'a, T>),
    Shared(ChunkedIter<'a, T>),
}

impl<'a, T> Iterator for ArenaIter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Owned(iter) => iter.next(),
            Self::Shared(iter) => iter.next(),
        }
    }
}

impl<T> OpsIndex<usize> for Arena<T> {
    type Output = T;

    #[inline]
    fn index(&self, idx: usize) -> &Self::Output {
        self.get(idx).expect("arena slot index out of bounds")
    }
}

impl<T: Clone + TransitiveBytes> OpsIndexMut<usize> for Arena<T> {
    #[inline]
    fn index_mut(&mut self, idx: usize) -> &mut Self::Output {
        self.get_mut(idx).expect("arena slot index out of bounds")
    }
}
