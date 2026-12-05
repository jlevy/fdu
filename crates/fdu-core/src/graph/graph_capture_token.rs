//! Opaque identity for the retained facts held by one preparation.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::BuildHasher as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Identity of one immutable [`crate::PreparedCapture`], independent of its path keys.
///
/// A process-wide randomly keyed namespace separates independent processes, and an
/// ordinal is never reused within this process. Cross-process uniqueness is probabilistic;
/// the token is neither a credential nor a digest of the captured data. It contains no
/// path or clock. Equality identifies the same retained facts, not an equal selection,
/// report generation time, or live volume observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CaptureToken {
    namespace: [u64; 2],
    ordinal: u64,
}

impl CaptureToken {
    pub(crate) fn new() -> Self {
        static NAMESPACE: OnceLock<RandomState> = OnceLock::new();
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let random = NAMESPACE.get_or_init(RandomState::new);
        // Mixing the process id also separates children that inherit initialized
        // process-local state across fork. No captured data shapes this namespace.
        let process = std::process::id();
        let namespace = [random.hash_one((process, 0_u8)), random.hash_one((process, 1_u8))];
        let ordinal = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| value.checked_add(1))
            .expect("capture identity counter exhausted");
        Self { namespace, ordinal }
    }
}

impl fmt::Display for CaptureToken {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "fdu-capture-{:016x}{:016x}-{:016x}",
            self.namespace[0], self.namespace[1], self.ordinal
        )
    }
}
