//! Slot storage for an [`Index`](super::Index), and the pins that let a read walk one
//! version of an opened root without holding the index guard.
//!
//! A detached index keeps its slots in one vector, as it always has: nothing outside the
//! index's owner can see it while it changes, so nothing needs to share it.
//!
//! An opened root serves reads while commits land, and a read that walks the index
//! (a report with a selection, `recent`, several report views at once) can take as long
//! as the index is large. Holding the index's read guard for that long makes every commit
//! wait for the walk, and every later read wait for that commit. So an opened root keeps
//! its slots in [`CHUNK_SLOTS`]-slot chunks, each behind an [`Arc`], with the table of
//! chunks behind one more:
//!
//! - **A pin** takes the table with one reference-count increment, under the guard, and
//!   then reads it with no lock. Nothing it holds can change: the only way to a mutable
//!   slot is [`Arc::make_mut`], which copies whatever someone else still holds.
//! - **A writer** that finds the table or a chunk shared copies it once and mutates the
//!   copy, which it then owns, so a later write to the same chunk in the same pinned epoch
//!   copies nothing. With no pin live, every write is in place.
//!
//! Copies a writer makes while a pin is live stay alive until the pin drops. The arena
//! bounds them (`copy_budget`): once a writer has copied that many chunks since it last
//! saw no pin live, its next copy waits until every live pin is released, which is exactly
//! what a commit did before pins existed, and the count starts again.
//!
//! The design, the alternatives it was chosen over, and the measurements behind each
//! constant are in `plan-2026-11-30-fdu-pinned-reads.md`.

use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Slots in one chunk of shared storage.
///
/// One chunk is the unit a writer copies when a pin still holds it, so this trades the
/// cost of one copy (this many slots, each with its name and directory payload) against
/// the size of the chunk table, which a writer copies once per pinned version and which
/// costs one pointer per chunk. A one-file commit touches the chunks holding the file and
/// its ancestors, whatever their size.
pub(crate) const CHUNK_SLOTS: usize = 64;

/// Writers may copy one chunk in this many of the arena's chunks while pins hold the
/// originals, before a copy waits for every pin to be released.
///
/// So a pinned walk can at most add a quarter of the arena in copies, however much the
/// writer changes while it runs, and several overlapping walks at different versions
/// share that one allowance.
const PINNED_COPY_SHARE: usize = 4;

/// Copies a writer may always make while pins are live, whatever the arena's size.
///
/// A small index's quarter would make a writer wait for a walk after a handful of
/// copies; this many chunks hold 4,096 slots, a few hundred kilobytes.
const MIN_PINNED_COPIES: usize = 64;

/// How many chunks writers may copy while pins hold the originals.
fn copy_budget(chunks: usize) -> usize {
    (chunks / PINNED_COPY_SHARE).max(MIN_PINNED_COPIES)
}

/// An index's slots: owned by one vector, or shared in copy-on-write chunks.
#[derive(Debug)]
pub(crate) struct Arena<T> {
    storage: Storage<T>,
}

#[derive(Debug)]
enum Storage<T> {
    /// One vector: a detached index, which is never pinned.
    Owned(Vec<T>),
    /// Copy-on-write chunks: an opened root, which pins.
    Shared(Shared<T>),
}

/// Copy-on-write chunks. Every chunk but the last holds [`CHUNK_SLOTS`] slots.
struct Shared<T> {
    chunks: Arc<Vec<Arc<Vec<T>>>>,
    pins: Arc<PinRegistry>,
    /// Chunks copied since this arena last saw no pin live.
    copied: usize,
}

impl<T> fmt::Debug for Shared<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Shared")
            .field("chunks", &self.chunks.len())
            .field("copied", &self.copied)
            .finish_non_exhaustive()
    }
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self { storage: Storage::Owned(Vec::new()) }
    }
}

impl<T> From<Vec<T>> for Arena<T> {
    fn from(slots: Vec<T>) -> Self {
        Self { storage: Storage::Owned(slots) }
    }
}

impl<T: Clone> Clone for Arena<T> {
    /// A clone is an independent arena. Shared storage shares its chunks with it until
    /// either side writes one, and has its own pins.
    fn clone(&self) -> Self {
        let storage = match &self.storage {
            Storage::Owned(slots) => Storage::Owned(slots.clone()),
            Storage::Shared(shared) => Storage::Shared(Shared {
                chunks: Arc::clone(&shared.chunks),
                pins: Arc::default(),
                copied: 0,
            }),
        };
        Self { storage }
    }
}

impl<T: Clone> Arena<T> {
    /// Move the slots into shared storage, so the arena can be pinned.
    pub(crate) fn share(&mut self) {
        let Storage::Owned(slots) = &mut self.storage else { return };
        let mut slots = std::mem::take(slots).into_iter();
        let mut chunks = Vec::new();
        loop {
            let chunk: Vec<T> = slots.by_ref().take(CHUNK_SLOTS).collect();
            if chunk.is_empty() {
                break;
            }
            chunks.push(Arc::new(chunk));
        }
        self.storage =
            Storage::Shared(Shared { chunks: Arc::new(chunks), pins: Arc::default(), copied: 0 });
    }

    /// Whether the slots are in shared storage.
    #[cfg(test)]
    pub(crate) fn is_shared(&self) -> bool {
        matches!(self.storage, Storage::Shared(_))
    }

    pub(crate) fn len(&self) -> usize {
        match &self.storage {
            Storage::Owned(slots) => slots.len(),
            Storage::Shared(shared) => shared.chunks.last().map_or(0, |last| {
                (shared.chunks.len() - 1).saturating_mul(CHUNK_SLOTS).saturating_add(last.len())
            }),
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        match &self.storage {
            Storage::Owned(slots) => slots.get(index),
            Storage::Shared(shared) => {
                shared.chunks.get(index / CHUNK_SLOTS)?.get(index % CHUNK_SLOTS)
            }
        }
    }

    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        match &mut self.storage {
            Storage::Owned(slots) => slots.get_mut(index),
            Storage::Shared(shared) => shared.get_mut(index),
        }
    }

    pub(crate) fn push(&mut self, value: T) {
        match &mut self.storage {
            Storage::Owned(slots) => slots.push(value),
            Storage::Shared(shared) => shared.push(value),
        }
    }

    pub(crate) fn iter(&self) -> Iter<'_, T> {
        match &self.storage {
            Storage::Owned(slots) => Iter::Owned(slots.iter()),
            Storage::Shared(shared) => Iter::Shared(shared.chunks.iter().flat_map(chunk_slots)),
        }
    }

    /// Every slot, mutably. Shared storage first makes each chunk its own, which copies
    /// every chunk a pin holds, under the same budget as any other write.
    pub(crate) fn iter_mut(&mut self) -> IterMut<'_, T> {
        match &mut self.storage {
            Storage::Owned(slots) => IterMut::Owned(slots.iter_mut()),
            Storage::Shared(shared) => IterMut::Shared(shared.iter_mut()),
        }
    }

    /// One slot to read and another to write, at different positions.
    ///
    /// # Panics
    ///
    /// When the positions are equal or either is out of bounds.
    pub(crate) fn read_and_write(&mut self, read: usize, write: usize) -> (&T, &mut T) {
        assert_ne!(read, write, "a slot cannot be read and written at once");
        match &mut self.storage {
            Storage::Owned(slots) => {
                if read < write {
                    let (low, high) = slots.split_at_mut(write);
                    (&low[read], &mut high[0])
                } else {
                    let (low, high) = slots.split_at_mut(read);
                    (&high[0], &mut low[write])
                }
            }
            Storage::Shared(shared) => shared.read_and_write(read, write),
        }
    }

    /// The vector's capacity, or for shared storage its slots plus the room left in the
    /// last chunk: a shared arena never reserves more than one chunk ahead.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn capacity(&self) -> usize {
        match &self.storage {
            Storage::Owned(slots) => slots.capacity(),
            Storage::Shared(shared) => shared.chunks.last().map_or(0, |last| {
                (shared.chunks.len() - 1)
                    .saturating_mul(CHUNK_SLOTS)
                    .saturating_add(last.capacity())
            }),
        }
    }

    /// Release spare capacity beyond `min_capacity` slots, as [`Vec::shrink_to`] does.
    /// Shared storage reserves at most one chunk ahead, which it keeps.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn shrink_to(&mut self, min_capacity: usize) {
        if let Storage::Owned(slots) = &mut self.storage {
            slots.shrink_to(min_capacity);
        }
    }

    /// Take a pin: an arena that keeps every slot as it is now, whatever the writer does
    /// next, and the token that keeps the writer's copies counted until it drops.
    ///
    /// Shared storage takes one reference count. Owned storage, which nothing pins in
    /// practice, copies every slot.
    pub(crate) fn pin(&self) -> (Self, Option<PinToken>) {
        match &self.storage {
            Storage::Owned(slots) => (Self { storage: Storage::Owned(slots.clone()) }, None),
            Storage::Shared(shared) => (
                Self {
                    storage: Storage::Shared(Shared {
                        chunks: Arc::clone(&shared.chunks),
                        pins: Arc::default(),
                        copied: 0,
                    }),
                },
                Some(PinRegistry::enter(&shared.pins)),
            ),
        }
    }

    /// Chunks copied since this arena last saw no pin live.
    #[cfg(test)]
    pub(crate) fn copied(&self) -> usize {
        match &self.storage {
            Storage::Owned(_) => 0,
            Storage::Shared(shared) => shared.copied,
        }
    }
}

impl<T> std::ops::Index<usize> for Arena<T>
where
    T: Clone,
{
    type Output = T;

    fn index(&self, index: usize) -> &T {
        self.get(index).expect("arena index out of bounds")
    }
}

impl<T> std::ops::IndexMut<usize> for Arena<T>
where
    T: Clone,
{
    fn index_mut(&mut self, index: usize) -> &mut T {
        self.get_mut(index).expect("arena index out of bounds")
    }
}

impl<T: Clone> Shared<T> {
    fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        let (chunk, offset) = (index / CHUNK_SLOTS, index % CHUNK_SLOTS);
        if self.chunks.get(chunk)?.len() <= offset {
            return None;
        }
        let budget = copy_budget(self.chunks.len());
        let Self { chunks, pins, copied } = self;
        let chunk = &mut Arc::make_mut(chunks)[chunk];
        before_write(chunk, pins, copied, budget);
        Some(&mut Arc::make_mut(chunk)[offset])
    }

    fn push(&mut self, value: T) {
        let budget = copy_budget(self.chunks.len());
        let Self { chunks, pins, copied } = self;
        let chunks = Arc::make_mut(chunks);
        match chunks.last_mut() {
            Some(last) if last.len() < CHUNK_SLOTS => {
                before_write(last, pins, copied, budget);
                let last = Arc::make_mut(last);
                // A copy has exactly the copied slots' capacity; give the tail room to fill.
                last.reserve_exact(CHUNK_SLOTS - last.len());
                last.push(value);
            }
            Some(_) | None => {
                let mut chunk = Vec::with_capacity(CHUNK_SLOTS);
                chunk.push(value);
                chunks.push(Arc::new(chunk));
            }
        }
    }

    fn iter_mut(&mut self) -> Box<dyn Iterator<Item = &mut T> + '_> {
        let budget = copy_budget(self.chunks.len());
        let Self { chunks, pins, copied } = self;
        Box::new(Arc::make_mut(chunks).iter_mut().flat_map(move |chunk| {
            before_write(chunk, pins, copied, budget);
            Arc::make_mut(chunk).iter_mut()
        }))
    }

    fn read_and_write(&mut self, read: usize, write: usize) -> (&T, &mut T) {
        let (read_chunk, read_offset) = (read / CHUNK_SLOTS, read % CHUNK_SLOTS);
        let (write_chunk, write_offset) = (write / CHUNK_SLOTS, write % CHUNK_SLOTS);
        let budget = copy_budget(self.chunks.len());
        let Self { chunks, pins, copied } = self;
        let chunks = Arc::make_mut(chunks);
        match read_chunk.cmp(&write_chunk) {
            std::cmp::Ordering::Equal => {
                let chunk = &mut chunks[write_chunk];
                before_write(chunk, pins, copied, budget);
                let chunk = Arc::make_mut(chunk);
                if read_offset < write_offset {
                    let (low, high) = chunk.split_at_mut(write_offset);
                    (&low[read_offset], &mut high[0])
                } else {
                    let (low, high) = chunk.split_at_mut(read_offset);
                    (&high[0], &mut low[write_offset])
                }
            }
            std::cmp::Ordering::Less => {
                let (low, high) = chunks.split_at_mut(write_chunk);
                before_write(&mut high[0], pins, copied, budget);
                (&low[read_chunk][read_offset], &mut Arc::make_mut(&mut high[0])[write_offset])
            }
            std::cmp::Ordering::Greater => {
                let (low, high) = chunks.split_at_mut(read_chunk);
                before_write(&mut low[write_chunk], pins, copied, budget);
                (&high[0][read_offset], &mut Arc::make_mut(&mut low[write_chunk])[write_offset])
            }
        }
    }
}

/// Account for a write to `chunk`, which copies it if anyone else still holds it.
///
/// A copy is counted while pins are live. Past the budget, the write first waits until no
/// pin is live: the writer holds the index's write guard, so no new pin can start, and a
/// pinned read never takes the guard, so every live pin finishes. After that wait the pins
/// have dropped their chunks, so the write is usually in place.
fn before_write<T>(chunk: &mut Arc<Vec<T>>, pins: &PinRegistry, copied: &mut usize, budget: usize) {
    if Arc::get_mut(chunk).is_some() {
        return;
    }
    if pins.live() == 0 {
        // Only a clone of this index holds it: copying is what the clone's owner asked
        // for, and no pin needs bounding.
        *copied = 0;
    } else if *copied >= budget {
        pins.wait_until_released();
        *copied = 0;
        if Arc::get_mut(chunk).is_some() {
            return;
        }
    }
    *copied += 1;
}

fn chunk_slots<T>(chunk: &Arc<Vec<T>>) -> std::slice::Iter<'_, T> {
    chunk.iter()
}

/// Every slot in position order.
pub(crate) enum Iter<'a, T> {
    Owned(std::slice::Iter<'a, T>),
    #[allow(clippy::type_complexity)] // The concrete type keeps iteration unboxed.
    Shared(
        std::iter::FlatMap<
            std::slice::Iter<'a, Arc<Vec<T>>>,
            std::slice::Iter<'a, T>,
            fn(&'a Arc<Vec<T>>) -> std::slice::Iter<'a, T>,
        >,
    ),
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        match self {
            Self::Owned(slots) => slots.next(),
            Self::Shared(slots) => slots.next(),
        }
    }
}

/// Every slot in position order, mutably.
pub(crate) enum IterMut<'a, T> {
    Owned(std::slice::IterMut<'a, T>),
    Shared(Box<dyn Iterator<Item = &'a mut T> + 'a>),
}

impl<'a, T> Iterator for IterMut<'a, T> {
    type Item = &'a mut T;

    fn next(&mut self) -> Option<&'a mut T> {
        match self {
            Self::Owned(slots) => slots.next(),
            Self::Shared(slots) => slots.next(),
        }
    }
}

impl<'a, T: Clone> IntoIterator for &'a Arena<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Arena<T> {
    type Item = &'a mut T;
    type IntoIter = IterMut<'a, T>;

    fn into_iter(self) -> IterMut<'a, T> {
        self.iter_mut()
    }
}

/// The pins live on one shared arena, which a writer over budget waits on.
#[derive(Debug, Default)]
struct PinRegistry {
    live: Mutex<usize>,
    released: Condvar,
}

impl PinRegistry {
    fn enter(pins: &Arc<Self>) -> PinToken {
        let mut live = pins.live.lock().unwrap_or_else(PoisonError::into_inner);
        *live += 1;
        drop(live);
        #[cfg(debug_assertions)]
        PINS_HELD.with(|held| held.set(held.get() + 1));
        PinToken { pins: Arc::clone(pins), _same_thread: PhantomData }
    }

    fn live(&self) -> usize {
        // The count is changed only by whole increments and decrements, so a lock a
        // panicking thread poisoned still holds a correct count.
        *self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_until_released(&self) {
        #[cfg(debug_assertions)]
        PINS_HELD.with(|held| {
            assert_eq!(held.get(), 0, "a writer holding a pin would wait for itself");
        });
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        while *live > 0 {
            live = self.released.wait(live).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[cfg(debug_assertions)]
std::thread_local! {
    /// Pins this thread holds, so a writer that would wait for its own pin fails loudly
    /// rather than hanging.
    static PINS_HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One live pin. Dropping it releases the pin, after the pinned arena it accompanies.
///
/// It stays on the thread that took it, which is what lets debug builds count the pins a
/// thread holds.
pub(crate) struct PinToken {
    pins: Arc<PinRegistry>,
    _same_thread: PhantomData<*const ()>,
}

impl fmt::Debug for PinToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PinToken").finish_non_exhaustive()
    }
}

impl Drop for PinToken {
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        PINS_HELD.with(|held| held.set(held.get().saturating_sub(1)));
        let mut live = self.pins.live.lock().unwrap_or_else(PoisonError::into_inner);
        *live = live.saturating_sub(1);
        if *live == 0 {
            self.pins.released.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(len: usize) -> Arena<u64> {
        let mut arena = Arena::from((0..len as u64).collect::<Vec<_>>());
        arena.share();
        arena
    }

    #[test]
    fn shared_storage_reads_and_writes_as_owned_storage_does() {
        for len in [0, 1, CHUNK_SLOTS - 1, CHUNK_SLOTS, CHUNK_SLOTS + 1, 5 * CHUNK_SLOTS + 3] {
            let mut owned = Arena::from((0..len as u64).collect::<Vec<_>>());
            let mut shared = shared(len);
            assert_eq!(shared.len(), owned.len());
            assert!(shared.iter().eq(owned.iter()), "len {len}");
            for index in 0..len + 2 {
                assert_eq!(shared.get(index), owned.get(index), "len {len} index {index}");
            }
            for value in 0..2 * CHUNK_SLOTS as u64 {
                owned.push(value);
                shared.push(value);
            }
            for slot in &mut owned {
                *slot *= 3;
            }
            for slot in &mut shared {
                *slot *= 3;
            }
            if len > 1 {
                *owned.get_mut(len - 1).expect("owned") += 1;
                *shared.get_mut(len - 1).expect("shared") += 1;
            }
            assert!(shared.iter().eq(owned.iter()), "len {len}");
            assert_eq!(shared.len(), owned.len());
        }
    }

    #[test]
    fn a_pin_keeps_every_slot_as_it_was_whatever_the_writer_does() {
        let mut arena = shared(3 * CHUNK_SLOTS + 7);
        let before: Vec<u64> = arena.iter().copied().collect();
        let (pinned, token) = arena.pin();
        for slot in &mut arena {
            *slot += 1_000;
        }
        for value in 0..CHUNK_SLOTS as u64 {
            arena.push(value);
        }
        *arena.get_mut(0).expect("first") = 7;
        assert!(pinned.iter().copied().eq(before.iter().copied()));
        assert_eq!(pinned.len(), before.len());
        assert_ne!(arena.get(0), pinned.get(0));
        drop(token);
    }

    #[test]
    fn a_write_with_no_pin_live_copies_nothing() {
        let mut arena = shared(4 * CHUNK_SLOTS);
        let (pinned, token) = arena.pin();
        drop(pinned);
        drop(token);
        for slot in &mut arena {
            *slot += 1;
        }
        arena.push(1);
        assert_eq!(arena.copied(), 0);
    }

    #[test]
    fn a_chunk_is_copied_at_most_once_per_pinned_version() {
        let mut arena = shared(4 * CHUNK_SLOTS);
        let (pinned, token) = arena.pin();
        for _ in 0..10 {
            *arena.get_mut(1).expect("slot") += 1;
            *arena.get_mut(2).expect("slot") += 1;
        }
        assert_eq!(arena.copied(), 1, "two slots of one chunk, written ten times each");
        *arena.get_mut(CHUNK_SLOTS).expect("slot") += 1;
        assert_eq!(arena.copied(), 2);
        assert_eq!(pinned.get(1), Some(&1));
        drop((pinned, token));
    }

    #[test]
    fn owned_storage_never_counts_a_copy() {
        let mut arena = Arena::from(vec![1_u64, 2, 3]);
        let (pinned, token) = arena.pin();
        assert!(token.is_none());
        *arena.get_mut(0).expect("slot") = 9;
        assert_eq!(pinned.get(0), Some(&1));
        assert_eq!(arena.copied(), 0);
        assert!(!arena.is_shared());
    }

    #[test]
    fn read_and_write_reach_the_same_slots_in_both_storages() {
        let len = 3 * CHUNK_SLOTS;
        for (read, write) in [(0, 1), (1, 0), (2, CHUNK_SLOTS + 2), (CHUNK_SLOTS + 2, 2)] {
            let mut owned = Arena::from((0..len as u64).collect::<Vec<_>>());
            let mut shared = shared(len);
            let (pinned, token) = shared.pin();
            let (seen, written) = owned.read_and_write(read, write);
            *written += *seen;
            let (seen, written) = shared.read_and_write(read, write);
            *written += *seen;
            assert!(shared.iter().eq(owned.iter()), "read {read} write {write}");
            assert_eq!(pinned.get(write), Some(&(write as u64)));
            drop((pinned, token));
        }
    }

    #[test]
    fn a_writer_past_its_budget_waits_for_the_pins_then_writes_in_place() {
        let chunks = MIN_PINNED_COPIES + 8;
        let mut arena = shared(chunks * CHUNK_SLOTS);
        let (pinned, token) = arena.pin();
        for chunk in 0..MIN_PINNED_COPIES {
            *arena.get_mut(chunk * CHUNK_SLOTS).expect("slot") += 1;
        }
        assert_eq!(arena.copied(), MIN_PINNED_COPIES);

        let (sender, receiver) = std::sync::mpsc::channel();
        let writer = std::thread::spawn(move || {
            *arena.get_mut(MIN_PINNED_COPIES * CHUNK_SLOTS).expect("slot") += 1;
            sender.send(()).expect("report the write");
            arena
        });
        assert!(
            receiver.recv_timeout(std::time::Duration::from_millis(200)).is_err(),
            "the write past the budget waited for the pin"
        );
        let unchanged = pinned.get(MIN_PINNED_COPIES * CHUNK_SLOTS).copied();
        drop(pinned);
        drop(token);
        receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("releasing the pin let the write through");
        let arena = writer.join().expect("writer");
        assert_eq!(unchanged, Some((MIN_PINNED_COPIES * CHUNK_SLOTS) as u64));
        assert_eq!(arena.copied(), 0, "the write after the wait was in place");
        assert_eq!(
            arena.get(MIN_PINNED_COPIES * CHUNK_SLOTS),
            Some(&((MIN_PINNED_COPIES * CHUNK_SLOTS) as u64 + 1))
        );
    }

    #[test]
    fn a_clone_shares_chunks_without_its_writes_counting_against_pins() {
        let mut arena = shared(2 * CHUNK_SLOTS);
        let clone = arena.clone();
        *arena.get_mut(0).expect("slot") = 99;
        assert_eq!(clone.get(0), Some(&0));
        assert_eq!(arena.copied(), 1, "the copy is counted from zero: no pin is live");
        *arena.get_mut(CHUNK_SLOTS).expect("slot") = 98;
        assert_eq!(arena.copied(), 1, "with no pin live each copy restarts the count");
    }

    #[test]
    fn the_budget_is_a_share_of_the_arena_with_a_floor() {
        assert_eq!(copy_budget(0), MIN_PINNED_COPIES);
        assert_eq!(copy_budget(PINNED_COPY_SHARE * MIN_PINNED_COPIES), MIN_PINNED_COPIES);
        assert_eq!(copy_budget(PINNED_COPY_SHARE * 1_000), 1_000);
    }

    #[test]
    fn shared_capacity_reserves_at_most_one_chunk_ahead() {
        let mut arena = shared(10 * CHUNK_SLOTS + 1);
        arena.push(0);
        assert!(arena.capacity() - arena.len() < CHUNK_SLOTS);
        arena.shrink_to(0);
        assert!(arena.capacity() >= arena.len());
    }
}
