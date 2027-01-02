//! Copy-on-write chunked arena and pin-concurrency gating for retained indexes.
//!
//! Detached indexes (one-shot CLI reports, snapshot loads, and standalone library indexes)
//! use [`Arena::Owned`] (`Vec<Slot>`) with zero additional indirection or synchronization.
//! Opened roots use [`Arena::Shared`], storing slots in fixed-size `Arc`-shared chunks
//! ([`CHUNK_SIZE`] = 256 slots per chunk, ~24 KiB inline at 96 B/slot) alongside
//! per-directory `Arc` sharing (`Entry::directory: Option<Arc<DirectoryEntry>>`,
//! `DirectoryEntry::children: Arc<DirectoryChildren>`) and plain `Arc`-shared auxiliary
//! index tables (`ext_names`, `controls`, `unreadable_control_paths`, `issues`).
//!
//! # Concurrency and Copy-on-Write Model
//!
//! - **Zero-copy unpinned mutation:** When no [`PinnedIndex`](super::PinnedIndex) is live,
//!   every chunk and auxiliary `Arc` has `Arc::strong_count == 1`, so mutations modify
//!   storage in-place via `Arc::get_mut` / `Arc::make_mut` with zero allocations.
//! - **Non-blocking writers under active pins:** Concurrent `Report` reads (bounded by
//!   [`PinGate`] with default [`DEFAULT_MAX_CONCURRENT_PINS`] = 8) acquire a [`PinLease`]
//!   off-lock before taking the index read guard, clone `O(len / CHUNK_SIZE)` chunk `Arc`s
//!   (`Index::pin_with_lease`), release the read guard immediately, and execute both
//!   `volumes` capacity I/O and full report walks off-lock. Writers never wait on pinned
//!   readers, eliminating reader/writer starvation cycles by construction; shallow
//!   per-directory sharing ensures single-file commits fork only touched slot chunks and
//!   ancestor roll-ups without cloning directory child maps or untouched sibling
//!   directories.
//! - **Shutdown liveness:** [`PinGate::cancel`] (invoked by `OpenedIndex::close`) wakes any
//!   readers waiting for a pin slot immediately so shutdown never stalls behind an active
//!   report walk or slow `volumes` `statfs`.

use std::ops::{Index as OpsIndex, IndexMut as OpsIndexMut};
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Bit shift defining [`CHUNK_SIZE`] (`1 << 8 == 256` slots per chunk).
pub(crate) const CHUNK_SHIFT: usize = 8;

/// Fixed slot count per shared chunk (`256 * 96 B = 24 KiB` inline slot array).
pub(crate) const CHUNK_SIZE: usize = 1 << CHUNK_SHIFT;

const CHUNK_MASK: usize = CHUNK_SIZE - 1;

/// Default maximum number of concurrently active pinned reads on one opened root.
pub(crate) const DEFAULT_MAX_CONCURRENT_PINS: usize = 8;

/// Snapshot of pin-gate counters for stress verification and unit tests.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PinStats {
    pub(crate) active_pins: usize,
    pub(crate) pin_waits: u64,
    pub(crate) cow_forks: u64,
}

/// Returned by [`PinGate::acquire_pin`] when the opened root is closing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PinCancelled;

#[derive(Debug, Default)]
struct PinGateState {
    active_pins: usize,
    waiting_pins: usize,
    pin_waits: u64,
    cancelled: bool,
}

/// Leaf concurrency gate bounding simultaneous [`PinnedIndex`](super::PinnedIndex) leases
/// on one opened root without ever blocking writers.
///
/// Lock order invariant: `PinGate::state` is always a leaf mutex. No code acquires the
/// index `RwLock` while holding `PinGate::state`, and no code waits on `PinGate::changed`
/// while holding the index `RwLock`.
#[derive(Debug)]
pub(crate) struct PinGate {
    max_concurrent_pins: usize,
    state: Mutex<PinGateState>,
    changed: Condvar,
    #[cfg(test)]
    cow_forks: AtomicU64,
}

impl PinGate {
    pub(crate) fn new(max_concurrent_pins: usize) -> Arc<Self> {
        Arc::new(Self {
            max_concurrent_pins: max_concurrent_pins.max(1),
            state: Mutex::new(PinGateState::default()),
            changed: Condvar::new(),
            #[cfg(test)]
            cow_forks: AtomicU64::new(0),
        })
    }

    #[cfg(test)]
    pub(crate) const fn max_concurrent_pins(&self) -> usize {
        self.max_concurrent_pins
    }

    #[cfg(test)]
    pub(crate) fn stats(&self) -> PinStats {
        let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        PinStats {
            active_pins: state.active_pins,
            pin_waits: state.pin_waits,
            cow_forks: self.cow_forks.load(Ordering::Relaxed),
        }
    }

    #[cfg(test)]
    fn record_cow_fork(&self) {
        self.cow_forks.fetch_add(1, Ordering::Relaxed);
    }

    /// Wake all readers waiting for a pin slot (shutdown).
    pub(crate) fn cancel(&self) {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.cancelled = true;
        if state.waiting_pins > 0 {
            self.changed.notify_all();
        }
    }

    /// Admit one pinned read before acquiring the index read guard.
    pub(crate) fn acquire_pin(self: &Arc<Self>) -> Result<PinLease, PinCancelled> {
        let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !state.cancelled && state.active_pins >= self.max_concurrent_pins {
            state.pin_waits = state.pin_waits.saturating_add(1);
            state.waiting_pins += 1;
            while !state.cancelled && state.active_pins >= self.max_concurrent_pins {
                state = self.changed.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            state.waiting_pins -= 1;
        }
        if state.cancelled {
            return Err(PinCancelled);
        }
        state.active_pins += 1;
        Ok(PinLease { gate: Arc::clone(self) })
    }
}

/// RAII lease representing one active [`PinnedIndex`](super::PinnedIndex).
///
/// Always declared LAST on `PinnedIndex` so every pinned `Arc` drops before `active_pins`
/// decrements and wakes a waiting reader.
#[derive(Debug)]
pub(crate) struct PinLease {
    gate: Arc<PinGate>,
}

impl Drop for PinLease {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.active_pins = state.active_pins.saturating_sub(1);
        if state.waiting_pins > 0 {
            self.gate.changed.notify_one();
        }
    }
}

/// Chunked copy-on-write slot storage used by opened roots.
#[derive(Debug)]
pub(super) struct ChunkedArena<T> {
    chunks: Vec<Arc<Vec<T>>>,
    len: usize,
    gate: Option<Arc<PinGate>>,
}

impl<T> ChunkedArena<T> {
    fn new(gate: Option<Arc<PinGate>>) -> Self {
        Self { chunks: Vec::new(), len: 0, gate }
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }

    #[cfg(test)]
    fn capacity(&self) -> usize {
        self.chunks.iter().map(|chunk| chunk.capacity()).sum()
    }

    #[cfg(test)]
    fn chunk_ptr(&self, chunk_idx: usize) -> Option<*const Vec<T>> {
        self.chunks.get(chunk_idx).map(Arc::as_ptr)
    }

    #[inline]
    fn get(&self, idx: usize) -> Option<&T> {
        if idx >= self.len {
            return None;
        }
        let chunk_idx = idx >> CHUNK_SHIFT;
        let offset = idx & CHUNK_MASK;
        self.chunks.get(chunk_idx).and_then(|chunk| chunk.get(offset))
    }

    fn chunk_mut(&mut self, chunk_idx: usize) -> &mut Vec<T>
    where
        T: Clone,
    {
        if Arc::strong_count(&self.chunks[chunk_idx]) > 1 {
            let old = &self.chunks[chunk_idx];
            let mut cloned = Vec::with_capacity(old.len().max(CHUNK_SIZE.min(old.capacity())));
            cloned.extend(old.iter().cloned());
            let next = Arc::new(cloned);
            #[cfg(test)]
            if let Some(gate) = &self.gate {
                gate.record_cow_fork();
            }
            self.chunks[chunk_idx] = next;
        }
        Arc::get_mut(&mut self.chunks[chunk_idx])
            .expect("chunk has unique ownership after copy-on-write fork")
    }

    #[inline]
    fn get_mut(&mut self, idx: usize) -> Option<&mut T>
    where
        T: Clone,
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
        T: Clone,
    {
        let chunk_idx = self.len >> CHUNK_SHIFT;
        let offset = self.len & CHUNK_MASK;
        if offset == 0 {
            debug_assert_eq!(chunk_idx, self.chunks.len());
            let mut fresh = Vec::with_capacity(CHUNK_SIZE.min(16));
            fresh.push(value);
            self.chunks.push(Arc::new(fresh));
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
            && let Some(vec) = Arc::get_mut(last)
        {
            vec.shrink_to_fit();
        }
    }

    /// `O(len / CHUNK_SIZE)` structural share for [`Index::pin_with_lease`](super::Index::pin_with_lease).
    fn pin(&self) -> Self {
        Self {
            chunks: self.chunks.iter().map(Arc::clone).collect(),
            len: self.len,
            gate: self.gate.clone(),
        }
    }

    fn iter(&self) -> ChunkedIter<'_, T> {
        ChunkedIter { chunks: self.chunks.iter(), current: [].iter() }
    }

    /// Visit only slots matching `predicate`, scanning each chunk read-only first so
    /// untouched chunks (for example file-only chunks during directory completeness passes)
    /// are never copy-on-write forked while pinned (`A6`).
    fn for_each_mut_if(
        &mut self,
        mut predicate: impl FnMut(&T) -> bool,
        mut visit: impl FnMut(&mut T),
    ) where
        T: Clone,
    {
        for chunk_idx in 0..self.chunks.len() {
            if !self.chunks[chunk_idx].iter().any(&mut predicate) {
                continue;
            }
            for slot in self.chunk_mut(chunk_idx) {
                if predicate(slot) {
                    visit(slot);
                }
            }
        }
    }
}

impl<T: Clone> Clone for ChunkedArena<T> {
    fn clone(&self) -> Self {
        // Detached clone: never share or hold the live opened root's pin gate or chunks.
        let chunks = self.chunks.iter().map(|chunk| Arc::new(chunk.as_ref().clone())).collect();
        Self { chunks, len: self.len, gate: None }
    }
}

pub(super) struct ChunkedIter<'a, T> {
    chunks: std::slice::Iter<'a, Arc<Vec<T>>>,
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
            self.current = next_chunk.iter();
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

    pub(super) fn new_shared(gate: Option<Arc<PinGate>>) -> Self {
        Self::Shared(ChunkedArena::new(gate))
    }

    #[cfg(test)]
    pub(super) const fn is_shared(&self) -> bool {
        matches!(self, Self::Shared(_))
    }

    #[cfg(test)]
    pub(super) fn chunk_ptr(&self, chunk_idx: usize) -> Option<*const Vec<T>> {
        match self {
            Self::Owned(_) => None,
            Self::Shared(chunked) => chunked.chunk_ptr(chunk_idx),
        }
    }

    pub(super) fn gate(&self) -> Option<&Arc<PinGate>> {
        match self {
            Self::Owned(_) => None,
            Self::Shared(chunked) => chunked.gate.as_ref(),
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
        T: Clone,
    {
        match self {
            Self::Owned(vec) => vec.get_mut(idx),
            Self::Shared(chunked) => chunked.get_mut(idx),
        }
    }

    pub(super) fn push(&mut self, value: T)
    where
        T: Clone,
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

    pub(super) fn for_each_mut_if(
        &mut self,
        mut predicate: impl FnMut(&T) -> bool,
        mut visit: impl FnMut(&mut T),
    ) where
        T: Clone,
    {
        match self {
            Self::Owned(vec) => {
                for slot in vec {
                    if predicate(slot) {
                        visit(slot);
                    }
                }
            }
            Self::Shared(chunked) => chunked.for_each_mut_if(predicate, visit),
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

impl<T: Clone> OpsIndexMut<usize> for Arena<T> {
    #[inline]
    fn index_mut(&mut self, idx: usize) -> &mut Self::Output {
        self.get_mut(idx).expect("arena slot index out of bounds")
    }
}
