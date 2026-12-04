//! Shared utilities for the standalone native-frontend probes.

pub mod worker_protocol;

/// FNV-1a checksum of the bytes actually loaded by a probe.
/// The caller separately checks the archived source against its SHA-256 receipt.
pub fn benchmark_checksum(bytes: &[u8]) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}
