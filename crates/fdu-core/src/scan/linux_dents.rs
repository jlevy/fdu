//! A Linux directory reader that lists a directory with raw `getdents64` and stats each
//! entry with `statx` relative to the listing's own descriptor.
//!
//! It replaces what the portable path pays per directory and per entry: glibc's
//! `opendir` (its `fstat` and 32 KiB `DIR` buffer) and the standard library's `CString`,
//! `OsString`, and `Arc` for every listed name. The glibc wrappers for both calls
//! (`statx` in 2.28, `getdents64` in 2.30) are newer than the manylinux2014 wheel's
//! glibc 2.17, so this module calls them through `libc::syscall`, as the standard
//! library's own fallback does, and is therefore the sole FFI boundary. Records are
//! parsed by offset in safe code from a buffer that is always initialized, and every
//! kernel-provided length is validated before it is used. Any open, enumeration, or
//! malformed-record failure, and a kernel or sandbox without `statx`, returns `None`,
//! which makes the caller reopen the complete directory through the portable `read_dir`
//! reference path.
//!
//! # Automounts
//!
//! The kernel mounts an unmounted autofs trigger directory for a `statx` of it unless
//! the call passes `AT_NO_AUTOMOUNT`, and never for `fstatat` or `lstat`, which it
//! treats as passing the flag (`fs/stat.c`: `getname_statx_lookup_flags` against
//! `vfs_fstatat`). std stats with `statx` and without the flag on glibc
//! (`cfg_has_statx` is `all(target_os = "linux", target_env = "gnu")` in
//! `library/std/src/sys/fs/unix.rs` at 1.100.0, the toolchain floor), for
//! `DirEntry::metadata`, `symlink_metadata`, and `DirEntry::file_type` of a `DT_UNKNOWN`
//! entry alike; on musl the same functions are `fstatat` and `lstat` (`DirEntry::metadata`
//! at line 1046 and `lstat` at line 2068 there), so a musl build never mounts by a stat
//! and needs none of this.
//!
//! On glibc, then, every stat of a listed child goes through this module, so that an
//! unmounted trigger among the children is reported as the trigger directory on every
//! route, as `lstat` and `du` report it (fdu-puk7, fdu-d2fn): the walks, revalidation,
//! reconciliation and opened discovery list through [`Reader`], which stats each entry
//! relative to the listing's descriptor, and the directories a reader declines, the
//! paths a reconciliation or the watch verifies one at a time, and control lookups go
//! through [`stat_path`], the same call by path. Where `statx` is not served, both
//! decline and std answers, then with `fstatat`. The walk root alone is resolved:
//! listing it mounts it in any case, and `scan::root_device` reads its device from an
//! opened descriptor so that `one_filesystem` bounds the walk to the filesystem the
//! listing finds.
//!
//! `AT_NO_AUTOMOUNT` governs a path's last component alone, and only where it exists: an
//! earlier component, or a name an indirect map does not hold (an expired key whose
//! directory the automounter removed), is resolved as any lookup is, and asks the
//! automounter. A listed child exists, and is looked up by name relative to its listing's
//! descriptor, so its stat never mounts; a path a route resolves by itself mounts nothing
//! only where nothing on the way is an unmounted trigger.
//!
//! A kernel automount point (an inode the kernel flags `S_AUTOMOUNT`: tracefs under
//! debugfs, an NFS nested export or referral, an AFS mount point, a CIFS DFS link) stats
//! as a directory on its parent's device until something resolves through it, and its
//! `stx_attributes` carries `STATX_ATTR_AUTOMOUNT` while it is unmounted. The reader
//! reports that bit with each child ([`Outcome::Observed`]), and the walk treats such a
//! directory as it treats one on another device: the listing that follows mounts it, so it
//! is recorded from the descriptor the walk opens (`scan::entered_directory_attrs`), and a
//! one-filesystem walk keeps it as a boundary it never opens. An autofs trigger marks its
//! dentry, not its inode, and carries no such bit.
//!
//! On 32-bit glibc targets the reader keeps `statx`'s 64-bit timestamps, where std's
//! `from_statx` narrows them through a 32-bit `time_t`; the two differ only for times
//! outside 1901–2038, and no 32-bit build is shipped.

use std::ffi::OsStr;
use std::fs;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use super::{Attrs, EntryKind, Searchability, compose_ns};

/// Bytes asked of each `getdents64` call. Two literals, not a cast: pedantic clippy.
///
/// Not measured: 64 KiB mirrors `macos_bulk`'s buffer and is twice glibc's `readdir`
/// request, as the platform tuning guide records.
const CHUNK_BYTES: usize = 65_536;
const CHUNK_COUNT: libc::c_uint = 65_536;
/// Record-buffer size kept between listings; a larger buffer shrinks back to a chunk.
const RETAINED_BYTES: usize = 1_048_576;
/// Entry capacity kept between listings, bounded for the same reason as the records.
const RETAINED_ENTRIES: usize = 16_384;
/// `linux_dirent64` header: `d_ino` u64 at 0, `d_off` i64 at 8, `d_reclen` u16 at 16,
/// `d_type` u8 at 18, then `d_name` at 19, NUL-terminated. The kernel pads `d_reclen` to
/// 8 bytes and never writes the padding; nothing here reads it.
const RECORD_HEADER: usize = 19;
const RECLEN_OFFSET: usize = 16;
const TYPE_OFFSET: usize = 18;
const STATX_FLAGS: libc::c_int =
    libc::AT_SYMLINK_NOFOLLOW | libc::AT_NO_AUTOMOUNT | libc::AT_STATX_SYNC_AS_STAT;
const STATX_MASK: libc::c_uint = libc::STATX_BASIC_STATS;
// The kernel writes sizeof(struct statx) == 256 bytes; the binding must be that size.
const _: () = assert!(size_of::<libc::statx>() == 256);

const STATX_UNKNOWN: u8 = 0;
const STATX_PRESENT: u8 = 1;
const STATX_UNAVAILABLE: u8 = 2;

/// Whether `statx` works in this process, settled the way std's `try_statx` settles it.
///
/// Unknown until a call decides it. A success makes it present for good, and from then
/// on every error is that entry's own. A failure while it is unknown is confirmed with
/// std's probe, `statx` with null pointers, which faults (`EFAULT`) wherever the call
/// itself is served: a fault makes it present and the failure the entry's own, and
/// anything else (`ENOSYS` before Linux 4.11, `EPERM` under a seccomp filter) makes it
/// unavailable. Every read then declines at once instead of paying an open and a
/// `getdents64` per directory before declining.
pub(super) struct StatxSupport(AtomicU8);

impl StatxSupport {
    const fn new() -> Self {
        Self(AtomicU8::new(STATX_UNKNOWN))
    }

    fn state(&self) -> u8 {
        self.0.load(Ordering::Relaxed)
    }

    fn set(&self, state: u8) {
        self.0.store(state, Ordering::Relaxed);
    }
}

/// The process's `statx` support, shared by every walker's reader.
static STATX: StatxSupport = StatxSupport::new();

/// Whether `statx` has been found unavailable in this process, so that std's stats are
/// `fstatat`, which the kernel treats as passing `AT_NO_AUTOMOUNT`.
pub(super) fn statx_unavailable() -> bool {
    STATX.state() == STATX_UNAVAILABLE
}

/// The reader's non-following stat of `path` itself, which never mounts at the path's last
/// component (`AT_NO_AUTOMOUNT`), with whether that component is a kernel automount point
/// not mounted yet, or `None` where `statx` is not served in this process and std must
/// answer.
///
/// For the stats a listing's descriptor cannot serve: a child of a directory the reader
/// declined, a path a reconciliation or the watch verifies on its own, a control looked
/// up by name. It resolves the whole path, where [`Reader`] resolves one name, so every
/// earlier component is resolved as any lookup is, and a route that lists a directory
/// lists it through the reader. `None` settles support the way [`Reader`] settles it, so
/// once std answers here it answers with `fstatat`.
pub(super) fn stat_path(path: &Path) -> Option<std::io::Result<(EntryKind, Attrs, bool)>> {
    stat_path_with(&STATX, path)
}

fn stat_path_with(
    support: &'static StatxSupport,
    path: &Path,
) -> Option<std::io::Result<(EntryKind, Attrs, bool)>> {
    if support.state() == STATX_UNAVAILABLE {
        return None;
    }
    let bytes = path.as_os_str().as_bytes();
    // A path holding a NUL cannot be passed; std refuses it with its own error.
    if bytes.contains(&0) {
        return None;
    }
    let mut path_with_nul = Vec::with_capacity(bytes.len() + 1);
    path_with_nul.extend_from_slice(bytes);
    path_with_nul.push(0);
    match statx_at(libc::AT_FDCWD, &path_with_nul) {
        Ok(observed) => {
            if support.state() == STATX_UNKNOWN {
                support.set(STATX_PRESENT);
            }
            Some(Ok(observed))
        }
        Err(error) => {
            let gate = StatxGate {
                support,
                #[cfg(test)]
                probe_errno: None,
            };
            gate.confirm_after_failure().ok().map(|()| Err(error))
        }
    }
}

/// Which listed children need a stat.
#[derive(Clone, Copy, Debug)]
pub(super) struct StatPolicy {
    /// H72: directory and symlink kinds come from `d_type` without a stat, once the
    /// listing has proved its directory searchable ([`Searchability`]).
    pub(super) skip_dir_symlink_stat: bool,
    /// Descent compares `attrs.dev`, so directories are stated even under the skip.
    pub(super) one_filesystem: bool,
}

/// What one listed child's observation produced.
pub(crate) enum Outcome {
    Observed {
        kind: EntryKind,
        attrs: Attrs,
        /// The child's stat flagged it a kernel automount point not mounted yet
        /// (`STATX_ATTR_AUTOMOUNT`), which a listing of it would mount; false where it
        /// was not stated.
        automount: bool,
    },
    /// The stat failed with something other than `ENOENT`; the caller reports it at
    /// `listing_path.join(name)`. `ENOENT` entries are not yielded at all.
    Failed(std::io::Error),
}

struct Dent {
    name_start: usize,
    name_len: usize,
    outcome: Outcome,
}

/// One listed child, its name borrowed from the reader's buffer.
pub(crate) struct Entry<'a> {
    pub(crate) name: &'a OsStr,
    pub(crate) outcome: Outcome,
}

/// One complete listing, yielded in enumeration order, names borrowed from the reader.
pub(crate) struct Listing<'a> {
    names: &'a [u8],
    entries: std::vec::Drain<'a, Dent>,
}

impl<'a> Iterator for Listing<'a> {
    type Item = Entry<'a>;

    fn next(&mut self) -> Option<Entry<'a>> {
        let dent = self.entries.next()?;
        let bytes = &self.names[dent.name_start..dent.name_start + dent.name_len];
        Some(Entry { name: OsStr::from_bytes(bytes), outcome: dent.outcome })
    }
}

#[derive(Default)]
struct Counts {
    entries: u64,
    stats: u64,
    vanished_entries: u64,
    enumeration_calls: u64,
    /// The entries the listing may read, or `None` for all of them ([`super::EntryCap`]).
    allowed: Option<u64>,
    /// The listing stopped at a chunk that would pass `allowed`, whose entries it neither
    /// stated nor yields.
    stopped: bool,
}

/// A walker's reusable native directory reader.
pub(super) struct Reader {
    /// The raw `getdents64` records of the current listing, `..filled`; names are ranges
    /// in it. Always initialized to its length, which grows (zero-filled) only when a call
    /// needs more room than the buffer has ever had, so no call pays a memset. Bytes past
    /// `filled`, and each record's unwritten alignment padding, are stale but initialized.
    names: Vec<u8>,
    filled: usize,
    entries: Vec<Dent>,
    statx: &'static StatxSupport,
    /// Test seam: runs before each entry's stat with the entry's name, so a test can
    /// delete or replace the entry between `getdents64` and `statx`.
    #[cfg(test)]
    pub(super) before_stat: Option<BeforeStat>,
    /// Test seam: the errno the unavailability probe reports instead of making the call.
    #[cfg(test)]
    probe_errno: Option<i32>,
    /// Test seam: decline the listing immediately after observing at least one vanished
    /// child, so tests can verify buffered `vanished_entries` never leak on decline.
    #[cfg(test)]
    decline_after_vanished: bool,
}

#[cfg(test)]
pub(super) type BeforeStat = Box<dyn FnMut(&OsStr) + Send>;

impl Reader {
    pub(super) fn new() -> Self {
        Self {
            names: vec![0; CHUNK_BYTES],
            filled: 0,
            entries: Vec::new(),
            statx: &STATX,
            #[cfg(test)]
            before_stat: None,
            #[cfg(test)]
            probe_errno: None,
            #[cfg(test)]
            decline_after_vanished: false,
        }
    }

    /// Read one complete directory, or decline so the portable backend can retry it.
    ///
    /// Counting happens here, and only on success, for the reason
    /// `macos_bulk::Reader::read` gives: a declined directory is counted by the portable
    /// retry, and counting it here as well would double it.
    pub(super) fn read(&mut self, path: &Path, policy: StatPolicy) -> Option<Listing<'_>> {
        if self.statx.state() == STATX_UNAVAILABLE {
            return None;
        }
        self.filled = 0;
        if self.names.capacity() > RETAINED_BYTES {
            self.names.truncate(CHUNK_BYTES);
            self.names.shrink_to(CHUNK_BYTES);
        }
        self.entries.clear();
        if self.entries.capacity() > RETAINED_ENTRIES {
            self.entries.shrink_to(RETAINED_ENTRIES);
        }
        let allowed = super::entry_cap();
        let Some(counts) = self.read_native(path, policy, allowed) else {
            // Leave nothing half-parsed behind for the next listing.
            self.filled = 0;
            self.entries.clear();
            return None;
        };
        if allowed.is_some() {
            super::spend_entry_cap(counts.entries, counts.stopped);
        }
        crate::counters::bump(|c| {
            c.dir_opens += 1;
            c.dir_entries += counts.entries;
            c.stats += counts.stats;
            c.vanished_entries += counts.vanished_entries;
            c.dir_enumeration_calls += counts.enumeration_calls;
        });
        Some(Listing { names: &self.names[..self.filled], entries: self.entries.drain(..) })
    }

    fn read_native(
        &mut self,
        path: &Path,
        policy: StatPolicy,
        allowed: Option<u64>,
    ) -> Option<Counts> {
        // Any open failure declines, `ELOOP` from `O_NOFOLLOW` included: the portable
        // path reopens the directory and answers exactly as it always has.
        let directory = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)
            .ok()?;
        let fd = directory.as_raw_fd();
        let mut counts = Counts { allowed, ..Counts::default() };
        let mut searchability = Searchability::Unproven;
        loop {
            let start = self.filled;
            let end = start + CHUNK_BYTES;
            if self.names.len() < end {
                self.names.resize(end, 0);
            }
            let filled = loop {
                let window = &mut self.names[start..end];
                // SAFETY: `directory` keeps `fd` open for the call. `window` is an
                // exclusively borrowed, initialized `[u8]` of exactly CHUNK_BYTES bytes
                // inside `names`, and the kernel is asked for CHUNK_COUNT == CHUNK_BYTES
                // bytes, so it cannot write outside it. Any byte the kernel writes is a
                // valid `u8`, and the bytes it leaves alone (each record's alignment
                // padding) stay initialized. `fd: c_int`, the pointer, and `c_uint` are
                // the register-width argument types std's own `syscall!` fallback passes
                // to `libc::syscall`. The return value is checked before any byte is read,
                // and every kernel-provided length is bounds-checked by `parse_record`.
                let returned = unsafe {
                    libc::syscall(
                        libc::SYS_getdents64,
                        fd,
                        window.as_mut_ptr().cast::<libc::c_void>(),
                        CHUNK_COUNT,
                    )
                };
                if returned >= 0 {
                    break usize::try_from(returned).ok()?;
                }
                match std::io::Error::last_os_error().raw_os_error() {
                    Some(libc::EINTR) => {}
                    // The directory was removed while it was being read. glibc's
                    // `readdir` ends the listing here without an error, as POSIX calls
                    // that the end of the directory, so the portable answer is the
                    // entries already read, and so is this one.
                    Some(libc::ENOENT) => break 0,
                    _ => return None,
                }
            };
            counts.enumeration_calls += 1;
            if filled == 0 {
                // End of directory: the terminating call.
                return Some(counts);
            }
            if filled > CHUNK_BYTES {
                // Impossible for a conforming kernel; fail closed.
                return None;
            }
            self.filled = start + filled;
            self.parse_chunk(start, fd, policy, &mut searchability, &mut counts)?;
            if counts.stopped {
                return Some(counts);
            }
        }
    }

    /// Parse and observe one `getdents64` chunk, `names[start..filled]`.
    ///
    /// Records never straddle calls, so each chunk is parsed on its own, and name ranges
    /// are indices into `names`, which stay valid across later growth. `searchability`
    /// is the listing's, carried across its chunks.
    fn parse_chunk(
        &mut self,
        start: usize,
        fd: RawFd,
        policy: StatPolicy,
        searchability: &mut Searchability,
        counts: &mut Counts,
    ) -> Option<()> {
        let gate = StatxGate {
            support: self.statx,
            #[cfg(test)]
            probe_errno: self.probe_errno,
        };
        let listing = &self.names[..self.filled];
        if let Some(allowed) = counts.allowed {
            // A chunk that would pass the cap is not stated at all: the listing is stopped
            // either way, and the stats are its cost.
            let mut records = 0_u64;
            let mut offset = start;
            while offset < listing.len() {
                let record = parse_record(listing, offset)?;
                let name = &listing[offset + RECORD_HEADER..][..record.name_len];
                records += u64::from(name != b"." && name != b"..");
                offset += record.reclen;
            }
            if counts.entries + records > allowed {
                counts.stopped = true;
                return Some(());
            }
        }
        let mut offset = start;
        while offset < listing.len() {
            let record = parse_record(listing, offset)?;
            let name_start = offset + RECORD_HEADER;
            offset += record.reclen;
            let name_with_nul = &listing[name_start..=name_start + record.name_len];
            let name = &name_with_nul[..record.name_len];
            if name == b"." || name == b".." {
                continue;
            }
            counts.entries += 1;
            #[cfg(test)]
            if let Some(hook) = self.before_stat.as_mut() {
                hook(OsStr::from_bytes(name));
            }
            if let Some(outcome) =
                observe(fd, name_with_nul, record.d_type, policy, searchability, gate, counts)
                    .ok()?
            {
                self.entries.push(Dent { name_start, name_len: record.name_len, outcome });
            }
            #[cfg(test)]
            if self.decline_after_vanished && counts.vanished_entries > 0 {
                return None;
            }
        }
        Some(())
    }
}

/// One record's shape, or `None` when the bytes are not a valid `linux_dirent64`.
struct ParsedRecord {
    reclen: usize,
    d_type: u8,
    name_len: usize,
}

fn parse_record(chunk: &[u8], offset: usize) -> Option<ParsedRecord> {
    let record = chunk.get(offset..)?;
    let header = record.get(..RECORD_HEADER)?;
    let reclen =
        usize::from(u16::from_ne_bytes([header[RECLEN_OFFSET], header[RECLEN_OFFSET + 1]]));
    // Header plus at least a NUL, and inside this chunk. Alignment is not required:
    // nothing is cast, so a misaligned record is merely read byte-wise.
    if reclen <= RECORD_HEADER || reclen > record.len() {
        return None;
    }
    let name_field = &record[RECORD_HEADER..reclen];
    // No NUL inside the record: decline. The scan stops at the kernel's NUL, so it never
    // reaches the padding after it.
    let name_len = name_field.iter().position(|&byte| byte == 0)?;
    let name = &name_field[..name_len];
    // Never kernel output.
    if name.is_empty() || name.contains(&b'/') {
        return None;
    }
    Some(ParsedRecord { reclen, d_type: header[TYPE_OFFSET], name_len })
}

/// Whether std's `DirEntry::file_type` answers this `d_type` from the listing alone.
///
/// For any other value, `DT_UNKNOWN` above all, std stats the entry itself, and the
/// H72 skip then applies to the kind that stat found.
const fn listing_names_kind(d_type: u8) -> bool {
    matches!(
        d_type,
        libc::DT_CHR
            | libc::DT_FIFO
            | libc::DT_LNK
            | libc::DT_REG
            | libc::DT_SOCK
            | libc::DT_DIR
            | libc::DT_BLK
    )
}

/// `statx` itself is unavailable, so the whole directory is declined.
struct StatxUnavailable;

/// What `observe` knows of `statx` support, copied out of the reader.
#[derive(Clone, Copy)]
struct StatxGate {
    support: &'static StatxSupport,
    #[cfg(test)]
    probe_errno: Option<i32>,
}

impl StatxGate {
    /// Settle support after a failed stat, as std's `try_statx` does: `Err` when `statx`
    /// is unavailable and the directory must be declined.
    fn confirm_after_failure(self) -> Result<(), StatxUnavailable> {
        match self.support.state() {
            STATX_PRESENT => Ok(()),
            STATX_UNAVAILABLE => Err(StatxUnavailable),
            _ => {
                #[cfg(test)]
                let faults =
                    self.probe_errno.map_or_else(statx_probe_faults, |errno| errno == libc::EFAULT);
                #[cfg(not(test))]
                let faults = statx_probe_faults();
                if faults {
                    self.support.set(STATX_PRESENT);
                    Ok(())
                } else {
                    self.support.set(STATX_UNAVAILABLE);
                    Err(StatxUnavailable)
                }
            }
        }
    }
}

/// std's availability probe: `statx` with null pointers faults wherever the call is
/// served, and fails otherwise (`ENOSYS` before 4.11, `EPERM` under seccomp).
fn statx_probe_faults() -> bool {
    let descriptor: libc::c_int = 0;
    let flags: libc::c_int = 0;
    // SAFETY: std's `try_statx` probe, argument for argument: descriptor 0, a null path, no
    // flags, and a null buffer. The kernel's attempt to read the null path faults and
    // returns EFAULT (or the call itself is refused with ENOSYS or EPERM) before any buffer
    // is written, so no process memory is read or written; only the return value and errno
    // are used.
    let result = unsafe {
        libc::syscall(
            libc::SYS_statx,
            descriptor,
            std::ptr::null::<libc::c_char>(),
            flags,
            STATX_MASK,
            std::ptr::null_mut::<libc::statx>(),
        )
    };
    result != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EFAULT)
}

/// Observe one listed child, or `Ok(None)` when it vanished before its stat.
///
/// `searchability` is the listing's: under the skip, a directory or symlink is answered
/// from `d_type` alone only once a stat in this listing has succeeded, and a successful
/// stat here proves it.
fn observe(
    fd: RawFd,
    name_with_nul: &[u8],
    d_type: u8,
    policy: StatPolicy,
    searchability: &mut Searchability,
    gate: StatxGate,
    counts: &mut Counts,
) -> Result<Option<Outcome>, StatxUnavailable> {
    // The kind the listing's `d_type` alone would answer for this child under the skip.
    let listing_kind = if policy.skip_dir_symlink_stat {
        match d_type {
            libc::DT_DIR if !policy.one_filesystem => Some(EntryKind::Dir),
            libc::DT_LNK => Some(EntryKind::Symlink),
            _ => None,
        }
    } else {
        None
    };
    if let Some(kind) = listing_kind
        && *searchability == Searchability::Proven
    {
        return Ok(Some(Outcome::Observed { kind, attrs: Attrs::default(), automount: false }));
    }
    counts.stats += 1;
    let (kind, attrs, automount) = match statx_at(fd, name_with_nul) {
        Ok(observed) => {
            if gate.support.state() == STATX_UNKNOWN {
                gate.support.set(STATX_PRESENT);
            }
            *searchability = Searchability::Proven;
            observed
        }
        Err(error) => {
            gate.confirm_after_failure()?;
            // ENOENT: the entry vanished between the listing and the stat.
            if error.raw_os_error() == Some(libc::ENOENT) {
                counts.vanished_entries += 1;
                return Ok(None);
            }
            return Ok(Some(Outcome::Failed(error)));
        }
    };
    // The skip applies to what the stat found, as it does on the portable path
    // (`listed_child_kind_and_attrs`): for a `DT_UNKNOWN` entry, which std's `file_type`
    // stats itself, and for a directory or symlink stated before the listing proved its
    // directory searchable. Either answers with default attrs, so a folded directory's
    // attributes do not depend on its place in the listing. A known non-directory
    // `d_type` that stats as a directory (a race) is answered with its real attrs, as the
    // portable path answers it.
    let attrs = if policy.skip_dir_symlink_stat
        && (listing_kind.is_some() || !listing_names_kind(d_type))
        && (kind == EntryKind::Symlink || (kind == EntryKind::Dir && !policy.one_filesystem))
    {
        Attrs::default()
    } else {
        attrs
    };
    Ok(Some(Outcome::Observed { kind, attrs, automount }))
}

/// `statx(dirfd, name, STATX_FLAGS, STATX_MASK)`: the non-following stat of `name_with_nul`
/// relative to `dirfd`, or of a path when `dirfd` is `AT_FDCWD`, which never mounts at its
/// last component, with whether that component is a kernel automount point not mounted yet.
fn statx_at(dirfd: RawFd, name_with_nul: &[u8]) -> std::io::Result<(EntryKind, Attrs, bool)> {
    debug_assert_eq!(name_with_nul.last(), Some(&0));
    // SAFETY: every field of `libc::statx` is an integer or padding, so all-zero bytes
    // are a valid value (std initializes its buffer the same way).
    let mut buffer: libc::statx = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: `dirfd` is either `AT_FDCWD` or a descriptor the caller's `File` holds
        // open for the call. `name_with_nul` is a NUL-terminated byte string that is
        // neither written nor reallocated during the call: a name inside the reader's
        // buffer, which `parse_chunk` holds borrowed, or a path `stat_path_with` built
        // and owns. `buffer` is a live, writable, 256-byte `libc::statx` (size asserted
        // at compile time), the size the kernel writes. Flags and mask are the documented
        // `c_int`/`c_uint` widths; the argument types match std's `syscall!` fallback.
        let result = unsafe {
            libc::syscall(
                libc::SYS_statx,
                dirfd,
                name_with_nul.as_ptr().cast::<libc::c_char>(),
                STATX_FLAGS,
                STATX_MASK,
                &raw mut buffer,
            )
        };
        if result == 0 {
            // The kernel sets the bit only where it is true, so an older kernel that does
            // not report it answers false, as the walk did before it read the bit.
            let automount =
                buffer.stx_attributes & u64::from(libc::STATX_ATTR_AUTOMOUNT.unsigned_abs()) != 0;
            return Ok((kind_from_mode(buffer.stx_mode), attrs_from_statx(&buffer), automount));
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::EINTR) {
            return Err(error);
        }
    }
}

fn kind_from_mode(mode: u16) -> EntryKind {
    match libc::mode_t::from(mode) & libc::S_IFMT {
        libc::S_IFLNK => EntryKind::Symlink,
        libc::S_IFDIR => EntryKind::Dir,
        libc::S_IFREG => EntryKind::File,
        _ => EntryKind::Other,
    }
}

/// The attributes `attrs_from` derives from std's `from_statx`, field for field.
fn attrs_from_statx(s: &libc::statx) -> Attrs {
    Attrs {
        size: s.stx_size,
        // st_blocks is in 512-byte units by POSIX convention (`attrs_from`).
        allocated: s.stx_blocks.saturating_mul(512),
        mtime_ns: compose_ns(s.stx_mtime.tv_sec, i64::from(s.stx_mtime.tv_nsec)),
        ctime_ns: compose_ns(s.stx_ctime.tv_sec, i64::from(s.stx_ctime.tv_nsec)),
        inode: s.stx_ino,
        // std's `from_statx` sets st_dev = makedev(stx_dev_major, stx_dev_minor), and
        // `MetadataExt::dev` is that value as u64. `dev_t` is u64 on Linux; if libc ever
        // changes it this stops compiling, which is the guard wanted.
        dev: libc::makedev(s.stx_dev_major, s.stx_dev_minor),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};
    use std::ffi::OsString;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;

    use super::*;
    use crate::ScanConfig;
    use crate::scan::{
        ListingPolicy, attrs_from, kind_from, listed_child_kind_and_attrs, metadata_for_fingerprint,
    };

    const INDEX: StatPolicy = StatPolicy { skip_dir_symlink_stat: false, one_filesystem: false };
    const SUMMARY: StatPolicy = StatPolicy { skip_dir_symlink_stat: true, one_filesystem: false };
    /// Every policy a walk can ask for: the retained index and the transient summary,
    /// each free or bound to one filesystem.
    const POLICIES: [StatPolicy; 4] = [
        INDEX,
        StatPolicy { skip_dir_symlink_stat: false, one_filesystem: true },
        SUMMARY,
        StatPolicy { skip_dir_symlink_stat: true, one_filesystem: true },
    ];
    const SEEDS: [u64; 4] = [1, 0x5eed, 169, 20_260_929];

    type Observed = BTreeMap<OsString, (EntryKind, Attrs)>;

    fn observed(listing: Listing<'_>) -> Observed {
        listing
            .map(|entry| match entry.outcome {
                Outcome::Observed { kind, attrs, .. } => (entry.name.to_os_string(), (kind, attrs)),
                Outcome::Failed(error) => panic!("{:?}: {error}", entry.name),
            })
            .collect()
    }

    fn native(directory: &Path, policy: StatPolicy) -> Observed {
        observed(
            Reader::new().read(directory, policy).expect("a readable directory reads natively"),
        )
    }

    /// std's own answer for a listing under `policy`: the listing's `file_type` where
    /// the H72 skip applies and `DirEntry::metadata` otherwise, which is what the
    /// portable path answered before every glibc child stat went through this module.
    /// The reference stays std's so the differential is against std, not against
    /// [`stat_path`].
    fn portable(directory: &Path, policy: StatPolicy) -> Observed {
        fs::read_dir(directory)
            .expect("portable listing")
            .filter_map(|item| {
                let item = item.expect("portable entry");
                if policy.skip_dir_symlink_stat
                    && let Ok(file_type) = item.file_type()
                {
                    if file_type.is_dir() && !policy.one_filesystem {
                        return Some((item.file_name(), (EntryKind::Dir, Attrs::default())));
                    }
                    if file_type.is_symlink() {
                        return Some((item.file_name(), (EntryKind::Symlink, Attrs::default())));
                    }
                }
                match item.metadata() {
                    Ok(metadata) => Some((
                        item.file_name(),
                        (
                            kind_from(&metadata),
                            attrs_from(&item.path(), &metadata).expect("Unix attrs"),
                        ),
                    )),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => panic!("{:?}: {error}", item.path()),
                }
            })
            .collect()
    }

    /// What the crate's portable listing answers under `policy`, which on glibc stats
    /// through [`stat_path`].
    fn crate_portable(directory: &Path, policy: StatPolicy) -> Observed {
        let policy = ListingPolicy {
            skip_dir_symlink_stat: policy.skip_dir_symlink_stat,
            one_filesystem: policy.one_filesystem,
        };
        let mut searchability = Searchability::Unproven;
        fs::read_dir(directory)
            .expect("portable listing")
            .filter_map(|item| {
                let item = item.expect("portable entry");
                listed_child_kind_and_attrs(&item, policy, &mut searchability)
                    .expect("portable observation")
                    .map(|found| (item.file_name(), found))
            })
            .collect()
    }

    /// One `linux_dirent64` record as the kernel lays it out, declaring `reclen` and
    /// zero-padded to at least that length.
    fn record(name: &[u8], d_type: u8, reclen: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&42_u64.to_ne_bytes()); // d_ino
        bytes.extend_from_slice(&0_i64.to_ne_bytes()); // d_off
        bytes.extend_from_slice(
            &u16::try_from(reclen).expect("fixture reclen fits u16").to_ne_bytes(),
        );
        bytes.push(d_type);
        bytes.extend_from_slice(name);
        bytes.push(0);
        let padded = bytes.len().max(reclen);
        bytes.resize(padded, 0);
        bytes
    }

    /// The length the kernel gives `name`'s record: header, name, NUL, padded to 8.
    fn kernel_reclen(name: &[u8]) -> usize {
        (RECORD_HEADER + name.len() + 1).next_multiple_of(8)
    }

    fn parse_all(chunk: &[u8]) -> Option<Vec<(Vec<u8>, u8)>> {
        let mut offset = 0;
        let mut parsed = Vec::new();
        while offset < chunk.len() {
            let record = parse_record(chunk, offset)?;
            let start = offset + RECORD_HEADER;
            parsed.push((chunk[start..start + record.name_len].to_vec(), record.d_type));
            offset += record.reclen;
        }
        Some(parsed)
    }

    /// A reader holding `records` as one `getdents64` chunk, as `read_native` leaves it.
    fn loaded(records: &[(&[u8], u8)]) -> Reader {
        let mut reader = Reader::new();
        reader.names = records
            .iter()
            .flat_map(|(name, d_type)| record(name, *d_type, kernel_reclen(name)))
            .collect();
        reader.filled = reader.names.len();
        reader
    }

    /// `reader` deciding `statx` support on its own state, which starts at `state`, so a
    /// test never changes what concurrently running walks see.
    fn with_support(mut reader: Reader, state: u8) -> Reader {
        reader.statx = Box::leak(Box::new(StatxSupport(AtomicU8::new(state))));
        reader
    }

    /// One yielded entry: its name with its kind and attrs, or the errno its stat failed
    /// with.
    type Yield = (OsString, Result<(EntryKind, Attrs), i32>);

    /// What parsing the loaded chunk yielded.
    fn yielded(reader: &mut Reader) -> Vec<Yield> {
        Listing { names: &reader.names[..reader.filled], entries: reader.entries.drain(..) }
            .map(|entry| {
                let outcome = match entry.outcome {
                    Outcome::Observed { kind, attrs, .. } => Ok((kind, attrs)),
                    Outcome::Failed(error) => Err(error.raw_os_error().expect("an OS error")),
                };
                (entry.name.to_os_string(), outcome)
            })
            .collect()
    }

    #[test]
    fn every_stat_forbids_automounts_and_following() {
        assert_ne!(STATX_FLAGS & libc::AT_NO_AUTOMOUNT, 0);
        assert_ne!(STATX_FLAGS & libc::AT_SYMLINK_NOFOLLOW, 0);
        assert_eq!(STATX_FLAGS & libc::AT_EMPTY_PATH, 0, "an empty name names no child");
    }

    #[test]
    fn a_path_stat_answers_as_std_answers_for_every_kind() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        fs::write(root.join("file"), b"contents").expect("regular file");
        fs::create_dir(root.join("dir")).expect("directory");
        fs::write(root.join("dir").join("inner"), b"i").expect("nested file");
        symlink("file", root.join("link-to-file")).expect("symlink to a file");
        symlink("dir", root.join("link-to-dir")).expect("symlink to a directory");
        symlink("missing-target", root.join("dangling")).expect("dangling symlink");
        drop(UnixListener::bind(root.join("socket")).expect("socket"));
        mkfifo(&root.join("fifo"));
        fs::hard_link(root.join("file"), root.join("hard-link")).expect("hard link");
        fs::write(root.join(OsStr::from_bytes(b"not-utf8-\xff\xfe")), b"raw")
            .expect("non-UTF-8 name");
        fs::write(root.join("decomposed-e\u{301}"), b"nfd").expect("decomposed Unicode name");
        fs::write(root.join("l".repeat(255)), b"long").expect("255-byte name");

        let mut kinds = HashSet::new();
        for item in fs::read_dir(root).expect("listing") {
            let path = item.expect("entry").path();
            let metadata = fs::symlink_metadata(&path).expect("std metadata");
            let expected =
                (kind_from(&metadata), attrs_from(&path, &metadata).expect("Unix attrs"));
            kinds.insert(expected.0);
            let observed = stat_path(&path).expect("statx is served here").expect("observed");
            // Nothing in a temporary directory is a kernel automount point.
            assert_eq!(observed, (expected.0, expected.1, false), "{path:?}");
        }
        assert_eq!(
            kinds,
            HashSet::from([EntryKind::File, EntryKind::Dir, EntryKind::Symlink, EntryKind::Other])
        );

        // The directory itself, as std's `symlink_metadata` reads it.
        let metadata = fs::symlink_metadata(root).expect("root metadata");
        assert_eq!(
            stat_path(root).expect("served").expect("observed"),
            (EntryKind::Dir, attrs_from(root, &metadata).expect("Unix attrs"), false)
        );

        // A missing path is the caller's `NotFound`, the error std reports.
        let missing = stat_path(&root.join("missing")).expect("served").expect_err("missing");
        assert_eq!(missing.raw_os_error(), Some(libc::ENOENT));
        assert_eq!(
            missing.to_string(),
            fs::symlink_metadata(root.join("missing")).expect_err("missing").to_string()
        );

        // A NUL cannot reach the kernel; std answers with its own error.
        assert!(stat_path(&root.join(OsStr::from_bytes(b"nul\0inside"))).is_none());
    }

    /// A FIFO at `path`, the one special kind besides a socket a fixture can make, through
    /// the coreutils command rather than another `unsafe` expression in this module.
    fn mkfifo(path: &Path) {
        let status = std::process::Command::new("mkfifo").arg(path).status().expect("mkfifo runs");
        assert!(status.success(), "mkfifo {path:?}: {status}");
    }

    #[test]
    fn a_path_stat_settles_statx_support_as_the_reader_settles_it() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let present = directory.path().join("present");
        fs::write(&present, b"bytes").expect("regular file");
        let missing = directory.path().join("missing");
        let support = |state: u8| -> &'static StatxSupport {
            Box::leak(Box::new(StatxSupport(AtomicU8::new(state))))
        };

        // Unavailable: std answers, and no call is made.
        assert!(stat_path_with(support(STATX_UNAVAILABLE), &present).is_none());

        // A first success settles it present.
        let unknown = support(STATX_UNKNOWN);
        assert!(stat_path_with(unknown, &present).expect("served").is_ok());
        assert_eq!(unknown.state(), STATX_PRESENT);

        // A failure before any success asks std's probe, which faults where `statx` is
        // served, so the failure is the path's own.
        let unknown = support(STATX_UNKNOWN);
        let error = stat_path_with(unknown, &missing).expect("served").expect_err("missing");
        assert_eq!(error.raw_os_error(), Some(libc::ENOENT));
        assert_eq!(unknown.state(), STATX_PRESENT);

        // Once present, a failure is the path's own.
        let settled = support(STATX_PRESENT);
        assert!(stat_path_with(settled, &missing).expect("served").is_err());
        assert_eq!(settled.state(), STATX_PRESENT);
    }

    #[test]
    fn parser_accepts_only_complete_in_bounds_records() {
        assert_eq!(Some(CHUNK_BYTES), usize::try_from(CHUNK_COUNT).ok());

        let expected: Vec<(Vec<u8>, u8)> = vec![
            (b"a".to_vec(), libc::DT_REG),
            (vec![b'n'; 255], libc::DT_DIR),
            ((0x80_u8..=0xff).collect(), libc::DT_LNK),
            (b"invalid-\xc3\x28-utf8".to_vec(), libc::DT_UNKNOWN),
            (b".".to_vec(), libc::DT_DIR),
            (b"..".to_vec(), libc::DT_DIR),
        ];
        let mut chunk = Vec::new();
        let mut boundaries = vec![0];
        for (name, d_type) in &expected {
            chunk.extend(record(name, *d_type, kernel_reclen(name)));
            boundaries.push(chunk.len());
        }
        assert_eq!(parse_all(&chunk).as_ref(), Some(&expected));

        for length in 0..chunk.len() {
            let parsed = parse_all(&chunk[..length]);
            match boundaries.iter().position(|&boundary| boundary == length) {
                Some(records) => assert_eq!(parsed.as_deref(), Some(&expected[..records])),
                None => assert!(parsed.is_none(), "accepted a truncation at byte {length}"),
            }
        }

        for declared in [0, RECORD_HEADER, chunk.len() + 8] {
            let mut corrupt = chunk.clone();
            corrupt[RECLEN_OFFSET..RECLEN_OFFSET + 2].copy_from_slice(
                &u16::try_from(declared).expect("fixture reclen fits u16").to_ne_bytes(),
            );
            assert!(parse_record(&corrupt, 0).is_none(), "accepted reclen {declared}");
        }

        // 19 + 7 + NUL is 27 bytes, but the record declares 24: no NUL inside it.
        assert!(parse_record(&record(b"abcdefg", libc::DT_REG, 24), 0).is_none());
        assert!(parse_record(&record(b"", libc::DT_REG, 24), 0).is_none());
        assert!(parse_record(&record(b"a/b", libc::DT_REG, 24), 0).is_none());

        // Records need not be 8-byte aligned; nothing is cast, so none is required.
        let mut unaligned = record(b"ab", libc::DT_REG, RECORD_HEADER + 3);
        unaligned.extend(record(b"cd", libc::DT_DIR, RECORD_HEADER + 3));
        assert_eq!(
            parse_all(&unaligned),
            Some(vec![(b"ab".to_vec(), libc::DT_REG), (b"cd".to_vec(), libc::DT_DIR)])
        );
    }

    #[test]
    fn a_chunk_yields_its_names_in_order_without_dot_entries() {
        // Under the summary policy, in a listing that has proved its directory searchable,
        // directory and symlink records need no stat, so a synthetic chunk exercises the
        // name ranges without any filesystem: the descriptor is never used.
        let mut reader = loaded(&[
            (b"first", libc::DT_DIR),
            (b".", libc::DT_DIR),
            (b"\xff\xfe-not-utf8", libc::DT_DIR),
            (b"..", libc::DT_DIR),
            (b"link", libc::DT_LNK),
        ]);
        let mut counts = Counts::default();
        assert!(
            reader.parse_chunk(0, -1, SUMMARY, &mut Searchability::Proven, &mut counts).is_some()
        );

        assert_eq!(
            yielded(&mut reader),
            vec![
                (OsString::from("first"), Ok((EntryKind::Dir, Attrs::default()))),
                (
                    OsStr::from_bytes(b"\xff\xfe-not-utf8").to_os_string(),
                    Ok((EntryKind::Dir, Attrs::default()))
                ),
                (OsString::from("link"), Ok((EntryKind::Symlink, Attrs::default()))),
            ]
        );
        assert_eq!((counts.entries, counts.stats), (3, 0));
    }

    #[test]
    fn a_stat_error_other_than_enoent_is_reported_for_its_entry_alone() {
        // Root reads everything, so the one per-entry failure a fixture can induce anywhere
        // is a name no filesystem accepts. The kernel never lists one; the stat path is
        // what is under test.
        let directory = tempfile::tempdir().expect("temporary directory");
        fs::write(directory.path().join("present"), b"bytes").expect("regular file");
        let listed = fs::File::open(directory.path()).expect("open the directory");
        let too_long = vec![b'z'; 300];
        let mut reader = loaded(&[
            (b"present", libc::DT_REG),
            (b"missing", libc::DT_REG),
            (&too_long, libc::DT_REG),
        ]);
        let mut counts = Counts::default();
        assert!(
            reader
                .parse_chunk(
                    0,
                    listed.as_raw_fd(),
                    INDEX,
                    &mut Searchability::Unproven,
                    &mut counts
                )
                .is_some()
        );

        let mut listing =
            Listing { names: &reader.names[..reader.filled], entries: reader.entries.drain(..) };
        let present = listing.next().expect("the present file");
        assert_eq!(present.name, "present");
        assert!(matches!(present.outcome, Outcome::Observed { kind: EntryKind::File, .. }));
        let failed = listing.next().expect("the over-long name");
        assert_eq!(failed.name.as_bytes(), too_long.as_slice());
        match failed.outcome {
            Outcome::Failed(error) => {
                assert_eq!(error.raw_os_error(), Some(libc::ENAMETOOLONG));
                // The same text std's error for that errno renders.
                assert_eq!(
                    error.to_string(),
                    std::io::Error::from_raw_os_error(libc::ENAMETOOLONG).to_string()
                );
            }
            Outcome::Observed { .. } => panic!("an over-long name cannot be stated"),
        }
        assert!(listing.next().is_none(), "a vanished entry is skipped, not reported");
        assert_eq!((counts.entries, counts.stats), (3, 3));
    }

    /// glibc's `<dirent.h>` whiteout type, which `libc` does not name on Linux.
    const DT_WHT: u8 = 14;

    #[test]
    fn an_unrecognized_d_type_is_stated_and_skipped_as_std_skips_it() {
        // tmpfs and ext4 always fill `d_type`, so `DT_UNKNOWN` (XFS without ftype, some FUSE
        // and NFS mounts) and values std does not name reach the reader only in a synthetic
        // chunk. Its names are real, so its stats are too.
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        fs::write(root.join("f"), b"file contents").expect("regular file");
        fs::create_dir(root.join("d")).expect("directory");
        symlink("f", root.join("l")).expect("symlink");
        let real = |name: &str| {
            let path = root.join(name);
            let metadata = fs::symlink_metadata(&path).expect("fixture metadata");
            (kind_from(&metadata), attrs_from(&path, &metadata).expect("Unix attrs"))
        };
        let (file, dir, link) = (real("f"), real("d"), real("l"));
        assert!(dir.1 != Attrs::default() && link.1 != Attrs::default());
        let defaults = |(kind, _): (EntryKind, Attrs)| (kind, Attrs::default());
        let listed = fs::File::open(root).expect("open the directory");
        let records: [(&[u8], u8); 5] = [
            (b"f", libc::DT_UNKNOWN),
            (b"d", libc::DT_UNKNOWN),
            (b"l", libc::DT_UNKNOWN),
            (b"d", DT_WHT),
            (b"l", DT_WHT),
        ];
        // What `listed_child_kind_and_attrs` answers once std's `file_type` has stated them.
        for (policy, dir_answer, link_answer) in [
            (POLICIES[0], dir, link),
            (POLICIES[1], dir, link),
            (POLICIES[2], defaults(dir), defaults(link)),
            (POLICIES[3], dir, defaults(link)),
        ] {
            let mut reader = loaded(&records);
            let mut counts = Counts::default();
            assert!(
                reader
                    .parse_chunk(
                        0,
                        listed.as_raw_fd(),
                        policy,
                        &mut Searchability::Unproven,
                        &mut counts
                    )
                    .is_some()
            );
            let expected: Vec<Yield> = [
                ("f", file),
                ("d", dir_answer),
                ("l", link_answer),
                ("d", dir_answer),
                ("l", link_answer),
            ]
            .into_iter()
            .map(|(name, answer)| (OsString::from(name), Ok(answer)))
            .collect();
            assert_eq!(yielded(&mut reader), expected, "{policy:?}");
            assert_eq!((counts.entries, counts.stats), (5, 5), "{policy:?}: all are stated");
        }
    }

    #[test]
    fn stale_bytes_in_the_buffer_never_reach_a_listing() {
        // The kernel never writes a record's alignment padding, so those bytes keep what
        // the buffer held before: an earlier listing's records, or growth's zeroes. A buffer
        // of garbage with no NUL in it must change nothing, over names whose lengths leave
        // every amount of padding and records that span many chunks.
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        fs::create_dir(root.join("dir")).expect("directory");
        symlink("missing", root.join("dangling")).expect("dangling symlink");
        for index in 0..3_000 {
            let name = format!("{index}-{}", "p".repeat(index % 211));
            fs::write(root.join(name), b"x").expect("wide entry");
        }
        // The listings are compared field by field, allocation included, and ext4 can
        // report a file under delayed allocation with a different block count before and
        // during its writeback; settle every write first, so only the buffer can differ.
        let status = std::process::Command::new("sync").status().expect("sync runs");
        assert!(status.success(), "sync: {status}");
        for policy in POLICIES {
            let fresh = native(root, policy);
            let mut dirty = Reader::new();
            dirty.names = vec![0xff; 4 * CHUNK_BYTES];
            let first = observed(dirty.read(root, policy).expect("a native listing"));
            assert!(first == fresh, "{policy:?}: a garbage-filled buffer changed the listing");
            let again = observed(dirty.read(root, policy).expect("a native listing"));
            assert!(again == fresh, "{policy:?}: a reused buffer changed the listing");
        }
    }

    #[test]
    fn an_unavailable_statx_declines_every_read_before_any_work() {
        let _serial = crate::counters::test_serial();
        crate::counters::enable(true);
        let directory = tempfile::tempdir().expect("temporary directory");
        fs::write(directory.path().join("file"), b"x").expect("regular file");
        let mut reader = with_support(Reader::new(), STATX_UNAVAILABLE);
        crate::counters::test_thread_reset();
        assert!(reader.read(directory.path(), INDEX).is_none());
        assert_eq!(crate::counters::test_thread_snapshot(), crate::counters::Counts::default());
        crate::counters::enable(false);
    }

    #[test]
    fn statx_support_is_settled_as_std_settles_it() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        fs::write(root.join("present"), b"bytes").expect("regular file");
        let listed = fs::File::open(root).expect("open the directory");
        // The one stat failure a fixture can make on any host: a name no filesystem takes.
        let too_long = vec![b'z'; 300];
        let failing: [(&[u8], u8); 1] = [(&too_long, libc::DT_REG)];
        let parse = |reader: &mut Reader| {
            let mut counts = Counts::default();
            reader
                .parse_chunk(
                    0,
                    listed.as_raw_fd(),
                    INDEX,
                    &mut Searchability::Unproven,
                    &mut counts,
                )
                .map(|()| yielded(reader))
        };
        let failed: Option<Vec<Yield>> =
            Some(vec![(OsStr::from_bytes(&too_long).to_os_string(), Err(libc::ENAMETOOLONG))]);

        // A first success settles it present.
        let mut reader = with_support(Reader::new(), STATX_UNKNOWN);
        assert!(reader.read(root, INDEX).is_some());
        assert_eq!(reader.statx.state(), STATX_PRESENT);

        // A failure before any success asks std's probe, which faults wherever `statx` is
        // served, so the failure is the entry's own.
        let mut reader = with_support(loaded(&failing), STATX_UNKNOWN);
        assert_eq!(parse(&mut reader), failed);
        assert_eq!(reader.statx.state(), STATX_PRESENT);

        // A probe that does not fault (ENOSYS before 4.11, EPERM under seccomp) settles it
        // unavailable: this listing declines, and so does every later read.
        let mut reader = with_support(loaded(&failing), STATX_UNKNOWN);
        reader.probe_errno = Some(libc::ENOSYS);
        assert_eq!(parse(&mut reader), None);
        assert_eq!(reader.statx.state(), STATX_UNAVAILABLE);
        assert!(reader.read(root, INDEX).is_none());

        // Once present, any failure, EPERM included, is the entry's own, and the probe is
        // not asked.
        let mut reader = with_support(loaded(&failing), STATX_PRESENT);
        reader.probe_errno = Some(libc::EPERM);
        assert_eq!(parse(&mut reader), failed);
        assert_eq!(reader.statx.state(), STATX_PRESENT);
    }

    #[test]
    fn a_search_denied_directory_reports_each_child_as_the_portable_walk_does() {
        // A directory that is readable but not searchable opens and lists, and then every
        // child's stat fails with EACCES: the per-entry stat error a real tree produces
        // without hooks, so the one that reaches the walk's `Failed` route. Under the
        // summary policy the listing's `d_type` names a subdirectory and a symlink, and
        // neither may be admitted on it: no stat succeeds, so the directory is never
        // proved searchable and every child fails as the full index reports it.
        if !crate::test_support::require_permission_bits() {
            return;
        }
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        let sealed = root.join("sealed");
        fs::create_dir(&sealed).expect("directory to seal");
        fs::write(sealed.join("a"), b"a").expect("child");
        fs::write(sealed.join("b"), b"b").expect("child");
        fs::create_dir(sealed.join("sub")).expect("child directory");
        symlink("a", sealed.join("link")).expect("child symlink");
        fs::set_permissions(&sealed, fs::Permissions::from_mode(0o400)).expect("deny search");
        let errors = |threads| {
            let config = ScanConfig { threads: Some(threads), ..ScanConfig::default() };
            let report = crate::scan::scan(root, &config, &mut |_| {}).expect("scan");
            report.errors.iter().map(ToString::to_string).collect::<Vec<_>>()
        };
        // Every walk lists through the reader; a walk hook over the root, even one that
        // injects nothing, sends its directories down the portable path instead.
        let portable = {
            let _hooked = crate::scan::install_walk_hook(root, |_| None);
            errors(1)
        };
        let (serial, native) = (errors(1), errors(4));
        let denied = |policy: StatPolicy| -> Vec<(OsString, Option<i32>)> {
            Reader::new()
                .read(&sealed, policy)
                .expect("a readable directory reads natively")
                .map(|entry| {
                    let errno = match entry.outcome {
                        Outcome::Observed { .. } => None,
                        Outcome::Failed(error) => error.raw_os_error(),
                    };
                    (entry.name.to_os_string(), errno)
                })
                .collect()
        };
        let by_policy: Vec<_> = POLICIES.iter().map(|policy| denied(*policy)).collect();
        let crate_portable_summary: Vec<(OsString, Option<i32>)> = {
            let policy = ListingPolicy { skip_dir_symlink_stat: true, one_filesystem: false };
            let mut searchability = Searchability::Unproven;
            fs::read_dir(&sealed)
                .expect("portable listing")
                .map(|item| {
                    let item = item.expect("portable entry");
                    let observed = listed_child_kind_and_attrs(&item, policy, &mut searchability);
                    (item.file_name(), observed.err().and_then(|error| error.raw_os_error()))
                })
                .collect()
        };
        fs::set_permissions(&sealed, fs::Permissions::from_mode(0o755)).expect("allow search");
        assert_eq!(serial, portable);
        assert_eq!(native, portable);
        for child in ["a", "b", "sub", "link"] {
            let path = sealed.join(child).to_string_lossy().into_owned();
            assert!(
                portable.iter().any(|error| error.contains(&path) && error.contains("denied")),
                "{path} is reported as denied: {portable:?}"
            );
        }
        for (policy, listed) in POLICIES.iter().zip(&by_policy) {
            assert_eq!(listed.len(), 4, "{policy:?}: every child is yielded");
            assert!(
                listed.iter().all(|(_, errno)| *errno == Some(libc::EACCES)),
                "{policy:?}: every child fails with EACCES, whatever its d_type: {listed:?}"
            );
        }
        assert_eq!(crate_portable_summary.len(), 4);
        assert!(
            crate_portable_summary.iter().all(|(_, errno)| *errno == Some(libc::EACCES)),
            "the portable path under the summary policy: {crate_portable_summary:?}"
        );
    }

    #[test]
    fn a_listing_takes_kinds_from_d_type_only_after_a_stat_succeeds() {
        // The latch: a directory or symlink listed before any stat succeeded is stated,
        // with default attrs under the skip; once a stat has succeeded, the rest are
        // answered from `d_type`. The records are synthetic so the order is fixed; their
        // names are real, so the stats are too.
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        fs::create_dir(root.join("d1")).expect("directory");
        fs::create_dir(root.join("d2")).expect("directory");
        fs::write(root.join("f"), b"file contents").expect("regular file");
        symlink("f", root.join("l1")).expect("symlink");
        symlink("f", root.join("l2")).expect("symlink");
        let real = |name: &str| {
            let path = root.join(name);
            let metadata = fs::symlink_metadata(&path).expect("fixture metadata");
            (kind_from(&metadata), attrs_from(&path, &metadata).expect("Unix attrs"))
        };
        let listed = fs::File::open(root).expect("open the directory");
        let records: [(&[u8], u8); 5] = [
            (b"d1", libc::DT_DIR),
            (b"l1", libc::DT_LNK),
            (b"f", libc::DT_REG),
            (b"d2", libc::DT_DIR),
            (b"l2", libc::DT_LNK),
        ];
        let defaults = |name: &str| (real(name).0, Attrs::default());
        // The summary: `d1` is stated and proves the directory searchable, so `l1` and
        // everything after it that `d_type` names is not; `f` is stated for its attrs.
        for (policy, stats, expected) in [
            (INDEX, 5, ["d1", "l1", "f", "d2", "l2"].map(real)),
            (
                SUMMARY,
                2,
                [defaults("d1"), defaults("l1"), real("f"), defaults("d2"), defaults("l2")],
            ),
            // Bound to one filesystem, directories keep their stat for their device, so
            // `d1`'s stat proves the directory searchable and only the symlinks take the
            // listing's kind.
            (
                StatPolicy { skip_dir_symlink_stat: true, one_filesystem: true },
                3,
                [real("d1"), defaults("l1"), real("f"), real("d2"), defaults("l2")],
            ),
        ] {
            let mut reader = loaded(&records);
            let mut counts = Counts::default();
            let mut searchability = Searchability::Unproven;
            assert!(
                reader
                    .parse_chunk(0, listed.as_raw_fd(), policy, &mut searchability, &mut counts)
                    .is_some()
            );
            let expected: Vec<Yield> = records
                .iter()
                .zip(expected)
                .map(|((name, _), answer)| (OsStr::from_bytes(name).to_os_string(), Ok(answer)))
                .collect();
            assert_eq!(yielded(&mut reader), expected, "{policy:?}");
            assert_eq!(counts.stats, stats, "{policy:?}");
            assert_eq!(searchability, Searchability::Proven, "{policy:?}");
        }
        // A listing whose first stat failed keeps stating: over-long names fail with
        // ENAMETOOLONG on any filesystem, and prove nothing.
        let too_long = vec![b'z'; 300];
        let failing: [(&[u8], u8); 3] =
            [(&too_long, libc::DT_REG), (b"d1", libc::DT_DIR), (b"l1", libc::DT_LNK)];
        let mut reader = loaded(&failing);
        let mut counts = Counts::default();
        let mut searchability = Searchability::Unproven;
        assert!(
            reader
                .parse_chunk(0, listed.as_raw_fd(), SUMMARY, &mut searchability, &mut counts)
                .is_some()
        );
        assert_eq!(
            yielded(&mut reader),
            vec![
                (OsStr::from_bytes(&too_long).to_os_string(), Err(libc::ENAMETOOLONG)),
                (OsString::from("d1"), Ok(defaults("d1"))),
                (OsString::from("l1"), Ok(defaults("l1"))),
            ]
        );
        assert_eq!(counts.stats, 2, "the failed stat proved nothing, so `d1` is stated");
        assert_eq!(searchability, Searchability::Proven, "and `d1`'s stat proved it");
    }

    #[test]
    fn entries_match_the_portable_metadata_contract_byte_for_byte() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        fs::write(root.join("file"), b"contents").expect("regular file");
        fs::create_dir(root.join("dir")).expect("child directory");
        symlink("file", root.join("link")).expect("symlink to the file");
        symlink("missing-target", root.join("dangling")).expect("dangling symlink");
        drop(UnixListener::bind(root.join("socket")).expect("socket, a special file"));
        fs::write(root.join(".hidden"), b"h").expect("hidden file");
        fs::write(root.join("l".repeat(255)), b"long").expect("255-byte name");
        fs::write(root.join(OsStr::from_bytes(b"not-utf8-\xff\xfe")), b"raw")
            .expect("non-UTF-8 name");
        fs::write(root.join("decomposed-e\u{301}"), b"nfd").expect("decomposed Unicode name");
        // Over ten 64 KiB chunks of records: several calls, and the buffer regrows.
        let padding = "w".repeat(195);
        for index in 0..3_000 {
            fs::write(root.join(format!("{index:05}{padding}")), b"").expect("wide entry");
        }

        let reference: Observed = fs::read_dir(root)
            .expect("portable listing")
            .map(|item| {
                let item = item.expect("portable entry");
                let metadata = metadata_for_fingerprint(&item).expect("portable metadata");
                (
                    item.file_name(),
                    (
                        kind_from(&metadata),
                        attrs_from(&item.path(), &metadata).expect("Unix metadata conversion"),
                    ),
                )
            })
            .collect();
        assert_eq!(reference.len(), 3_009);
        assert_eq!(native(root, INDEX), reference);
        for policy in POLICIES {
            assert_eq!(native(root, policy), portable(root, policy), "{policy:?}");
        }
    }

    #[test]
    fn reader_declines_what_the_portable_path_must_answer() {
        let _serial = crate::counters::test_serial();
        crate::counters::enable(true);
        let directory = tempfile::tempdir().expect("temporary directory");
        let root = directory.path();
        fs::write(root.join("file"), b"x").expect("regular file");
        fs::create_dir(root.join("dir")).expect("directory");
        symlink("dir", root.join("link")).expect("symlink to a directory");

        let mut reader = Reader::new();
        let mut assert_declines = |path: &Path, why: &str| {
            crate::counters::test_thread_reset();
            assert!(reader.read(path, INDEX).is_none(), "{why}");
            assert_eq!(
                crate::counters::test_thread_snapshot(),
                crate::counters::Counts::default(),
                "{why}: a declined directory moves no counter"
            );
        };
        assert_declines(&root.join("missing"), "ENOENT");
        assert_declines(&root.join("file"), "ENOTDIR");
        // A walk only descends into what its parent's non-following stat called a
        // directory, so a symlink here is a race. Declining lets the portable path
        // follow it exactly as it always has.
        assert_declines(&root.join("link"), "ELOOP from O_NOFOLLOW");
        assert!(fs::read_dir(root.join("link")).is_ok(), "the portable path follows it");
        if crate::test_support::require_permission_bits() {
            let sealed = root.join("sealed");
            fs::create_dir(&sealed).expect("directory to seal");
            fs::set_permissions(&sealed, fs::Permissions::from_mode(0o000)).expect("seal");
            assert_declines(&sealed, "EACCES");
            fs::set_permissions(&sealed, fs::Permissions::from_mode(0o755)).expect("unseal");
        }
        crate::counters::enable(false);
    }

    #[test]
    fn a_vanished_entry_is_skipped_and_a_replaced_one_is_stated_afresh() {
        let _serial = crate::counters::test_serial();
        crate::counters::enable(true);
        for policy in [INDEX, SUMMARY] {
            let directory = tempfile::tempdir().expect("temporary directory");
            let root = directory.path().to_path_buf();
            fs::write(root.join("gone"), b"doomed").expect("file to delete");
            fs::write(root.join("swap"), b"a file for now").expect("file to replace");
            fs::write(root.join("keep"), b"kept").expect("file to keep");

            let mut reader = Reader::new();
            let hooked = root.clone();
            reader.before_stat = Some(Box::new(move |name: &OsStr| {
                if name == "gone" {
                    fs::remove_file(hooked.join("gone")).expect("delete before the stat");
                } else if name == "swap" {
                    fs::remove_file(hooked.join("swap")).expect("remove before the stat");
                    fs::create_dir(hooked.join("swap")).expect("replace with a directory");
                }
            }));
            crate::counters::test_thread_reset();
            let found = observed(reader.read(&root, policy).expect("a readable directory"));
            let counts = crate::counters::test_thread_snapshot();

            let swapped = fs::symlink_metadata(root.join("swap")).expect("the replacement");
            let expected_swap =
                (EntryKind::Dir, attrs_from(&root.join("swap"), &swapped).expect("Unix attrs"));
            // The listing said DT_REG, so even the summary answers with the real attrs
            // of what the stat found, as the portable path does.
            assert_eq!(found.get(OsStr::new("swap")), Some(&expected_swap), "{policy:?}");
            assert!(found.contains_key(OsStr::new("keep")), "{policy:?}");
            assert_eq!(found.len(), 2, "{policy:?}: the deleted entry is not yielded");
            assert_eq!((counts.dir_entries, counts.stats), (3, 3), "{policy:?}");
        }
        crate::counters::enable(false);
    }

    /// Under an entry cap a listing stops at the `getdents64` chunk that would pass it,
    /// before stating any of that chunk, wherever the cap falls in a large directory, and
    /// spends the cap by what it read; within the cap it reads every entry.
    #[test]
    fn a_listing_stops_at_the_chunk_past_its_cap_before_stating_it() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let directory = tempfile::tempdir().expect("temporary directory");
        // About three chunks of short names.
        let files = 6_000_u64;
        for file in 0..files {
            fs::write(directory.path().join(format!("f{file:05}")), b"").expect("file");
        }
        for limit in [0, 10, 3_000, files - 1, files, files + 5] {
            let mut reader = Reader::new();
            let stated = std::sync::Arc::new(AtomicU64::new(0));
            let counted = std::sync::Arc::clone(&stated);
            reader.before_stat = Some(Box::new(move |_: &OsStr| {
                counted.fetch_add(1, Ordering::Relaxed);
            }));
            let cap = super::super::EntryCap::enter(limit);
            let listed = reader.read(directory.path(), INDEX).expect("readable").count() as u64;
            let left = super::super::entry_cap();
            let passed = cap.finish();
            let label = format!("a cap of {limit}: {listed} listed");
            assert_eq!(stated.load(Ordering::Relaxed), listed, "{label}: each entry stated once");
            assert_eq!(left, Some(limit - listed), "{label}: the cap spent by what was read");
            assert_eq!(passed, limit < files, "{label}");
            if limit < files {
                // Stopped at a chunk's start: no more than one chunk short of the cap.
                assert!(listed <= limit && limit - listed < 3_000, "{label}");
            } else {
                assert_eq!(listed, files, "{label}");
            }
        }
    }

    #[test]
    fn a_directory_removed_while_listed_ends_like_the_portable_listing() {
        fn doomed(root: &Path, name: &str) -> PathBuf {
            let directory = root.join(name);
            fs::create_dir(&directory).expect("directory to remove");
            for child in ["a", "b", "c"] {
                fs::write(directory.join(child), b"x").expect("child");
            }
            directory
        }
        fn remove(directory: &Path) {
            for child in ["a", "b", "c"] {
                fs::remove_file(directory.join(child)).expect("empty the directory");
            }
            fs::remove_dir(directory).expect("remove the directory being listed");
        }
        let scratch = tempfile::tempdir().expect("temporary directory");

        // glibc's `readdir` ends a listing whose directory died mid-read, rather than
        // failing, so the portable walk records no error for it.
        let portable_target = doomed(scratch.path(), "portable");
        let mut listing = fs::read_dir(&portable_target).expect("portable listing");
        listing.next().expect("a first entry").expect("readable");
        remove(&portable_target);
        assert!(listing.all(|item| item.is_ok()), "the portable listing ends without error");

        // Neither may this one: it yields what it read, and those children are gone too.
        let native_target = doomed(scratch.path(), "native");
        let mut reader = Reader::new();
        let hooked = native_target.clone();
        reader.before_stat = Some(Box::new(move |_: &OsStr| {
            if hooked.exists() {
                remove(&hooked);
            }
        }));
        let listing =
            reader.read(&native_target, INDEX).expect("a dead directory ends, not declines");
        assert_eq!(listing.count(), 0, "every child vanished before its stat");
    }

    #[test]
    fn counters_move_once_per_successful_listing() {
        static DECLINED_STATX: StatxSupport = StatxSupport::new();
        let _serial = crate::counters::test_serial();
        crate::counters::enable(true);
        let directory = tempfile::tempdir().expect("temporary directory");
        let small = directory.path().join("small");
        fs::create_dir(&small).expect("small directory");
        fs::write(small.join("a"), b"a").expect("file");
        fs::write(small.join("b"), b"b").expect("file");
        fs::create_dir(small.join("d")).expect("directory");
        symlink("a", small.join("l")).expect("symlink");
        let wide = directory.path().join("wide");
        fs::create_dir(&wide).expect("wide directory");
        let padding = "w".repeat(195);
        for index in 0..3_000 {
            fs::write(wide.join(format!("{index:05}{padding}")), b"").expect("wide entry");
        }

        let mut reader = Reader::new();
        let mut counted = |path: &Path, policy: StatPolicy| {
            crate::counters::test_thread_reset();
            let listed = reader.read(path, policy).expect("a readable directory").count();
            let counts = crate::counters::test_thread_snapshot();
            (
                listed,
                counts.dir_opens,
                counts.dir_entries,
                counts.stats,
                counts.dir_enumeration_calls,
            )
        };
        // One data call and the terminating empty one.
        assert_eq!(counted(&small, INDEX), (4, 1, 4, 4, 2));
        // The summary stats the files, and the first directory or symlink the listing
        // yields before its first file, whose stat proves the directory searchable; the
        // others before that file take their kind from the listing. The enumeration order
        // is the filesystem's, so it is read rather than assumed.
        let leading = Reader::new()
            .read(&small, INDEX)
            .expect("a readable directory")
            .take_while(|entry| entry.name != "a" && entry.name != "b")
            .count();
        assert_eq!(
            counted(&small, SUMMARY),
            (4, 1, 4, 2 + u64::from(leading > 0), 2),
            "the files, and one of the {leading} listed before the first file, are stated"
        );
        let (listed, opens, entries, stats, calls) = counted(&wide, INDEX);
        assert_eq!((listed, opens, entries, stats), (3_000, 1, 3_000, 3_000));
        assert!(calls >= 4, "a wide directory takes several calls, not {calls}");

        // A child that vanishes between `getdents64` and `statx` counts once on a
        // complete native listing, and zero times when a later failure declines the
        // listing for portable retry (so the portable retry counts only what it sees).
        let churn = directory.path().join("churn");
        fs::create_dir(&churn).expect("churn directory");
        fs::write(churn.join("keep"), b"keep").expect("kept file");
        fs::write(churn.join("gone"), b"gone").expect("vanishing file");
        let gone = churn.join("gone");
        let mut vanish_reader = Reader::new();
        vanish_reader.before_stat = Some(Box::new(move |name: &OsStr| {
            if name == "gone" {
                let _ = fs::remove_file(&gone);
            }
        }));
        crate::counters::test_thread_reset();
        let listed = vanish_reader.read(&churn, INDEX).expect("complete native listing").count();
        let counts = crate::counters::test_thread_snapshot();
        assert_eq!(listed, 1);
        assert_eq!(counts.vanished_entries, 1);

        // Declined native listing after a child genuinely bumped `counts.vanished_entries`
        // under `STATX_PRESENT`: the buffered vanish count must not leak to thread-local
        // counters before portable retry.
        let decline_dir = directory.path().join("decline");
        fs::create_dir(&decline_dir).expect("decline directory");
        fs::write(decline_dir.join("a"), b"a").expect("file a");
        fs::write(decline_dir.join("b"), b"b").expect("file b");
        let a_path = decline_dir.join("a");
        let mut decline_reader = Reader::new();
        decline_reader.decline_after_vanished = true;
        decline_reader.before_stat = Some(Box::new(move |name: &OsStr| {
            if name == "a" {
                let _ = fs::remove_file(&a_path);
            }
        }));
        crate::counters::test_thread_reset();
        assert!(
            decline_reader.read(&decline_dir, INDEX).is_none(),
            "listing must decline after buffering a vanished child"
        );
        let declined_counts = crate::counters::test_thread_snapshot();
        assert_eq!(
            (
                declined_counts.dir_opens,
                declined_counts.dir_entries,
                declined_counts.stats,
                declined_counts.vanished_entries,
                declined_counts.dir_enumeration_calls,
            ),
            (0, 0, 0, 0, 0),
            "a declined native listing leaves every counter untouched for portable retry"
        );

        // Also verify an unavailable `statx` probe declines cleanly with zero leaked counts.
        let probe_dir = directory.path().join("probe-decline");
        fs::create_dir(&probe_dir).expect("probe directory");
        fs::write(probe_dir.join("only"), b"x").expect("file only");
        let only_path = probe_dir.join("only");
        let mut probe_reader = Reader::new();
        probe_reader.statx = &DECLINED_STATX;
        probe_reader.probe_errno = Some(libc::ENOSYS);
        probe_reader.before_stat = Some(Box::new(move |name: &OsStr| {
            if name == "only" {
                let _ = fs::remove_file(&only_path);
            }
        }));
        crate::counters::test_thread_reset();
        assert!(
            probe_reader.read(&probe_dir, INDEX).is_none(),
            "an unavailable statx probe declines the listing for portable retry"
        );
        let probe_counts = crate::counters::test_thread_snapshot();
        assert_eq!(
            (
                probe_counts.dir_opens,
                probe_counts.dir_entries,
                probe_counts.stats,
                probe_counts.vanished_entries,
                probe_counts.dir_enumeration_calls,
            ),
            (0, 0, 0, 0, 0),
            "unavailable statx probe must not leak counters"
        );
        crate::counters::enable(false);
    }

    /// The deterministic generator `tests/reference_model.rs` uses.
    struct Generator(u64);

    impl Generator {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            self.0
        }

        /// A value in `0..bound`, from the high bits, which an LCG mixes best.
        fn below(&mut self, bound: usize) -> usize {
            usize::try_from(self.next() >> 33).expect("31 bits fit usize") % bound
        }
    }

    const NAME_ASCII: &[u8] =
        b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 ._-~";
    const NAME_MULTIBYTE: [&str; 4] = ["\u{e9}", "\u{df}", "\u{6f22}", "\u{1f600}"];
    const MAX_DEPTH: usize = 3;
    const MAX_SUBDIRECTORIES: usize = 3;
    const MAX_FILE_BYTES: usize = 10 * 1024;

    /// A name of 1–255 bytes mixing ASCII, raw high bytes, and multibyte UTF-8.
    fn random_name(generator: &mut Generator) -> Vec<u8> {
        let length = 1 + generator.below(255);
        let mut name = Vec::with_capacity(length);
        while name.len() < length {
            match generator.below(4) {
                0 | 1 => name.push(NAME_ASCII[generator.below(NAME_ASCII.len())]),
                2 => name.push(0x80 | u8::try_from(generator.below(0x80)).expect("seven bits")),
                _ => {
                    let piece = NAME_MULTIBYTE[generator.below(NAME_MULTIBYTE.len())].as_bytes();
                    if name.len() + piece.len() <= length {
                        name.extend_from_slice(piece);
                    } else {
                        name.push(b'x');
                    }
                }
            }
        }
        name
    }

    /// Build a random tree under `root` from `seed`, returning every directory in it.
    ///
    /// Depth at most three, 0–300 entries per directory of which at most three are
    /// directories, and files of 0–10 KiB beside symlinks to siblings and dangling ones.
    fn random_tree(root: &Path, seed: u64) -> Vec<PathBuf> {
        let mut generator = Generator(seed);
        let contents = vec![b'z'; MAX_FILE_BYTES];
        let mut directories = vec![root.to_path_buf()];
        let mut pending = vec![(root.to_path_buf(), 0)];
        while let Some((directory, depth)) = pending.pop() {
            let mut used = HashSet::from([b".".to_vec(), b"..".to_vec()]);
            let mut files: Vec<Vec<u8>> = Vec::new();
            let mut subdirectories = 0;
            for _ in 0..generator.below(301) {
                let name = random_name(&mut generator);
                if !used.insert(name.clone()) {
                    continue;
                }
                let path = directory.join(OsStr::from_bytes(&name));
                match generator.below(8) {
                    0 if depth < MAX_DEPTH && subdirectories < MAX_SUBDIRECTORIES => {
                        fs::create_dir(&path).expect("random directory");
                        subdirectories += 1;
                        directories.push(path.clone());
                        pending.push((path, depth + 1));
                    }
                    1 if !files.is_empty() => {
                        let target = &files[generator.below(files.len())];
                        symlink(OsStr::from_bytes(target), &path).expect("symlink to a sibling");
                    }
                    2 => symlink("missing/target", &path).expect("dangling symlink"),
                    _ => {
                        let size = generator.below(MAX_FILE_BYTES + 1);
                        fs::write(&path, &contents[..size]).expect("random file");
                        files.push(name);
                    }
                }
            }
        }
        // Every test over a random tree walks it more than once and compares what each
        // walk read, allocation included, so no block may still be moving under them.
        crate::test_support::settle_allocations(root);
        directories
    }

    #[test]
    fn random_trees_read_the_same_natively_and_portably() {
        for seed in SEEDS {
            let directory = tempfile::tempdir().expect("temporary directory");
            for listed in random_tree(directory.path(), seed) {
                for policy in POLICIES {
                    let reference = portable(&listed, policy);
                    assert_eq!(
                        native(&listed, policy),
                        reference,
                        "seed {seed:#x}, {policy:?}, {listed:?}"
                    );
                    // The crate's portable listing, which the declined directories take,
                    // stats by path through this module and must answer as std does too.
                    assert_eq!(
                        crate_portable(&listed, policy),
                        reference,
                        "portable: seed {seed:#x}, {policy:?}, {listed:?}"
                    );
                }
            }
        }
    }

    /// The walk-level differential for the transient summary tier, whose fold is private
    /// to the crate. With `.gitignore` reading off, one worker is the serial walk and
    /// more are the concurrent one, and every walk lists through this reader unless a
    /// walk hook covers the root, which sends its directories down the portable path.
    /// The hooked serial walk is the reference; every count must emit its observations.
    #[test]
    fn summary_folds_agree_across_worker_counts_on_random_trees() {
        for seed in SEEDS {
            let directory = tempfile::tempdir().expect("temporary directory");
            random_tree(directory.path(), seed);
            let fold = |threads: usize| {
                let config = ScanConfig {
                    threads: Some(threads),
                    read_controls: false,
                    ..ScanConfig::default()
                };
                let mut ops = Vec::new();
                let report = crate::scan::scan_summary_fold(directory.path(), &config, &mut |op| {
                    ops.push(format!("{:?}", op.op));
                })
                .expect("summary fold");
                assert!(report.is_complete(), "seed {seed:#x}, {threads}: {:?}", report.errors);
                ops.sort_unstable();
                let tallies = (
                    report.entries,
                    report.files_walked,
                    report.bytes_walked,
                    report.allocated_walked,
                    report.dirs_read,
                );
                (ops, tallies)
            };
            let (expected_ops, expected_tallies) = {
                let _hooked = crate::scan::install_walk_hook(directory.path(), |_| None);
                fold(1)
            };
            for threads in [1, 2, 4, 8] {
                let (ops, tallies) = fold(threads);
                assert_eq!(tallies, expected_tallies, "seed {seed:#x}, {threads} workers");
                if let Some((left, right)) =
                    expected_ops.iter().zip(&ops).find(|(left, right)| left != right)
                {
                    panic!(
                        "seed {seed:#x}, {threads} workers:\n portable: {left}\n native:   {right}"
                    );
                }
                assert_eq!(ops.len(), expected_ops.len(), "seed {seed:#x}, {threads} workers");
            }
        }
    }
}
