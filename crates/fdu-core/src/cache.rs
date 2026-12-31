//! Inspecting and clearing the snapshot cache.
//!
//! Snapshot files are named by a hash of their root, which keeps two trees from
//! colliding but leaves a directory of opaque names with no way to answer "which tree is
//! this?". These functions read each file's bounded header to recover that mapping, so
//! the cache can be inspected and cleared without guesswork.
//!
//! A file is one of fdu's snapshots only when its contents begin with the snapshot magic;
//! a name alone proves nothing. A snapshot this build cannot serve is still fdu's: an
//! older or newer format, another engine fingerprint, or a header this build cannot read
//! is reported as stale and cleared like a current one. The engine fingerprint mixes in
//! the crate version, so without that every release would strand every snapshot the one
//! before it wrote.
//!
//! Two more kinds of file here are fdu's without being a snapshot in place: a staging file
//! a killed writer never renamed, and a content sidecar whose snapshot is gone. Both are
//! reported as leftovers, and clearing the directory reclaims them under rules that keep a
//! clear from racing a live writer or discarding a sidecar a snapshot still wants.
//! Anything else is reported as unrecognized and never deleted.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::engine_contract::{Error, Result, ScanScope};
use crate::snapshot::{self, Identity, ObservedFile};
use crate::stored_state::{ContentTierIdentity, SnapshotIdentity};

/// Hex digits in a snapshot's file name, one per nibble of the 64-bit root hash.
const SNAPSHOT_NAME_HEX_DIGITS: usize = 16;

/// The suffix every snapshot name in the cache directory ends with.
const SNAPSHOT_NAME_SUFFIX: &str = ".metadata.bin";

/// Suffix of the derived analysis siblings of a conventionally named snapshot.
const CONTENT_NAME_SUFFIX: &str = ".analysis.bin";

/// Suffix of the derived analysis siblings of an arbitrary explicit metadata path.
const DERIVED_NAME_SUFFIX: &str = ".derived.bin";

/// The longest unit label a sidecar name is recognized with: longer than any unit's, and
/// short enough that a name the cache gives nothing is not read as one.
const MAX_UNIT_LABEL_BYTES: usize = 32;

/// The files for one canonical root key in an application cache directory: the metadata
/// snapshot, and one content sidecar per analyzer unit beside it.
///
/// A unit's sidecar is the snapshot's name with the unit's label before the role suffix:
/// `{key}.metadata.bin` pairs with `{key}.lines.analysis.bin`, `{key}.code.analysis.bin`,
/// and `{key}.words.analysis.bin`, and an arbitrary explicit path `foo` with
/// `foo.lines.derived.bin` and so on. Format 8 and earlier kept every unit in one sidecar
/// named without a label, `{key}.analysis.bin`, which status reports stale and a clear
/// removes with its snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachePaths {
    /// Filesystem entries and metadata.
    pub metadata: PathBuf,
    /// Every sidecar's name before its unit label.
    analysis_prefix: PathBuf,
    /// Every sidecar's name after its unit label.
    analysis_suffix: &'static str,
}

impl CachePaths {
    /// Construct the conventional sibling paths for a canonical root hash.
    pub fn for_root_hash(directory: &Path, root_hash: u64) -> Self {
        Self {
            metadata: directory.join(snapshot_file_name(root_hash)),
            analysis_prefix: directory.join(format!("{root_hash:016x}")),
            analysis_suffix: CONTENT_NAME_SUFFIX,
        }
    }

    /// Derive the siblings of an explicit metadata path.
    pub fn from_metadata(metadata: &Path) -> Self {
        let conventional = metadata
            .file_name()
            .and_then(OsStr::to_str)
            .and_then(|name| name.strip_suffix(SNAPSHOT_NAME_SUFFIX));
        let (analysis_prefix, analysis_suffix) = match conventional {
            Some(stem) => (metadata.with_file_name(stem), CONTENT_NAME_SUFFIX),
            // An arbitrary explicit name owns its full spelling. Appending the role suffix
            // keeps distinct metadata paths from sharing a sidecar, and keeps arbitrary
            // explicit paths in a disjoint namespace from conventional metadata names,
            // including `foo` versus `foo.metadata.bin`. The unit label is always the last
            // segment before the suffix, and no label holds a dot, so two metadata paths
            // never name one unit's sidecar. The unlabelled legacy name is the exception:
            // that of `foo.lines` is the lines set of `foo`, and the format version tells
            // the two apart (`crate::content::paired_sidecar`).
            None => (metadata.to_path_buf(), DERIVED_NAME_SUFFIX),
        };
        Self { metadata: metadata.to_path_buf(), analysis_prefix, analysis_suffix }
    }

    /// The content sidecar holding `unit`'s record set.
    pub fn analysis(&self, unit: crate::content::ContentUnit) -> PathBuf {
        self.labelled(unit.label())
    }

    /// The sidecar named for the unit `label`, which this build may not know.
    fn labelled(&self, label: &str) -> PathBuf {
        let mut name = self.analysis_prefix.as_os_str().to_os_string();
        name.push(".");
        name.push(label);
        name.push(self.analysis_suffix);
        PathBuf::from(name)
    }

    /// Where format 8 and earlier kept the one sidecar of every unit. Status reports a
    /// sidecar of such a format there as stale, a clear removes it with its snapshot, and
    /// the first save of this format removes it.
    ///
    /// This name can be another metadata path's unit sidecar: that of `foo.lines` is the
    /// lines set of `foo`. So a file here is taken for the legacy sidecar only when its
    /// format version is an earlier format's, which
    /// `crate::content::paired_sidecar` decides.
    pub(crate) fn legacy_analysis(&self) -> PathBuf {
        let mut name = self.analysis_prefix.as_os_str().to_os_string();
        name.push(self.analysis_suffix);
        PathBuf::from(name)
    }

    /// The sidecar `unit` names beside this snapshot, or the legacy one for `None`.
    fn sidecar(&self, unit: Option<&SidecarUnit>) -> PathBuf {
        unit.map_or_else(|| self.legacy_analysis(), |unit| self.labelled(unit.label()))
    }

    /// Every sidecar path a status reports and a clear removes beside the snapshot: one per
    /// unit this build knows, then one per sibling named for a unit it does not know, by
    /// label, then the legacy one.
    ///
    /// A later build's unit is found by listing the directory, since this build cannot name
    /// it; `names` is that listing when the caller already holds it.
    fn sidecars(&self, names: Option<&DirectoryNames>) -> Result<Vec<SidecarPath>> {
        let listed;
        let names = if let Some(names) = names {
            names.with_prefix(self.analysis_prefix.file_name().unwrap_or_default())
        } else {
            // A standalone lookup scans its one listing once. Directly named units
            // still work when the directory can be entered but cannot be listed.
            let directory = self.directory();
            listed = match fs::read_dir(directory) {
                Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Vec::new(),
                listing => entry_names(present(listing, directory)?, directory)?,
            };
            &listed
        };
        let mut unknown = names
            .iter()
            .filter_map(|name| self.unknown_label(name))
            .map(|label| SidecarUnit::Unknown(label.to_owned()))
            .collect::<Vec<_>>();
        unknown.sort();
        unknown.dedup();
        Ok(crate::content::ContentUnit::ALL
            .iter()
            .copied()
            .map(SidecarUnit::Known)
            .chain(unknown)
            .map(|unit| (self.sidecar(Some(&unit)), Some(unit)))
            .chain(std::iter::once((self.legacy_analysis(), None)))
            .collect())
    }

    /// The directory every sidecar of this snapshot is in.
    fn directory(&self) -> &Path {
        self.analysis_prefix
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    /// The label of a unit this build does not know, when `name` is a sidecar of this
    /// snapshot named for one: the snapshot's prefix, a dot, a label of lowercase letters,
    /// and the role suffix.
    fn unknown_label<'a>(&self, name: &'a std::ffi::OsStr) -> Option<&'a str> {
        let prefix = self.analysis_prefix.file_name()?.as_encoded_bytes();
        let rest = name.as_encoded_bytes().strip_prefix(prefix)?.strip_prefix(b".")?;
        let label = rest.strip_suffix(self.analysis_suffix.as_bytes())?;
        let label = std::str::from_utf8(label).ok()?;
        (is_unit_label(label.as_bytes())
            && crate::content::ContentUnit::from_label(label).is_none())
        .then_some(label)
    }
}

/// One sidecar beside a snapshot: its path, and the unit whose set its name says it holds,
/// or `None` for the legacy one.
type SidecarPath = (PathBuf, Option<SidecarUnit>);

/// Whether `label` is shaped like a unit's label in a sidecar's name: lowercase letters, and
/// short enough that a name the cache gives nothing is not read as one.
fn is_unit_label(label: &[u8]) -> bool {
    !label.is_empty()
        && label.len() <= MAX_UNIT_LABEL_BYTES
        && label.iter().all(u8::is_ascii_lowercase)
}

/// A shared cache listing, sorted once by the same bytes that identify a sidecar.
/// Each conventional snapshot searches only the range with its own 16-digit prefix.
struct DirectoryNames(Vec<OsString>);

impl DirectoryNames {
    fn new(mut names: Vec<OsString>) -> Self {
        names.sort_unstable_by(|a, b| a.as_encoded_bytes().cmp(b.as_encoded_bytes()));
        Self(names)
    }

    fn with_prefix(&self, prefix: &OsStr) -> &[OsString] {
        let prefix = prefix.as_encoded_bytes();
        let start = self.0.partition_point(|name| name.as_encoded_bytes() < prefix);
        let tail = &self.0[start..];
        let count = tail.partition_point(|name| name.as_encoded_bytes().starts_with(prefix));
        &tail[..count]
    }
}

/// The names a listing of `directory` yields, or none without one.
fn entry_names(entries: Option<fs::ReadDir>, directory: &Path) -> Result<Vec<std::ffi::OsString>> {
    let Some(entries) = entries else {
        return Ok(Vec::new());
    };
    let mut names = Vec::new();
    for entry in entries {
        names.push(entry.map_err(|error| Error::io(directory, error))?.file_name());
    }
    Ok(names)
}

/// The analyzer unit whose record set a content sidecar holds, from the label in its name.
///
/// Non-exhaustive, because the code-structure plan may change how a sidecar is named: if
/// writing the structure set whole is too slow, the set splits into shards, each a sidecar
/// of its own, and a shard is then an additive variant. A unit a later build adds is
/// [`Self::Known`] in that build. A match outside this crate reads [`Self::label`] and
/// [`Self::known`], or handles the variants it does not name as a group.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum SidecarUnit {
    /// A unit this build analyzes.
    Known(crate::content::ContentUnit),
    /// A unit this build does not know, by its label: one a later build added. This build
    /// never reads its set and reports it stale, and a clear removes it with its snapshot.
    Unknown(String),
}

impl SidecarUnit {
    /// The label in the sidecar's name, which machine output carries.
    pub fn label(&self) -> &str {
        match self {
            Self::Known(unit) => unit.label(),
            Self::Unknown(label) => label,
        }
    }

    /// The unit, when this build knows it.
    pub fn known(&self) -> Option<crate::content::ContentUnit> {
        match self {
            Self::Known(unit) => Some(*unit),
            Self::Unknown(_) => None,
        }
    }
}

/// What a staging name inserts between its target's name and the discriminator, per
/// `snapshot::temp_name`.
const TEMP_NAME_INFIX: &str = ".tmp.";

/// What is known about one file in the cache directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheStatus {
    /// Where the file lives.
    pub path: PathBuf,
    /// Size on disk, in bytes.
    pub bytes: u64,
    /// The content sidecars fdu wrote beside this snapshot, current or stale: one per
    /// analyzer unit that has a record set, in the order of the units this build knows, then
    /// any a later build added, by label, then a format-8 sidecar if one is still there.
    /// Empty when there is none.
    pub content: Vec<ContentStatus>,
    /// What the file is, as far as this build can tell.
    pub state: CacheState,
}

impl CacheStatus {
    /// The header of a snapshot this build can serve.
    pub fn snapshot(&self) -> Option<&SnapshotInfo> {
        match &self.state {
            CacheState::Current(info) => Some(info),
            CacheState::Stale(_)
            | CacheState::Leftover(_)
            | CacheState::Unrecognized
            | CacheState::Absent => None,
        }
    }

    /// Whether this file is one of fdu's snapshots, current or stale, which is exactly
    /// what clearing removes.
    pub fn is_fdu_snapshot(&self) -> bool {
        matches!(self.state, CacheState::Current(_) | CacheState::Stale(_))
    }

    /// Total size of the content sidecars beside this snapshot, current or stale, or
    /// `None` when there is none.
    pub fn content_bytes(&self) -> Option<u64> {
        (!self.content.is_empty()).then(|| {
            self.content.iter().fold(0_u64, |total, content| total.saturating_add(content.bytes))
        })
    }
}

/// What is known about one content sidecar beside a snapshot.
///
/// Whether a sidecar is there is decided by its magic, as for a snapshot, so a sidecar this
/// build cannot serve is still reported and cleared with its snapshot; at the unlabelled
/// name, only one of format 8 or earlier is, and at a unit this build does not know, only
/// one of format 9 or later (see `paired_sidecar`). Whether it is current is decided
/// by its own header: its format version and engine fingerprint.
/// Whether it pairs with the snapshot beside it is a question of identity equality, which
/// loading asks and status reports by carrying both identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentStatus {
    /// The analyzer unit whose record set the sidecar holds, from its name, or `None` for
    /// the single sidecar format 8 and earlier kept for every unit.
    pub unit: Option<SidecarUnit>,
    /// Size on disk, in bytes.
    pub bytes: u64,
    /// What the sidecar is, as far as this build can tell.
    pub state: ContentState,
}

/// What a content sidecar beside a snapshot holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContentState {
    /// A sidecar this build reads.
    Current(ContentInfo),
    /// One of fdu's sidecars that this build cannot serve: another format or engine, or a
    /// header this build cannot read.
    Stale(StaleReason),
}

impl ContentState {
    /// Every label a content sidecar's state can carry, in declaration order.
    ///
    /// The two a sidecar can be, which is narrower than [`CacheState::LABELS`]: a sidecar
    /// is never leftover, unrecognized, or absent under its own status, because it is
    /// reported only where one was found beside a snapshot.
    pub const LABELS: [&'static str; 2] = ["current", "stale"];

    /// The label machine output carries, one of [`Self::LABELS`].
    pub fn label(&self) -> &'static str {
        match self {
            Self::Current(_) => "current",
            Self::Stale(_) => "stale",
        }
    }
}

/// The header facts that identify a content sidecar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentInfo {
    /// The identity of the content tier it holds.
    pub identity: ContentTierIdentity,
    /// How many file records it holds.
    pub records: u64,
}

/// What a path in the cache holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CacheState {
    /// A snapshot this build reads and can serve.
    Current(SnapshotInfo),
    /// One of fdu's snapshots that this build cannot serve. Clearing removes it.
    Stale(StaleReason),
    /// A file fdu wrote that is not a snapshot in place: a staging file a killed writer
    /// never renamed, or a content sidecar whose snapshot is gone.
    ///
    /// Clearing the whole directory reclaims it, under the rules on [`LeftoverKind`].
    Leftover(LeftoverKind),
    /// A file fdu cannot identify as one of its own, which clearing never removes.
    ///
    /// Its contents lack the magic its name implies, or it is not a regular file (a
    /// symbolic link is never followed, and a directory is never descended into), or it
    /// was found by listing a directory under a name the cache gives nothing.
    Unrecognized,
    /// Nothing is there. Only a status for one path can be absent; a listing reports the
    /// files it found.
    Absent,
}

impl CacheState {
    /// Every label [`CacheState::label`] returns, in declaration order.
    pub const LABELS: [&'static str; 5] =
        ["current", "stale", "leftover", "unrecognized", "absent"];

    /// The label machine output carries.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Current(_) => "current",
            Self::Stale(_) => "stale",
            Self::Leftover(_) => "leftover",
            Self::Unrecognized => "unrecognized",
            Self::Absent => "absent",
        }
    }
}

/// Which of fdu's own files a leftover is.
///
/// Both are named by fdu and carry one of fdu's magics, and both are reclaimed only by
/// clearing the whole directory: a root's clear reaches the one path that root's snapshot
/// occupies, and neither of these is at that path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftoverKind {
    /// The staging file a killed writer left beside its target, never renamed into place.
    ///
    /// Removed only once it is older than the age at which a later writer would reap it,
    /// so clearing can never take a file a running writer still holds.
    StagingTemporary,
    /// A content sidecar whose snapshot is gone.
    ///
    /// Removed only when no snapshot for it exists after the clear, so a sidecar a later
    /// analyzed scan could still reuse stays with the snapshot it belongs to. Orphaned is
    /// what a listing shows: a sidecar whose snapshot is present is grouped with that
    /// snapshot and never listed on its own.
    OrphanedContent,
}

impl LeftoverKind {
    /// Every label [`LeftoverKind::label`] returns, in declaration order.
    pub const LABELS: [&'static str; 2] = ["staging_temporary", "orphaned_content"];

    /// The label machine output carries.
    pub fn label(self) -> &'static str {
        match self {
            Self::StagingTemporary => "staging_temporary",
            Self::OrphanedContent => "orphaned_content",
        }
    }
}

/// What one clear removed.
///
/// Two counts rather than one total: "cleared 4 snapshots" and "reclaimed 2 files fdu left
/// behind" are different facts, and a destructive command that reports one number for both
/// would understate what it did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearSummary {
    /// Snapshots removed, current or stale, each with its content sidecars.
    pub snapshots: usize,
    /// Leftover files reclaimed.
    pub leftovers: usize,
}

impl ClearSummary {
    /// Whether this clear removed nothing at all.
    pub fn is_empty(self) -> bool {
        self.snapshots == 0 && self.leftovers == 0
    }
}

/// Why a snapshot fdu wrote cannot be served by this build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaleReason {
    /// Written in an earlier snapshot format.
    OlderFormat {
        /// The format version its header names.
        version: u32,
    },
    /// Written in a later snapshot format, by a newer fdu.
    NewerFormat {
        /// The format version its header names.
        version: u32,
    },
    /// The format matches but the engine fingerprint does not: another fdu version, or
    /// other classification rules.
    OtherEngine,
    /// The header cannot be read: a truncated or corrupt file, one written with another
    /// platform's path encoding, or, for a content sidecar, a file this process may not
    /// read at all, whose format and engine nothing can tell.
    Unreadable,
}

impl StaleReason {
    /// Every label [`StaleReason::label`] returns, in declaration order.
    pub const LABELS: [&'static str; 4] =
        ["older_format", "newer_format", "other_engine", "unreadable"];

    /// The label machine output carries.
    pub fn label(self) -> &'static str {
        match self {
            Self::OlderFormat { .. } => "older_format",
            Self::NewerFormat { .. } => "newer_format",
            Self::OtherEngine => "other_engine",
            Self::Unreadable => "unreadable",
        }
    }

    /// The format version the header names, when that version is why it is stale.
    pub fn format_version(self) -> Option<u32> {
        match self {
            Self::OlderFormat { version } | Self::NewerFormat { version } => Some(version),
            Self::OtherEngine | Self::Unreadable => None,
        }
    }
}

/// Which snapshots a cache-lifecycle request covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheScope {
    /// The one file a root's snapshot occupies.
    Root,
    /// Every file in the cache directory.
    All,
}

impl CacheScope {
    /// Every label [`CacheScope::label`] returns, in declaration order.
    pub const LABELS: [&'static str; 2] = ["root", "all"];

    /// The label the command line and the Python package accept.
    pub fn label(self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::All => "all",
        }
    }

    /// Parse a label, ignoring case and surrounding whitespace.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "root" => Some(Self::Root),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

/// The header facts that identify a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotInfo {
    /// Absolute path of the tree this snapshot describes.
    pub root: PathBuf,
    /// The identity of every tier it holds.
    pub identity: SnapshotIdentity,
    /// How many entries it holds.
    pub entries: u64,
}

impl SnapshotInfo {
    /// The scan scope an index loaded from it records.
    pub fn scope(&self) -> ScanScope {
        self.identity.scan_scope()
    }
}

/// The name the cache gives the snapshot of a root with this hash.
pub(crate) fn snapshot_file_name(root_hash: u64) -> String {
    format!("{root_hash:0SNAPSHOT_NAME_HEX_DIGITS$x}{SNAPSHOT_NAME_SUFFIX}")
}

/// Whether a name is one [`snapshot_file_name`] produces.
///
/// On bytes rather than on an [`OsStr`], because a sidecar's and a staging file's names
/// each *contain* one, and rebuilding an `OsStr` from a slice of one needs `unsafe`.
/// [`name_shape`] is the entry point; this is what all four of its answers are built from.
fn is_snapshot_name_bytes(bytes: &[u8]) -> bool {
    bytes.len() == SNAPSHOT_NAME_HEX_DIGITS + SNAPSHOT_NAME_SUFFIX.len()
        && bytes.ends_with(SNAPSHOT_NAME_SUFFIX.as_bytes())
        && bytes[..SNAPSHOT_NAME_HEX_DIGITS]
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether a name is a content sidecar of a snapshot name: `{16 hex}.{unit}.analysis.bin`,
/// or the unlabelled `{16 hex}.analysis.bin` format 8 and earlier wrote.
///
/// Any lowercase label is a unit's, not only the units this build knows, so a sidecar a
/// later build wrote for a unit this one lacks is still fdu's, and is reclaimed by a clear
/// once its snapshot is gone.
fn is_sidecar_name_bytes(bytes: &[u8]) -> bool {
    let Some(rest) = bytes.strip_suffix(CONTENT_NAME_SUFFIX.as_bytes()) else { return false };
    if rest.len() < SNAPSHOT_NAME_HEX_DIGITS
        || !rest[..SNAPSHOT_NAME_HEX_DIGITS]
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return false;
    }
    match &rest[SNAPSHOT_NAME_HEX_DIGITS..] {
        [] => true,
        [b'.', label @ ..] => is_unit_label(label),
        _ => false,
    }
}

/// Which of fdu's names a file in the cache directory is shaped like.
///
/// Shape only: the magic decides whether the file really is fdu's, and every caller checks
/// it. Keeping the two apart is what stops a name from being evidence, which is the same
/// rule a snapshot follows.
fn name_shape(name: &OsStr) -> NameShape {
    let bytes = name.as_encoded_bytes();
    if is_snapshot_name_bytes(bytes) {
        return NameShape::Snapshot;
    }
    if is_sidecar_name_bytes(bytes) {
        return NameShape::Sidecar;
    }
    // `.{target}.tmp.{pid}.{entropy}.{sequence}`, the staging name the snapshot writer
    // gives every file it publishes by rename, for either target.
    let Some(rest) = bytes.strip_prefix(b".") else { return NameShape::Other };
    let Some(at) =
        rest.windows(TEMP_NAME_INFIX.len()).position(|w| w == TEMP_NAME_INFIX.as_bytes())
    else {
        return NameShape::Other;
    };
    let (target, suffix) = rest.split_at(at);
    if !snapshot::is_staging_discriminator(&suffix[TEMP_NAME_INFIX.len()..]) {
        // Not the `{pid}.{entropy}.{sequence}` discriminator the writer produces.
        return NameShape::Other;
    }
    if is_snapshot_name_bytes(target) {
        NameShape::SnapshotTemporary
    } else if is_sidecar_name_bytes(target) {
        NameShape::SidecarTemporary
    } else {
        NameShape::Other
    }
}

/// What a file name in the cache directory is shaped like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NameShape {
    /// `{16 hex}.metadata.bin`: the snapshot of some root.
    Snapshot,
    /// `{16 hex}.{unit}.analysis.bin`: a content sidecar of that snapshot, or the
    /// unlabelled one of format 8 and earlier.
    Sidecar,
    /// `.{16 hex}.metadata.bin.tmp.*`: a snapshot being staged.
    SnapshotTemporary,
    /// `.{16 hex}.{unit}.analysis.bin.tmp.*`: a sidecar being staged.
    SidecarTemporary,
    /// A name the cache gives nothing.
    Other,
}

/// Read one cache file's status without materializing its index.
///
/// The file is identified by its contents, because the caller named it: only a name fdu
/// gives its own staging files and sidecars is read as one, and even then the magic
/// decides. A symbolic link at `path` is reported unrecognized rather than followed.
///
/// One path is all this sees, so a sidecar is judged by its own name and magic:
/// [`LeftoverKind::OrphanedContent`] here says the file is a sidecar, not that no snapshot
/// claims it. Whether one does is a fact about the directory, which [`list_caches`]
/// answers and a clear asks again at the moment of removal.
pub fn cache_status(path: &Path) -> Result<CacheStatus> {
    Ok(status_at(path)?.unwrap_or_else(|| CacheStatus {
        path: path.to_path_buf(),
        bytes: 0,
        content: Vec::new(),
        state: CacheState::Absent,
    }))
}

/// The status of whatever is at `path`, or `None` when nothing is.
///
/// Only a regular file is opened. A symbolic link, directory, or special file is described
/// from its own metadata, so nothing here follows a link out of the cache directory or
/// blocks on opening a FIFO.
fn status_at(path: &Path) -> Result<Option<CacheStatus>> {
    status_among(path, None)
}

/// [`status_at`], given the names in `path`'s directory when the caller already listed it,
/// which is where a snapshot's sidecars for units this build does not know are found.
fn status_among(path: &Path, names: Option<&DirectoryNames>) -> Result<Option<CacheStatus>> {
    // A staging file holds a complete image the moment before its rename, so identifying
    // it by contents alone would call it a current snapshot. The name is what says it was
    // never published, and only fdu's own staging names carry that meaning.
    //
    // A leftover's name is answered here and nowhere below: the name has already said
    // which magic to expect, so contents that are not it leave the file unrecognized.
    // Falling through to the snapshot identification would read a snapshot image under a
    // sidecar's name as a snapshot, and then clear it under a name no snapshot is given
    // and without the age rule that name carries.
    match path.file_name().map_or(NameShape::Other, name_shape) {
        NameShape::SnapshotTemporary => {
            return Ok(match snapshot::identify_observed(path)? {
                ObservedFile::Absent => None,
                ObservedFile::NonRegular => Some(unrecognized(path, 0)),
                ObservedFile::Regular { bytes, value } => Some(leftover_or_unrecognized(
                    path,
                    bytes,
                    LeftoverKind::StagingTemporary,
                    matches!(value, Identity::Current(_) | Identity::Stale(_)),
                )),
            });
        }
        NameShape::SidecarTemporary => {
            return Ok(match crate::content::sidecar_prologue_observed(path)? {
                ObservedFile::Absent => None,
                ObservedFile::NonRegular => Some(unrecognized(path, 0)),
                ObservedFile::Regular { bytes, value } => Some(leftover_or_unrecognized(
                    path,
                    bytes,
                    LeftoverKind::StagingTemporary,
                    matches!(value, crate::content::SidecarMatch::Sidecar { .. }),
                )),
            });
        }
        NameShape::Sidecar => {
            return Ok(match crate::content::sidecar_prologue_observed(path)? {
                ObservedFile::Absent => None,
                ObservedFile::NonRegular => Some(unrecognized(path, 0)),
                ObservedFile::Regular { bytes, value } => Some(leftover_or_unrecognized(
                    path,
                    bytes,
                    LeftoverKind::OrphanedContent,
                    matches!(value, crate::content::SidecarMatch::Sidecar { .. }),
                )),
            });
        }
        NameShape::Snapshot | NameShape::Other => {}
    }
    let (bytes, state) = match snapshot::identify_observed(path)? {
        ObservedFile::Absent => return Ok(None),
        ObservedFile::NonRegular => return Ok(Some(unrecognized(path, 0))),
        ObservedFile::Regular { bytes, value: Identity::Foreign } => {
            return Ok(Some(unrecognized(path, bytes)));
        }
        ObservedFile::Regular { bytes, value: Identity::Current(info) } => {
            (bytes, CacheState::Current(info))
        }
        ObservedFile::Regular { bytes, value: Identity::Stale(reason) } => {
            (bytes, CacheState::Stale(reason))
        }
    };
    let mut content = Vec::new();
    for (sidecar, unit) in CachePaths::from_metadata(path).sidecars(names)? {
        content.extend(crate::content::identify_sidecar(&sidecar, unit)?);
    }
    Ok(Some(CacheStatus { path: path.to_path_buf(), bytes, content, state }))
}

/// Whether a regular file at `path` begins with the snapshot magic.
///
/// Only a regular file is opened: a symbolic link must not be followed out of the cache
/// directory, and opening a directory succeeds on some platforms and fails on the first
/// read, which would turn a question into an error.
fn is_snapshot_image(path: &Path) -> Result<bool> {
    Ok(matches!(
        snapshot::identify_observed(path)?,
        ObservedFile::Regular { value: Identity::Current(_) | Identity::Stale(_), .. }
    ))
}

/// The snapshot a content sidecar in the cache directory belongs to: the snapshot name of
/// the root key its name begins with, whichever unit's set it holds.
///
/// Only a name [`is_sidecar_name_bytes`] accepts reaches this, so the key is there.
fn sidecar_snapshot_path(path: &Path) -> PathBuf {
    let name = path.file_name().map_or(&[][..], OsStr::as_encoded_bytes);
    let key = name.get(..SNAPSHOT_NAME_HEX_DIGITS).unwrap_or_default();
    let mut snapshot = std::ffi::OsString::from(String::from_utf8_lossy(key).as_ref());
    snapshot.push(SNAPSHOT_NAME_SUFFIX);
    path.with_file_name(snapshot)
}

fn unrecognized(path: &Path, bytes: u64) -> CacheStatus {
    CacheStatus {
        path: path.to_path_buf(),
        bytes,
        content: Vec::new(),
        state: CacheState::Unrecognized,
    }
}

/// A file under one of fdu's own leftover names: the leftover when its contents are the
/// magic that name implies, and unrecognized when they are not.
fn leftover_or_unrecognized(
    path: &Path,
    bytes: u64,
    kind: LeftoverKind,
    has_magic: bool,
) -> CacheStatus {
    if has_magic {
        CacheStatus {
            path: path.to_path_buf(),
            bytes,
            content: Vec::new(),
            state: CacheState::Leftover(kind),
        }
    } else {
        unrecognized(path, bytes)
    }
}

/// The byte count to report for a cache entry.
///
/// Only a regular file has a size a report is about. A directory's `st_size` is that
/// directory entry's own accounting, which differs per filesystem and is zero on Windows,
/// and a symbolic link's is the length of the path it holds. Either would be read as a
/// file's size and summed into the unrecognized total, so a non-regular entry reports no
/// bytes.
fn reportable_bytes(metadata: &fs::Metadata) -> u64 {
    if snapshot::is_cache_file(metadata) { metadata.len() } else { 0 }
}

/// Keep a filesystem answer, reading "not found" as nothing there rather than an error.
///
/// A path can be absent before the call or removed by another process during it, and a
/// status or clear that races a concurrent clear must not fail because of that.
fn present<T>(result: io::Result<T>, path: &Path) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io(path, error)),
    }
}

/// Enumerate every entry in the cache directory.
///
/// Unrecognized entries are listed rather than hidden: a directory this code will not
/// delete from is a directory the caller should still be able to see, and an entry left
/// out of the listing is one nothing can report. A file counts as a snapshot only under a
/// name the cache gives snapshots and with the snapshot magic, so neither a stray copy
/// under another name nor another program's file under a snapshot's name is mistaken for
/// one. Symbolic links and directories are listed from their own metadata, never followed
/// or descended into, and report no bytes, because what the filesystem calls their size is
/// its own accounting rather than anything a clear could reclaim.
pub fn list_caches(cache_dir: &Path) -> Result<Vec<CacheStatus>> {
    let Some(entries) = present(fs::read_dir(cache_dir), cache_dir)? else {
        // An absent cache directory is an empty cache, not an error.
        return Ok(Vec::new());
    };

    let entries = entries
        .map(|entry| entry.map_err(|error| Error::io(cache_dir, error)))
        .collect::<Result<Vec<_>>>()?;
    let names = DirectoryNames::new(entries.iter().map(fs::DirEntry::file_name).collect());
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.path();
        // `DirEntry::file_type` describes the entry itself, never a link's target.
        let Some(file_type) = present(entry.file_type(), &path)? else { continue };
        let status = if file_type.is_file() && name_shape(&entry.file_name()) != NameShape::Other {
            status_among(&path, Some(&names))?
        } else {
            present(fs::symlink_metadata(&path), &path)?
                .map(|metadata| unrecognized(&path, reportable_bytes(&metadata)))
        };
        found.extend(status);
    }
    let paired_sidecars = found
        .iter()
        .filter(|status| status.is_fdu_snapshot())
        .flat_map(|status| {
            let paths = CachePaths::from_metadata(&status.path);
            status.content.iter().map(move |content| paths.sidecar(content.unit.as_ref()))
        })
        .collect::<std::collections::BTreeSet<_>>();
    found.retain(|status| !paired_sidecars.contains(&status.path));
    // Deterministic order, so two runs of a status command agree.
    found.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(found)
}

/// Remove one snapshot, current or stale, with its content sidecars.
///
/// Returns whether this call removed it. Idempotent: clearing an absent cache succeeds,
/// and so does clearing one another process removed first. A file that is not one of
/// fdu's snapshots is left in place and reported as not removed.
pub fn clear_cache(path: &Path) -> Result<bool> {
    clear_snapshot(path).map(|clear| clear.removed)
}

/// What clearing one snapshot did: whether it went, and which files under its sidecars'
/// names stayed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnapshotClear {
    /// Whether this call removed the snapshot. Every content sidecar of it that fdu can
    /// identify as its own goes with it.
    pub removed: bool,
    /// Files under the names of the snapshot's content sidecars that this process may not
    /// read, and so cannot identify as fdu's, left in place. A status lists each as stale
    /// beside its snapshot, and as unrecognized once the snapshot is gone.
    pub left: Vec<PathBuf>,
}

/// [`clear_cache`], saying also which files under the snapshot's sidecar names it left,
/// because it could not read them to tell they are fdu's.
pub fn clear_snapshot(path: &Path) -> Result<SnapshotClear> {
    clear_cache_among(path, None)
}

/// Whether `path` is a regular file holding an fdu metadata snapshot under a snapshot
/// name, checked without reading any of its content sidecars.
fn is_clearable_snapshot(path: &Path) -> Result<bool> {
    // Leftover staging/sidecar names are never snapshots even if they carry snapshot bytes.
    if matches!(
        path.file_name().map_or(NameShape::Other, name_shape),
        NameShape::SnapshotTemporary | NameShape::SidecarTemporary | NameShape::Sidecar
    ) {
        return Ok(false);
    }
    Ok(matches!(
        snapshot::identify_observed(path)?,
        ObservedFile::Regular { value: Identity::Current(_) | Identity::Stale(_), .. }
    ))
}

/// [`clear_snapshot`], given the names in `path`'s directory when the caller already
/// listed it. Every sidecar is still identified again immediately before it is removed.
fn clear_cache_among(path: &Path, names: Option<&DirectoryNames>) -> Result<SnapshotClear> {
    if !is_clearable_snapshot(path)? {
        // Refusing to delete what this code cannot identify is the whole safety property:
        // the cache directory may hold files fdu did not write.
        return Ok(SnapshotClear::default());
    }
    let paths = CachePaths::from_metadata(path);
    let sidecars = paths.sidecars(names)?;
    // A standalone clear just walked the directory. A replacement during that
    // listing must pass the same identification as a snapshot in a bulk clear.
    if names.is_none() && !is_clearable_snapshot(path)? {
        return Ok(SnapshotClear::default());
    }
    // `remove_file` unlinks a symbolic link rather than its target, so a link swapped in
    // after the check above can cost that link and never the file it points at.
    if !remove_present(path)? {
        return Ok(SnapshotClear::default());
    }
    let mut left = Vec::new();
    for (content_path, unit) in sidecars {
        match crate::content::paired_sidecar(&content_path, unit.as_ref())? {
            Some(crate::content::SidecarPrologue::Sidecar { .. }) => {
                remove_present(&content_path)?;
            }
            // Not removed: a file this process may not read cannot be told to be fdu's.
            Some(crate::content::SidecarPrologue::Denied) => left.push(content_path),
            None => {}
        }
    }
    Ok(SnapshotClear { removed: true, left })
}

/// Remove a file, returning whether this call removed it.
fn remove_present(path: &Path) -> Result<bool> {
    Ok(present(fs::remove_file(path), path)?.is_some())
}

/// Remove every fdu snapshot in a cache directory, current or stale, and reclaim the files
/// fdu left behind, leaving anything else alone.
///
/// Each file is identified again immediately before it is removed, so one replaced since
/// the listing by something that is not fdu's survives.
///
/// Snapshots go first and leftovers second, so "no snapshot for this sidecar" is decided
/// against the directory this call leaves rather than the one it found.
pub fn clear_all_caches(cache_dir: &Path) -> Result<ClearSummary> {
    let listed = list_caches(cache_dir)?;
    let names =
        DirectoryNames::new(entry_names(present(fs::read_dir(cache_dir), cache_dir)?, cache_dir)?);
    let mut summary = ClearSummary::default();
    for status in &listed {
        if status.is_fdu_snapshot() && clear_cache_among(&status.path, Some(&names))?.removed {
            summary.snapshots += 1;
        }
    }
    for status in &listed {
        if let CacheState::Leftover(kind) = status.state
            && clear_leftover(&status.path, kind)?
        {
            summary.leftovers += 1;
        }
    }
    Ok(summary)
}

/// Remove one file fdu left behind, if the rules for its kind allow it now.
///
/// Returns whether this call removed it. The status is read again here rather than trusted
/// from a listing: both rules are about the state of the directory at the moment of
/// removal, and a leftover is the one thing in the cache that another process may still be
/// writing.
fn clear_leftover(path: &Path, kind: LeftoverKind) -> Result<bool> {
    let Some(status) = status_at(path)? else { return Ok(false) };
    if status.state != CacheState::Leftover(kind) {
        return Ok(false);
    }
    let removable = match kind {
        // The reaper's threshold, not a second one: a temporary this old cannot belong to
        // a writer that is still running, which is what makes removing it safe without a
        // liveness check no platform can give.
        LeftoverKind::StagingTemporary => {
            let Some(metadata) = present(fs::symlink_metadata(path), path)? else {
                return Ok(false);
            };
            if !snapshot::is_cache_file(&metadata) {
                return Ok(false);
            }
            let Ok(modified) = metadata.modified() else { return Ok(false) };
            std::time::SystemTime::now()
                .duration_since(modified)
                .is_ok_and(|age| age >= snapshot::STALE_TEMP_AGE)
        }
        // Kept only while a snapshot image is at its snapshot path: one this clear left,
        // or one a writer published since the listing, either of which a later analyzed
        // scan can still use it for. Anything else there is not a snapshot and cannot
        // want this sidecar, so the sidecar goes and the scan that writes a snapshot at
        // that path writes a fresh one.
        LeftoverKind::OrphanedContent => !is_snapshot_image(&sidecar_snapshot_path(path))?,
    };
    if !removable {
        return Ok(false);
    }
    remove_present(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::ContentUnit;
    use crate::{CachePolicy, OpenFixture, open_fixture as open};

    /// Byte offset of the format version: it follows the eight-byte magic.
    const VERSION_OFFSET: usize = 8;

    /// Byte offset of the engine fingerprint: it follows the four-byte format version.
    const FINGERPRINT_OFFSET: usize = VERSION_OFFSET + 4;

    /// A name the cache gives snapshots, distinct per `seed`.
    fn layout_name(seed: u64) -> String {
        snapshot_file_name(seed)
    }

    /// The name the cache gives the lines unit's sidecar of the snapshot `seed` names.
    fn analysis_name(seed: u64) -> String {
        CachePaths::for_root_hash(Path::new("."), seed)
            .analysis(ContentUnit::Lines)
            .file_name()
            .expect("analysis name")
            .to_string_lossy()
            .into_owned()
    }

    fn seed(tree: &Path, snapshot_path: &Path) {
        std::fs::write(tree.join("a.txt"), b"hello").expect("write");
        let config = OpenFixture {
            cache_path: Some(snapshot_path.to_path_buf()),
            policy: CachePolicy::Auto,
            ..OpenFixture::default()
        };
        open(tree, &config).expect("seed");
    }

    /// Copy the snapshot at `from` to `to`, overwriting its format version.
    fn with_format_version(from: &Path, to: &Path, version: impl FnOnce(u32) -> u32) {
        let mut bytes = std::fs::read(from).expect("read snapshot");
        let range = VERSION_OFFSET..FINGERPRINT_OFFSET;
        let current = u32::from_le_bytes(bytes[range.clone()].try_into().expect("four bytes"));
        bytes[range].copy_from_slice(&version(current).to_le_bytes());
        std::fs::write(to, bytes).expect("write stale snapshot");
    }

    #[test]
    fn a_snapshot_reports_the_root_it_describes() {
        // The property that makes the cache inspectable: a hash-named file can say which
        // tree it belongs to.
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join(layout_name(1));
        seed(tree.path(), &path);

        let status = cache_status(&path).expect("status");
        assert!(status.bytes > 0);
        let info = status.snapshot().expect("header");
        assert_eq!(info.root, tree.path().canonicalize().expect("canonical"));
        assert_eq!(info.entries, 2, "the root plus one file");
    }

    #[test]
    fn content_sidecar_is_reported_and_cleared_with_its_snapshot() {
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join(layout_name(1));
        std::fs::write(tree.path().join("notes.md"), b"one two\n").expect("write");
        let config = OpenFixture {
            cache_path: Some(path.clone()),
            policy: CachePolicy::Auto,
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::NONE.with_lines(),
                ..crate::content::AnalysisRequest::default()
            },
            ..OpenFixture::default()
        };
        let (index, _) = open(tree.path(), &config).expect("seed analyzed cache");

        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(listed.len(), 1, "a sidecar is grouped with its snapshot");
        let Some(CacheState::Current(snapshot)) = listed.first().map(|status| &status.state) else {
            panic!("a current snapshot: {listed:?}");
        };
        assert_eq!(snapshot.identity, index.snapshot_identity());
        let [content] = listed[0].content.as_slice() else {
            panic!("the lines unit's sidecar alone: {listed:?}");
        };
        assert_eq!(content.unit, Some(SidecarUnit::Known(ContentUnit::Lines)));
        assert_eq!(
            content.state,
            ContentState::Current(ContentInfo {
                identity: index.content_identity(config.analysis.profile),
                records: 1,
            }),
            "status reports the identity the sidecar serves"
        );
        assert!(clear_cache(&path).expect("clear"));
        assert!(!path.exists());
        assert!(!crate::content::content_cache_path(&path, ContentUnit::Lines).exists());
    }

    #[test]
    fn stale_snapshots_are_reported_beside_a_current_one_and_all_are_cleared() {
        // Every release changes the engine fingerprint and some change the format, so a
        // cache that only recognised what this build writes would strand everything an
        // earlier build left. Each way of being stale is reported with its reason.
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let current = cache.path().join(layout_name(1));
        seed(tree.path(), &current);

        let older = cache.path().join(layout_name(2));
        with_format_version(&current, &older, |version| version - 1);
        let newer = cache.path().join(layout_name(3));
        with_format_version(&current, &newer, |version| version + 1);
        let other_engine = cache.path().join(layout_name(4));
        let mut bytes = std::fs::read(&current).expect("read");
        for byte in &mut bytes[FINGERPRINT_OFFSET..FINGERPRINT_OFFSET + 8] {
            *byte = !*byte;
        }
        std::fs::write(&other_engine, &bytes).expect("write");
        let truncated = cache.path().join(layout_name(5));
        let full = std::fs::read(&current).expect("read");
        std::fs::write(&truncated, &full[..full.len() - 1]).expect("truncate");
        // Hand-built rather than copied: only the magic and a lower version, the least an
        // earlier format is guaranteed to share with this one.
        let hand_built = cache.path().join(layout_name(6));
        let mut prologue = b"FDUSNAP\x00".to_vec();
        prologue.extend_from_slice(&1_u32.to_le_bytes());
        std::fs::write(&hand_built, &prologue).expect("write");

        let current_version = u32::from_le_bytes(
            full[VERSION_OFFSET..FINGERPRINT_OFFSET].try_into().expect("four bytes"),
        );
        let states = list_caches(cache.path())
            .expect("list")
            .into_iter()
            .map(|status| (status.path, status.state))
            .collect::<Vec<_>>();
        assert_eq!(states.len(), 6);
        assert!(matches!(states[0].1, CacheState::Current(_)));
        assert_eq!(
            states[1..],
            [
                (
                    older,
                    CacheState::Stale(StaleReason::OlderFormat { version: current_version - 1 })
                ),
                (
                    newer,
                    CacheState::Stale(StaleReason::NewerFormat { version: current_version + 1 })
                ),
                (other_engine, CacheState::Stale(StaleReason::OtherEngine)),
                (truncated.clone(), CacheState::Stale(StaleReason::Unreadable)),
                (hand_built, CacheState::Stale(StaleReason::OlderFormat { version: 1 })),
            ]
        );

        assert!(clear_cache(&truncated).expect("clear one"), "a truncated snapshot is still fdu's");
        assert_eq!(clear_all_caches(cache.path()).expect("clear").snapshots, 5);
        assert_eq!(
            list_caches(cache.path()).expect("list"),
            Vec::<crate::cache::CacheStatus>::new()
        );
    }

    #[test]
    fn a_stale_snapshot_takes_its_content_sidecar_with_it() {
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join(layout_name(1));
        std::fs::write(tree.path().join("notes.md"), b"one two\n").expect("write");
        let config = OpenFixture {
            cache_path: Some(path.clone()),
            policy: CachePolicy::Auto,
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::NONE.with_lines(),
                ..crate::content::AnalysisRequest::default()
            },
            ..OpenFixture::default()
        };
        open(tree.path(), &config).expect("seed analyzed cache");
        with_format_version(&path, &path, |version| version - 1);

        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(listed.len(), 1, "a stale snapshot's sidecar is grouped with it");
        assert!(matches!(listed[0].state, CacheState::Stale(StaleReason::OlderFormat { .. })));
        assert_eq!(listed[0].content.len(), 1, "the lines unit's sidecar");
        assert_eq!(clear_all_caches(cache.path()).expect("clear").snapshots, 1);
        assert!(!crate::content::content_cache_path(&path, ContentUnit::Lines).exists());
    }

    /// A sidecar this build cannot serve beside a snapshot it can is still fdu's: status
    /// labels it stale with the reason, whatever its contents after the magic, and
    /// clearing the snapshot takes it too, because pairing and clearing decide by magic.
    #[test]
    fn a_stale_sidecar_beside_a_current_snapshot_is_labelled_and_cleared() {
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join(layout_name(1));
        std::fs::write(tree.path().join("notes.md"), b"one two\n").expect("write");
        let config = OpenFixture {
            cache_path: Some(path.clone()),
            policy: CachePolicy::Auto,
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::NONE.with_lines(),
                ..crate::content::AnalysisRequest::default()
            },
            ..OpenFixture::default()
        };
        open(tree.path(), &config).expect("seed analyzed cache");
        let sidecar = crate::content::content_cache_path(&path, ContentUnit::Lines);
        let written = std::fs::read(&sidecar).expect("a sidecar");

        let mut older = written.clone();
        older[VERSION_OFFSET..FINGERPRINT_OFFSET].copy_from_slice(&4_u32.to_le_bytes());
        let mut newer = written.clone();
        newer[VERSION_OFFSET..FINGERPRINT_OFFSET].copy_from_slice(&99_u32.to_le_bytes());
        let mut other_engine = written.clone();
        other_engine[FINGERPRINT_OFFSET] ^= 0xff;
        let truncated = written[..written.len() - 1].to_vec();
        let mut unreadable_header = written.clone();
        let path_encoding_at = FINGERPRINT_OFFSET + 8;
        unreadable_header[path_encoding_at] ^= 0xff;
        for (image, reason) in [
            (older, StaleReason::OlderFormat { version: 4 }),
            (newer, StaleReason::NewerFormat { version: 99 }),
            (other_engine, StaleReason::OtherEngine),
            (truncated, StaleReason::Unreadable),
            (unreadable_header, StaleReason::Unreadable),
        ] {
            std::fs::write(&sidecar, &image).expect("rewrite the sidecar");
            let listed = list_caches(cache.path()).expect("list");
            assert_eq!(listed.len(), 1, "a stale sidecar is still grouped with its snapshot");
            assert!(matches!(listed[0].state, CacheState::Current(_)), "{listed:?}");
            let [content] = listed[0].content.as_slice() else {
                panic!("one sidecar: {listed:?}");
            };
            assert_eq!(content.bytes, u64::try_from(image.len()).expect("small"));
            assert_eq!(content.state, ContentState::Stale(reason), "{reason:?}");
            assert_eq!(cache_status(&path).expect("status").content, listed[0].content);
        }

        assert!(clear_cache(&path).expect("clear"));
        assert!(!path.exists());
        assert!(!sidecar.exists(), "the stale sidecar goes with its snapshot");
    }

    /// A sidecar this process may not read beside a snapshot fails neither a status nor a
    /// clear: status labels it stale and unreadable, a clear removes everything else and
    /// names what it left, since what it cannot read it cannot identify as fdu's, and
    /// afterwards it is listed as a file fdu does not recognize.
    #[cfg(unix)]
    #[test]
    fn a_sidecar_this_process_may_not_read_is_stale_and_left_by_a_clear() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join(layout_name(1));
        std::fs::write(tree.path().join("notes.md"), b"one two\n").expect("write");
        let config = OpenFixture {
            cache_path: Some(path.clone()),
            policy: CachePolicy::Auto,
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::ALL,
                ..crate::content::AnalysisRequest::default()
            },
            ..OpenFixture::default()
        };
        open(tree.path(), &config).expect("seed analyzed cache");
        let sidecar = |unit| crate::content::content_cache_path(&path, unit);
        let denied = sidecar(ContentUnit::Code);
        let bytes = std::fs::metadata(&denied).expect("a code sidecar").len();
        std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o000)).expect("chmod");

        let status = cache_status(&path).expect("status of an unreadable sidecar");
        assert!(matches!(status.state, CacheState::Current(_)), "{status:?}");
        let code = status
            .content
            .iter()
            .find(|content| content.unit == Some(SidecarUnit::Known(ContentUnit::Code)))
            .expect("the code sidecar is reported");
        assert_eq!(
            (code.bytes, &code.state),
            (bytes, &ContentState::Stale(StaleReason::Unreadable))
        );
        assert_eq!(status.content.len(), 3, "{status:?}");
        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(listed, vec![status], "grouped with its snapshot");

        let cleared = clear_snapshot(&path).expect("clear");
        assert_eq!(cleared, SnapshotClear { removed: true, left: vec![denied.clone()] });
        assert!(!path.exists());
        assert!(!sidecar(ContentUnit::Lines).exists() && !sidecar(ContentUnit::Words).exists());
        assert!(denied.exists(), "what fdu cannot identify stays");
        let listed = list_caches(cache.path()).expect("list after the clear");
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!((&listed[0].path, &listed[0].state), (&denied, &CacheState::Unrecognized));
        assert!(clear_all_caches(cache.path()).expect("clear all").is_empty());
        assert!(denied.exists());
    }

    #[test]
    fn unrecognized_files_are_listed_but_never_removed() {
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let path = cache.path().join(layout_name(1));
        seed(tree.path(), &path);
        let foreign = cache.path().join("notes.txt");
        std::fs::write(&foreign, b"not a snapshot").expect("write");
        // Another program's file under a snapshot's name: the name proves nothing.
        let impostor = cache.path().join(layout_name(2));
        std::fs::write(&impostor, b"FDUSNAQ and more bytes").expect("write");
        // One of fdu's snapshots under a name the cache never gives one, such as a backup
        // someone made: a listing cannot tell it from a user's own file.
        let renamed = cache.path().join("backup.bin");
        std::fs::copy(&path, &renamed).expect("copy");

        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(
            listed
                .iter()
                .map(|status| (status.path.clone(), status.state.label()))
                .collect::<Vec<_>>(),
            [
                (path.clone(), "current"),
                (impostor.clone(), "unrecognized"),
                (renamed.clone(), "unrecognized"),
                (foreign.clone(), "unrecognized"),
            ]
        );
        assert_eq!(listed[3].bytes, 14, "an unrecognized file still reports its size");

        assert!(!clear_cache(&impostor).expect("clear"));
        assert_eq!(clear_all_caches(cache.path()).expect("clear").snapshots, 1);
        for survivor in [&foreign, &impostor, &renamed] {
            assert!(survivor.exists(), "{} must survive", survivor.display());
        }
        assert_eq!(list_caches(cache.path()).expect("list").len(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_in_the_cache_is_never_followed_or_removed() {
        // A link named like a snapshot and pointing at a real snapshot outside the cache
        // directory: following it would report, and then delete, what it points at.
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let outside = tempfile::tempdir().expect("outside");
        let target = outside.path().join(layout_name(9));
        seed(tree.path(), &target);
        let link = cache.path().join(layout_name(1));
        std::os::unix::fs::symlink(&target, &link).expect("symlink");

        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].state, CacheState::Unrecognized);
        // A link's `st_size` is the length of the path it holds, which is the tempdir's,
        // so reporting it would put a machine-specific number in a byte total.
        assert_eq!(listed[0].bytes, 0, "a link has no size to report");
        assert_eq!(cache_status(&link).expect("status").state, CacheState::Unrecognized);

        assert!(clear_all_caches(cache.path()).expect("clear").is_empty());
        assert!(!clear_cache(&link).expect("clear"));
        assert!(std::fs::symlink_metadata(&link).is_ok(), "the link stays");
        assert!(
            cache_status(&target).expect("status").snapshot().is_some(),
            "and so does its target"
        );
    }

    #[test]
    fn a_directory_in_the_cache_is_listed_and_never_removed() {
        // Skipping directories hid them from every report: `--cache-status=all` showed
        // nothing and `--cache-clear=all` counted nothing, while the docs promised that
        // anything which is not a regular file is listed as unrecognized.
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let snapshot = cache.path().join(layout_name(1));
        seed(tree.path(), &snapshot);
        // Under a snapshot's own name, so the name cannot be what saves it.
        let nested = cache.path().join(layout_name(2));
        std::fs::create_dir(&nested).expect("create dir");

        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(
            listed
                .iter()
                .map(|status| (status.path.clone(), status.state.label()))
                .collect::<Vec<_>>(),
            [(snapshot, "current"), (nested.clone(), "unrecognized")]
        );
        // No byte count: `st_size` for a directory is 4096 on one filesystem, 0 on
        // Windows, and something else on the next, and it would be summed into the bytes
        // a status attributes to unrecognized files.
        assert_eq!(listed[1].bytes, 0, "a directory has no size to report");
        let single = cache_status(&nested).expect("status");
        assert_eq!(single.state, CacheState::Unrecognized);
        assert_eq!(single.bytes, 0, "and the single-path route agrees");

        assert_eq!(clear_all_caches(cache.path()).expect("clear").snapshots, 1);
        assert!(!clear_cache(&nested).expect("clear"));
        assert!(nested.is_dir(), "a directory is never removed");
    }

    /// Move a file's modification time, so an age rule is tested by stating an age rather
    /// than by waiting for one.
    fn set_modified(path: &Path, at: std::time::SystemTime) {
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open")
            .set_modified(at)
            .expect("set modified");
    }

    /// A moment old enough that no writer can still hold what was written then.
    fn beyond_the_reaper() -> std::time::SystemTime {
        std::time::SystemTime::now() - snapshot::STALE_TEMP_AGE - std::time::Duration::from_secs(1)
    }

    /// The staging name the writer gives `target`, with an arbitrary discriminator.
    fn staging_name(target: &str) -> String {
        format!(".{target}.tmp.7.0123456789abcdef.0")
    }

    /// A status as one string, so a listing's states and leftover kinds compare at once.
    fn describe(status: &CacheStatus) -> String {
        match &status.state {
            CacheState::Leftover(kind) => format!("leftover/{}", kind.label()),
            other => other.label().to_string(),
        }
    }

    #[test]
    fn fdus_own_leftovers_are_named_as_fdus_and_reclaimed_only_under_their_rules() {
        // Both files begin with an fdu magic and neither is a snapshot in place, so
        // calling them "not an fdu snapshot" told the user to leave fdu's own debris
        // alone, and nothing collected it.
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let current = cache.path().join(layout_name(1));
        seed(tree.path(), &current);
        let image = std::fs::read(&current).expect("read snapshot");

        // A writer killed between staging and rename, long enough ago that it cannot be
        // running.
        let abandoned = cache.path().join(staging_name(&layout_name(2)));
        std::fs::write(&abandoned, &image).expect("write");
        set_modified(&abandoned, beyond_the_reaper());
        // The same shape, written a moment ago: this one may be a live writer's.
        let in_flight = cache.path().join(staging_name(&layout_name(3)));
        std::fs::write(&in_flight, &image).expect("write");
        // A staging name over contents that are not fdu's: the name alone proves nothing.
        let impostor = cache.path().join(staging_name(&layout_name(4)));
        std::fs::write(&impostor, b"not a snapshot").expect("write");
        set_modified(&impostor, beyond_the_reaper());
        // A staged sidecar, and a sidecar whose snapshot is gone.
        let staged_sidecar = cache.path().join(staging_name(&analysis_name(5)));
        std::fs::write(&staged_sidecar, b"FDUCTNT\0payload").expect("write");
        set_modified(&staged_sidecar, beyond_the_reaper());
        let orphan = cache.path().join(analysis_name(6));
        std::fs::write(&orphan, b"FDUCTNT\0payload").expect("write");
        // A sidecar name over contents that are not fdu's.
        let foreign_sidecar = cache.path().join(analysis_name(7));
        std::fs::write(&foreign_sidecar, b"not a sidecar").expect("write");
        // A snapshot image under a sidecar's name, and under a staged sidecar's name. The
        // name says which magic to expect and the snapshot's is not it, so both are
        // unrecognized: reading them as snapshots would clear them under a name no
        // snapshot is given, and the staged one without the age rule its name carries.
        let snapshot_under_sidecar_name = cache.path().join(analysis_name(8));
        std::fs::write(&snapshot_under_sidecar_name, &image).expect("write");
        let snapshot_under_staged_sidecar_name = cache.path().join(staging_name(&analysis_name(9)));
        std::fs::write(&snapshot_under_staged_sidecar_name, &image).expect("write");
        set_modified(&snapshot_under_staged_sidecar_name, beyond_the_reaper());

        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(
            listed.iter().map(|status| (status.path.clone(), describe(status))).collect::<Vec<_>>(),
            [
                (abandoned.clone(), "leftover/staging_temporary".to_string()),
                (in_flight.clone(), "leftover/staging_temporary".to_string()),
                (impostor.clone(), "unrecognized".to_string()),
                (staged_sidecar.clone(), "leftover/staging_temporary".to_string()),
                (snapshot_under_staged_sidecar_name.clone(), "unrecognized".to_string()),
                (current.clone(), "current".to_string()),
                (orphan.clone(), "leftover/orphaned_content".to_string()),
                (foreign_sidecar.clone(), "unrecognized".to_string()),
                (snapshot_under_sidecar_name.clone(), "unrecognized".to_string()),
            ]
        );
        // The single-path route says the same, so neither depends on the listing to be
        // safe.
        for named in [&snapshot_under_sidecar_name, &snapshot_under_staged_sidecar_name] {
            assert_eq!(cache_status(named).expect("status").state, CacheState::Unrecognized);
        }

        let summary = clear_all_caches(cache.path()).expect("clear");
        assert_eq!(summary, ClearSummary { snapshots: 1, leftovers: 3 });
        for gone in [&abandoned, &staged_sidecar, &orphan, &current] {
            assert!(!gone.exists(), "{} should be reclaimed", gone.display());
        }
        for kept in [
            &in_flight,
            &impostor,
            &foreign_sidecar,
            &snapshot_under_sidecar_name,
            &snapshot_under_staged_sidecar_name,
        ] {
            assert!(kept.exists(), "{} must survive", kept.display());
        }
        // Idempotent, and the young temporary is still nobody's business to remove.
        assert_eq!(clear_all_caches(cache.path()).expect("clear"), ClearSummary::default());
    }

    #[test]
    fn a_sidecar_is_kept_while_a_snapshot_still_claims_it() {
        // The other half of the orphan rule: what makes a sidecar collectable is that no
        // snapshot is left to want it, decided at the moment of removal.
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let current = cache.path().join(layout_name(1));
        seed(tree.path(), &current);
        let sidecar = crate::content::content_cache_path(&current, ContentUnit::Lines);
        std::fs::write(&sidecar, b"FDUCTNT\0payload").expect("write");

        // Grouped with its snapshot rather than listed as debris.
        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].content_bytes(), Some(15));
        assert!(!clear_leftover(&sidecar, LeftoverKind::OrphanedContent).expect("clear"));
        assert!(sidecar.exists(), "its snapshot is still there");

        // Once the snapshot is gone, the same call collects it.
        assert!(remove_present(&current).expect("remove"));
        assert!(clear_leftover(&sidecar, LeftoverKind::OrphanedContent).expect("clear"));
        assert!(!sidecar.exists());
    }

    /// A build recognizes a later build's unit sidecar only by a label of this shape, so
    /// every unit's label must keep it, or an older build lists that unit's sidecar as a
    /// file that is not fdu's and never clears it.
    #[test]
    fn every_unit_label_has_the_shape_older_builds_recognize() {
        for &unit in ContentUnit::ALL {
            assert!(is_unit_label(unit.label().as_bytes()), "{unit:?}: {:?}", unit.label());
            let paths = CachePaths::from_metadata(Path::new(&layout_name(1)));
            let name = paths.analysis(unit);
            let name = name.file_name().expect("a file name");
            assert_eq!(name_shape(name), NameShape::Sidecar, "{unit:?}: {name:?}");
        }
    }

    #[test]
    fn shared_listing_limits_each_lookup_to_the_matching_prefix() {
        let names = DirectoryNames::new(
            ["ac", "ab.z", "aa", "ab", "ab.a", "b"].into_iter().map(OsString::from).collect(),
        );
        assert_eq!(names.with_prefix(OsStr::new("ab")), ["ab", "ab.a", "ab.z"].map(OsString::from));
        assert_eq!(names.with_prefix(OsStr::new("ad")), &[] as &[OsString]);
        assert_eq!(names.with_prefix(OsStr::new("z")), &[] as &[OsString]);
    }

    /// A sidecar a later build wrote for a unit this one does not know is still fdu's, and
    /// still its snapshot's: status lists it with that snapshot, stale, rather than as the
    /// leftover of an interrupted write, and a clear of the snapshot or of the whole
    /// directory removes it with the snapshot.
    #[test]
    fn a_sidecar_of_a_unit_this_build_does_not_know_goes_with_its_snapshot() {
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let mut image = b"FDUCTNT\0".to_vec();
        image.extend_from_slice(&10_u32.to_le_bytes());
        image.extend_from_slice(b"a later build's set");
        let mut pairs = Vec::new();
        for (snapshot, later) in [
            (layout_name(1), "0000000000000001.entities.analysis.bin"),
            (layout_name(2), "0000000000000002.entities.analysis.bin"),
            ("explicit".to_owned(), "explicit.entities.derived.bin"),
        ] {
            let (snapshot, later) = (cache.path().join(snapshot), cache.path().join(later));
            seed(tree.path(), &snapshot);
            std::fs::write(&later, &image).expect("a later build's sidecar");
            let status = cache_status(&snapshot).expect("status");
            assert_eq!(status.content.len(), 1, "paired with its snapshot: {status:?}");
            assert_eq!(status.content[0].unit, Some(SidecarUnit::Unknown("entities".into())));
            assert_eq!(status.content_bytes(), Some(image.len() as u64));
            assert_eq!(
                status.content[0].state,
                ContentState::Stale(StaleReason::NewerFormat { version: 10 })
            );
            pairs.push((snapshot, later));
        }
        let listed = list_caches(cache.path()).expect("list");
        assert!(
            listed.iter().all(|status| !matches!(status.state, CacheState::Leftover(_))),
            "{listed:?}"
        );

        let [(first, first_later), (_, second_later), (explicit, explicit_later)] =
            <[_; 3]>::try_from(pairs).expect("three pairs");
        assert!(clear_cache(&first).expect("clear"));
        assert!(!first_later.exists(), "cleared with its snapshot");
        assert!(clear_cache(&explicit).expect("clear"));
        assert!(!explicit_later.exists(), "cleared with its explicit snapshot");
        assert_eq!(clear_all_caches(cache.path()).expect("clear all").snapshots, 1);
        assert!(!second_later.exists(), "cleared with its snapshot by a clear of every one");
    }

    /// The legacy name of `tree.backup` is the name `tree`'s unit `backup` would have, but a
    /// later build's unit sidecar is never format 8: a format-8 file there is the dotted
    /// sibling's, which only that sibling lists and clears.
    #[test]
    fn a_dotted_siblings_legacy_sidecar_is_not_a_later_builds_unit() {
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let owner = cache.path().join("tree");
        let sibling = cache.path().join("tree.backup");
        seed(tree.path(), &owner);
        seed(tree.path(), &sibling);
        let legacy = CachePaths::from_metadata(&sibling).legacy_analysis();
        assert_eq!(legacy, CachePaths::from_metadata(&owner).labelled("backup"), "one name");
        let mut image = b"FDUCTNT\0".to_vec();
        image.extend_from_slice(&8_u32.to_le_bytes());
        image.extend_from_slice(b"an earlier build's sets");
        std::fs::write(&legacy, &image).expect("the sibling's format-8 sidecar");

        let owner_status = cache_status(&owner).expect("owner");
        assert!(owner_status.content.is_empty(), "{owner_status:?}");
        let sibling_status = cache_status(&sibling).expect("sibling");
        assert_eq!(sibling_status.content.len(), 1, "{sibling_status:?}");
        assert_eq!(sibling_status.content[0].unit, None, "{sibling_status:?}");

        assert!(clear_cache(&owner).expect("clear the owner"));
        assert!(legacy.exists(), "the owner's clear leaves the sibling's sidecar");
        assert!(clear_cache(&sibling).expect("clear the sibling"));
        assert!(!legacy.exists(), "the sibling's clear removes it");
    }

    /// A directory that can be entered but not listed names no unit this build does not
    /// know, so the status of a snapshot there still reports it and every unit it knows,
    /// and its clear still removes them, as they did before later units were looked for.
    #[cfg(unix)]
    #[test]
    fn a_snapshot_in_a_directory_that_cannot_be_listed_is_reported_and_cleared() {
        use std::os::unix::fs::PermissionsExt;

        if !crate::test_support::require_permission_bits() {
            return;
        }
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let sealed = cache.path().join("sealed");
        std::fs::create_dir(&sealed).expect("directory");
        let snapshot = sealed.join("tree.fdu");
        std::fs::write(tree.path().join("notes.md"), b"one two\n").expect("write");
        let config = OpenFixture {
            cache_path: Some(snapshot.clone()),
            policy: CachePolicy::Auto,
            analysis: crate::content::AnalysisRequest {
                profile: crate::content::AnalysisSet::ALL,
                ..crate::content::AnalysisRequest::default()
            },
            ..OpenFixture::default()
        };
        open(tree.path(), &config).expect("seed analyzed cache");
        let paths = CachePaths::from_metadata(&snapshot);
        let sidecars = crate::content::AnalysisSet::ALL
            .units()
            .map(|unit| paths.analysis(unit))
            .collect::<Vec<_>>();
        assert!(sidecars.iter().all(|sidecar| sidecar.exists()), "every metrics unit's set");

        let mode = |mode| {
            std::fs::set_permissions(&sealed, std::fs::Permissions::from_mode(mode))
                .expect("chmod");
        };
        mode(0o311);
        let status = cache_status(&snapshot);
        let cleared = clear_cache(&snapshot);
        mode(0o755);

        let status = status.expect("status");
        assert!(matches!(status.state, CacheState::Current(_)), "{status:?}");
        let units = status.content.iter().map(|content| content.unit.clone()).collect::<Vec<_>>();
        let known =
            crate::content::AnalysisSet::ALL.units().map(|unit| Some(SidecarUnit::Known(unit)));
        assert_eq!(units, known.collect::<Vec<_>>());
        assert!(cleared.expect("clear"), "removed");
        assert!(!snapshot.exists());
        assert!(sidecars.iter().all(|sidecar| !sidecar.exists()), "with every unit's set");
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_named_like_a_leftover_is_never_followed_or_removed() {
        let tree = tempfile::tempdir().expect("tempdir");
        let cache = tempfile::tempdir().expect("cache");
        let outside = tempfile::tempdir().expect("outside");
        let target = outside.path().join(layout_name(9));
        seed(tree.path(), &target);
        // No mtime is set: opening the link to age it would age its target instead, and
        // the rule that saves it here is that a link is not a regular file at all.
        let link = cache.path().join(staging_name(&layout_name(1)));
        std::os::unix::fs::symlink(&target, &link).expect("symlink");

        let listed = list_caches(cache.path()).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].state, CacheState::Unrecognized);
        assert!(clear_all_caches(cache.path()).expect("clear").is_empty());
        assert!(!clear_leftover(&link, LeftoverKind::StagingTemporary).expect("clear"));
        assert!(std::fs::symlink_metadata(&link).is_ok(), "the link stays");
        assert!(target.exists(), "and so does its target");
    }

    #[test]
    fn a_file_that_vanishes_before_removal_is_not_an_error() {
        // What a concurrent clear leaves this one to find: the file was identified, then
        // someone else removed it.
        let cache = tempfile::tempdir().expect("cache");
        let gone = cache.path().join(layout_name(1));
        assert!(!remove_present(&gone).expect("remove"));
        assert_eq!(status_at(&gone).expect("status"), None);
    }

    #[test]
    fn clearing_is_idempotent_and_an_absent_directory_is_empty() {
        let cache = tempfile::tempdir().expect("cache");
        let missing = cache.path().join("does-not-exist");
        assert_eq!(list_caches(&missing).expect("list"), Vec::<crate::cache::CacheStatus>::new());
        assert!(clear_all_caches(&missing).expect("clear").is_empty());
        let absent = missing.join(layout_name(1));
        assert!(!clear_cache(&absent).expect("clear"));
        assert_eq!(cache_status(&absent).expect("status").state, CacheState::Absent);
    }

    #[test]
    fn the_layout_names_what_default_cache_path_produces() {
        // `expect`, not `if let`: with no cache directory this test would otherwise assert
        // only its negative cases and pass without touching its subject. Every supported
        // platform resolves one, and `XDG_CACHE_HOME` names it everywhere if the platform
        // location does not.
        let tree = tempfile::tempdir().expect("tempdir");
        let path = crate::default_cache_path(tree.path())
            .expect("a user cache directory: set XDG_CACHE_HOME if this platform has none");
        assert_eq!(
            name_shape(path.file_name().expect("name")),
            NameShape::Snapshot,
            "{}",
            path.display()
        );
    }

    #[test]
    fn explicit_metadata_names_keep_distinct_analysis_siblings() {
        let first = CachePaths::from_metadata(Path::new("cache/root.a.snap"));
        let second = CachePaths::from_metadata(Path::new("cache/root.b.snap"));
        assert_eq!(
            first.analysis(ContentUnit::Code),
            Path::new("cache/root.a.snap.code.derived.bin")
        );
        assert_eq!(
            second.analysis(ContentUnit::Code),
            Path::new("cache/root.b.snap.code.derived.bin")
        );
        assert_ne!(first.analysis(ContentUnit::Code), second.analysis(ContentUnit::Code));
        let conventional =
            CachePaths::from_metadata(Path::new("cache/0123456789abcdef.metadata.bin"));
        for (unit, name) in [
            (ContentUnit::Lines, "cache/0123456789abcdef.lines.analysis.bin"),
            (ContentUnit::Code, "cache/0123456789abcdef.code.analysis.bin"),
            (ContentUnit::Words, "cache/0123456789abcdef.words.analysis.bin"),
            (ContentUnit::Structure, "cache/0123456789abcdef.structure.analysis.bin"),
        ] {
            assert_eq!(conventional.analysis(unit), Path::new(name));
        }
        assert_eq!(
            conventional.legacy_analysis(),
            Path::new("cache/0123456789abcdef.analysis.bin")
        );
        assert_eq!(
            CachePaths::for_root_hash(Path::new("cache"), 0x0123_4567_89ab_cdef),
            conventional,
            "a root hash and its snapshot name agree on every sibling"
        );
        let arbitrary = CachePaths::from_metadata(Path::new("cache/foo"));
        let conventional = CachePaths::from_metadata(Path::new("cache/foo.metadata.bin"));
        for &unit in ContentUnit::ALL {
            assert_ne!(arbitrary.analysis(unit), conventional.analysis(unit));
        }
        // No two units, of one snapshot or of two, share a sidecar.
        let mut every = [&first, &second, &arbitrary, &conventional]
            .into_iter()
            .flat_map(|paths| ContentUnit::ALL.iter().map(move |&unit| paths.analysis(unit)))
            .collect::<Vec<_>>();
        let named = every.len();
        every.sort();
        every.dedup();
        assert_eq!(every.len(), named);
        // Nor does a legacy name, among these snapshots: each is distinct from every other
        // legacy name and every unit's sidecar here.
        let legacy = [&first, &second, &arbitrary, &conventional].map(CachePaths::legacy_analysis);
        for name in &legacy {
            assert!(!every.contains(name), "{}", name.display());
        }
        assert_eq!(legacy.iter().collect::<std::collections::BTreeSet<_>>().len(), legacy.len());
        // But a metadata path ending in a unit's label has a legacy name that is another
        // path's unit sidecar, which only the format version tells apart: see
        // `a_legacy_name_holding_another_snapshots_set_is_left_alone`.
        for (owner, other) in [
            ("cache/foo", "cache/foo.lines"),
            ("cache/x.metadata.bin", "cache/x.lines.metadata.bin"),
        ] {
            assert_eq!(
                CachePaths::from_metadata(Path::new(other)).legacy_analysis(),
                CachePaths::from_metadata(Path::new(owner)).analysis(ContentUnit::Lines)
            );
        }
    }

    #[test]
    fn a_name_is_shaped_like_one_of_fdus_files_or_like_nothing() {
        // The shape is a gate, never evidence: each of these still has to carry the right
        // magic before the state that matches it can be reported.
        for (name, shape) in [
            ("0123456789abcdef.metadata.bin", NameShape::Snapshot),
            ("0123456789abcdef.lines.analysis.bin", NameShape::Sidecar),
            ("0123456789abcdef.words.analysis.bin", NameShape::Sidecar),
            // A unit a later build adds is still fdu's sidecar, and so is format 8's one.
            ("0123456789abcdef.symbols.analysis.bin", NameShape::Sidecar),
            ("0123456789abcdef.analysis.bin", NameShape::Sidecar),
            (
                ".0123456789abcdef.metadata.bin.tmp.1.0011223344556677.9",
                NameShape::SnapshotTemporary,
            ),
            (
                ".0123456789abcdef.code.analysis.bin.tmp.1.0011223344556677.9",
                NameShape::SidecarTemporary,
            ),
            (
                ".0123456789abcdef.analysis.bin.tmp.1.0011223344556677.9",
                NameShape::SidecarTemporary,
            ),
            // Near misses: uppercase hex, a missing discriminator, a target that is not a
            // name the cache gives, the sidecar of something that is not a snapshot, and
            // unit labels no unit is given.
            ("0123456789ABCDEF.metadata.bin", NameShape::Other),
            (".0123456789abcdef.metadata.bin.tmp.", NameShape::Other),
            (".0123456789abcdef.metadata.bin.tmp.backup", NameShape::Other),
            (".0123456789abcdef.metadata.bin.tmp.1.0011223344556677", NameShape::Other),
            (".0123456789abcdef.metadata.bin.tmp.1.001122334455667G.9", NameShape::Other),
            (".0123456789abcdef.metadata.bin.tmp.+1.0011223344556677.9", NameShape::Other),
            (".notes.txt.tmp.1.0011223344556677.9", NameShape::Other),
            ("notes.txt.analysis.bin", NameShape::Other),
            ("notes.txt.code.analysis.bin", NameShape::Other),
            ("0123456789abcdef.analysis.bin.analysis.bin", NameShape::Other),
            ("0123456789abcdef.Code.analysis.bin", NameShape::Other),
            ("0123456789abcdef..analysis.bin", NameShape::Other),
            ("0123456789abcdef.code.words.analysis.bin", NameShape::Other),
            ("0123456789abcdefcode.analysis.bin", NameShape::Other),
            ("0123456789abcdef.abcdefghijklmnopqrstuvwxyzabcdefg.analysis.bin", NameShape::Other),
            (".metadata.bin.tmp.1", NameShape::Other),
        ] {
            assert_eq!(name_shape(OsStr::new(name)), shape, "{name}");
        }
    }

    #[test]
    fn labels_list_every_variant_in_order() {
        let states = [
            CacheState::Current(SnapshotInfo {
                root: PathBuf::new(),
                identity: crate::ScanConfig::default().snapshot_identity(),
                entries: 1,
            }),
            CacheState::Stale(StaleReason::Unreadable),
            CacheState::Leftover(LeftoverKind::StagingTemporary),
            CacheState::Unrecognized,
            CacheState::Absent,
        ];
        assert_eq!(states.iter().map(CacheState::label).collect::<Vec<_>>(), CacheState::LABELS);
        assert_eq!(
            [LeftoverKind::StagingTemporary, LeftoverKind::OrphanedContent]
                .map(LeftoverKind::label),
            LeftoverKind::LABELS
        );
        let reasons = [
            StaleReason::OlderFormat { version: 1 },
            StaleReason::NewerFormat { version: 9 },
            StaleReason::OtherEngine,
            StaleReason::Unreadable,
        ];
        assert_eq!(reasons.map(StaleReason::label), StaleReason::LABELS);
        assert_eq!([CacheScope::Root, CacheScope::All].map(CacheScope::label), CacheScope::LABELS);
        assert_eq!(
            CacheScope::LABELS.map(CacheScope::parse),
            [Some(CacheScope::Root), Some(CacheScope::All)]
        );
    }

    #[test]
    fn non_regular_entries_across_all_cache_names_report_unrecognized_with_zero_bytes() {
        let cache = tempfile::tempdir().expect("cache");
        let snapshot_name = layout_name(1);
        let sidecar_name = analysis_name(2);
        let snap_temp_name = staging_name(&layout_name(3));
        let sidecar_temp_name = staging_name(&analysis_name(4));

        // Absent paths under every cache shape report Absent with zero bytes.
        for name in [&snapshot_name, &sidecar_name, &snap_temp_name, &sidecar_temp_name] {
            let missing = cache.path().join(name);
            assert_eq!(status_at(&missing).expect("absent status_at"), None);
            let status = cache_status(&missing).expect("absent status");
            assert_eq!(status.state, CacheState::Absent);
            assert_eq!(status.bytes, 0);
        }

        // Directories under every cache shape report Unrecognized with zero bytes, never Absent.
        for (index, name) in
            [&snapshot_name, &sidecar_name, &snap_temp_name, &sidecar_temp_name].iter().enumerate()
        {
            let dir_entry = cache.path().join(format!("dir-{index}"));
            fs::create_dir(&dir_entry).expect("mkdir");
            let entry = dir_entry.join(name);
            fs::create_dir(&entry).expect("mkdir entry");
            let status = cache_status(&entry).expect("dir status");
            assert_eq!(status.state, CacheState::Unrecognized, "{entry:?}");
            assert_eq!(status.bytes, 0, "{entry:?}");
        }

        #[cfg(unix)]
        {
            let tree = tempfile::tempdir().expect("tree");
            let outside = tempfile::tempdir().expect("outside");
            let external_snap = outside.path().join(layout_name(99));
            seed(tree.path(), &external_snap);
            let external_sidecar = outside.path().join(analysis_name(99));
            fs::write(&external_sidecar, b"FDUCTNT\0payload").expect("write sidecar");

            let links_dir = cache.path().join("links");
            fs::create_dir(&links_dir).expect("mkdir links");
            let snap_link = links_dir.join(&snapshot_name);
            std::os::unix::fs::symlink(&external_snap, &snap_link).expect("snap symlink");
            let sidecar_link = links_dir.join(&sidecar_name);
            std::os::unix::fs::symlink(&external_sidecar, &sidecar_link).expect("sidecar symlink");
            let snap_temp_link = links_dir.join(&snap_temp_name);
            std::os::unix::fs::symlink(&external_snap, &snap_temp_link).expect("temp symlink");
            let sidecar_temp_link = links_dir.join(&sidecar_temp_name);
            std::os::unix::fs::symlink(&external_sidecar, &sidecar_temp_link)
                .expect("sidecar temp symlink");

            let dangling_dir = cache.path().join("dangling");
            fs::create_dir(&dangling_dir).expect("mkdir dangling");
            let dangling = dangling_dir.join(&snapshot_name);
            std::os::unix::fs::symlink(outside.path().join("missing"), &dangling)
                .expect("dangling symlink");

            let loop_a = cache.path().join("loop_a");
            let loop_b = cache.path().join("loop_b");
            std::os::unix::fs::symlink(&loop_b, &loop_a).expect("loop a");
            std::os::unix::fs::symlink(&loop_a, &loop_b).expect("loop b");
            let intermediate_loop = loop_a.join(&snapshot_name);

            let fifo_dir = cache.path().join("fifos");
            fs::create_dir(&fifo_dir).expect("mkdir fifos");
            let snap_fifo = fifo_dir.join(&snapshot_name);
            let temp_fifo = fifo_dir.join(&snap_temp_name);
            let sidecar_fifo = fifo_dir.join(&sidecar_name);
            for fifo in [&snap_fifo, &temp_fifo, &sidecar_fifo] {
                assert!(
                    std::process::Command::new("mkfifo")
                        .arg(fifo)
                        .status()
                        .expect("mkfifo")
                        .success()
                );
            }

            for entry in [
                &snap_link,
                &sidecar_link,
                &snap_temp_link,
                &sidecar_temp_link,
                &dangling,
                &intermediate_loop,
                &snap_fifo,
                &temp_fifo,
                &sidecar_fifo,
            ] {
                let status = cache_status(entry).expect("non-regular cache_status");
                assert_eq!(
                    status.state,
                    CacheState::Unrecognized,
                    "non-regular entry must never be hidden as Absent: {}",
                    entry.display()
                );
                assert_eq!(status.bytes, 0, "non-regular entry must report 0 bytes: {entry:?}");
            }

            let listed = list_caches(&links_dir).expect("list links");
            assert_eq!(listed.len(), 4, "all four symlinks stay visible");
            assert!(
                listed
                    .iter()
                    .all(|status| status.state == CacheState::Unrecognized && status.bytes == 0),
                "listed symlinks must be Unrecognized with 0 bytes: {listed:?}"
            );
        }
    }

    #[test]
    fn cache_status_tracks_replaced_handle_bytes_and_state() {
        let small_tree = tempfile::tempdir().expect("small tree");
        let large_tree = tempfile::tempdir().expect("large tree");
        let cache = tempfile::tempdir().expect("cache");

        let small_snap = cache.path().join("small.snap");
        seed(small_tree.path(), &small_snap);
        let small_bytes = fs::read(&small_snap).expect("read small");

        for i in 0..8 {
            fs::write(large_tree.path().join(format!("file-{i}.txt")), b"content").expect("write");
        }
        let large_snap = cache.path().join("large.snap");
        seed(large_tree.path(), &large_snap);
        let large_bytes = fs::read(&large_snap).expect("read large");
        assert_ne!(small_bytes.len(), large_bytes.len());

        let target = cache.path().join(layout_name(10));
        fs::write(&target, &small_bytes).expect("write small");
        let first = cache_status(&target).expect("status small");
        assert_eq!(first.bytes, u64::try_from(small_bytes.len()).expect("len"));
        assert_eq!(first.snapshot().expect("small info").entries, 2);

        fs::write(&target, &large_bytes).expect("replace with large");
        let second = cache_status(&target).expect("status large");
        assert_eq!(second.bytes, u64::try_from(large_bytes.len()).expect("len"));
        assert_eq!(second.snapshot().expect("large info").entries, 10);

        let foreign = b"not-a-snapshot-payload";
        fs::write(&target, foreign).expect("replace with foreign");
        let third = cache_status(&target).expect("status foreign");
        assert_eq!(third.state, CacheState::Unrecognized);
        assert_eq!(third.bytes, u64::try_from(foreign.len()).expect("len"));

        fs::remove_file(&target).expect("remove");
        let fourth = cache_status(&target).expect("status absent");
        assert_eq!(fourth.state, CacheState::Absent);
        assert_eq!(fourth.bytes, 0);
    }

    #[cfg(unix)]
    #[test]
    fn cache_status_reports_handle_bytes_consistently_under_concurrent_replacement() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Barrier};

        let small_tree = tempfile::tempdir().expect("small tree");
        let large_tree = tempfile::tempdir().expect("large tree");
        let cache = tempfile::tempdir().expect("cache");
        let scratch = tempfile::tempdir().expect("scratch");

        let small_src = scratch.path().join("small.snap");
        seed(small_tree.path(), &small_src);
        let small_bytes = fs::read(&small_src).expect("read small");
        let small_len = u64::try_from(small_bytes.len()).expect("small len");

        for i in 0..8 {
            fs::write(large_tree.path().join(format!("file-{i}.txt")), b"content").expect("write");
        }
        let large_src = scratch.path().join("large.snap");
        seed(large_tree.path(), &large_src);
        let large_bytes = fs::read(&large_src).expect("read large");
        let large_len = u64::try_from(large_bytes.len()).expect("large len");
        assert_ne!(small_len, large_len);

        // 1. Atomic swaps between small snapshot, large snapshot, and symlink:
        //    bytes must always match the exact handle decoded, and symlink must never hide as Absent.
        let snap_path = cache.path().join(layout_name(20));
        fs::write(&snap_path, &small_bytes).expect("seed snap");
        let done = Arc::new(AtomicBool::new(false));
        let start = Arc::new(Barrier::new(2));

        std::thread::scope(|scope| {
            let writer_done = Arc::clone(&done);
            let writer_start = Arc::clone(&start);
            let writer_path = snap_path.clone();
            let writer_dir = cache.path().to_path_buf();
            let link_target = small_src.clone();
            let small_buf = small_bytes.clone();
            let large_buf = large_bytes.clone();
            scope.spawn(move || {
                writer_start.wait();
                let mut turn = 0u64;
                while !writer_done.load(Ordering::Relaxed) {
                    let stage = writer_dir.join(format!("swap-stage-{turn}"));
                    match turn % 3 {
                        0 => fs::write(&stage, &small_buf).expect("stage small"),
                        1 => fs::write(&stage, &large_buf).expect("stage large"),
                        _ => std::os::unix::fs::symlink(&link_target, &stage).expect("stage link"),
                    }
                    fs::rename(&stage, &writer_path).expect("atomic swap");
                    turn += 1;
                }
            });

            start.wait();
            for _ in 0..300 {
                let status = cache_status(&snap_path).expect("status during swap");
                match &status.state {
                    CacheState::Current(info) if info.entries == 2 => {
                        assert_eq!(status.bytes, small_len, "small snapshot byte mismatch");
                    }
                    CacheState::Current(info) if info.entries == 10 => {
                        assert_eq!(status.bytes, large_len, "large snapshot byte mismatch");
                    }
                    CacheState::Unrecognized => {
                        assert_eq!(status.bytes, 0, "swapped symlink must report 0 bytes");
                    }
                    other => panic!("unexpected state during atomic swap: {other:?} ({status:?})"),
                }
            }
            done.store(true, Ordering::Relaxed);
        });

        // 2. Staging temporary swapped between valid snapshot, larger foreign file, and deleted:
        //    deleted temp becomes Absent (never Unrecognized with stale bytes), and regular
        //    states always report their own handle's byte count.
        let temp_path = cache.path().join(staging_name(&layout_name(21)));
        let foreign_bytes = vec![b'x'; small_bytes.len() + 64];
        let foreign_len = u64::try_from(foreign_bytes.len()).expect("foreign len");
        fs::write(&temp_path, &small_bytes).expect("seed temp");
        let done = Arc::new(AtomicBool::new(false));
        let start = Arc::new(Barrier::new(2));

        std::thread::scope(|scope| {
            let writer_done = Arc::clone(&done);
            let writer_start = Arc::clone(&start);
            let writer_path = temp_path.clone();
            let writer_dir = cache.path().to_path_buf();
            let small_buf = small_bytes.clone();
            let foreign_buf = foreign_bytes.clone();
            scope.spawn(move || {
                writer_start.wait();
                let mut turn = 0u64;
                while !writer_done.load(Ordering::Relaxed) {
                    match turn % 3 {
                        0 => {
                            let stage = writer_dir.join(format!("temp-stage-{turn}"));
                            fs::write(&stage, &small_buf).expect("stage snap temp");
                            fs::rename(&stage, &writer_path).expect("swap snap temp");
                        }
                        1 => {
                            let stage = writer_dir.join(format!("temp-stage-{turn}"));
                            fs::write(&stage, &foreign_buf).expect("stage foreign temp");
                            fs::rename(&stage, &writer_path).expect("swap foreign temp");
                        }
                        _ => {
                            let _ = fs::remove_file(&writer_path);
                        }
                    }
                    turn += 1;
                }
            });

            start.wait();
            for _ in 0..300 {
                let status = cache_status(&temp_path).expect("temp status during swap");
                match &status.state {
                    CacheState::Leftover(LeftoverKind::StagingTemporary) => {
                        assert_eq!(status.bytes, small_len, "staged snapshot byte mismatch");
                    }
                    CacheState::Unrecognized => {
                        assert_eq!(status.bytes, foreign_len, "foreign file byte mismatch");
                    }
                    CacheState::Absent => {
                        assert_eq!(status.bytes, 0, "absent staging temp must report 0 bytes");
                    }
                    other => panic!("unexpected temp state: {other:?} ({status:?})"),
                }
            }
            done.store(true, Ordering::Relaxed);
        });
    }
}
