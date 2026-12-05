//! Opaque identity for the retained facts held by one preparation.

use std::fmt;

/// Identity of one immutable [`crate::PreparedCapture`], independent of its path keys.
///
/// Each explicitly prepared capture samples fresh system entropy, including after a
/// process forks. Token uniqueness is probabilistic. A token carries no path, clock,
/// or captured bytes. Equality identifies the same retained facts and does not cover
/// report generation time or a live volume observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CaptureToken([u8; 16]);

impl CaptureToken {
    pub(crate) fn new() -> crate::Result<Self> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes)
            .map_err(|error| crate::Error::CaptureIdentity(std::io::Error::other(error)))?;
        Ok(Self(bytes))
    }
}

impl fmt::Display for CaptureToken {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "fdu-capture-{:032x}", u128::from_be_bytes(self.0))
    }
}
