//! The observation and commit contract shared by every producer and consumer.
//!
//! The walker, revalidator, and watch layer produce [`Observation`] batches. The index
//! arbitrates their preconditions, removes no-ops, and creates a [`Commit`] only after
//! every effective fact, reducer, and state change is known. The journal retains those
//! commits as the only source of change truth.
//!
//! Three properties are load-bearing, and the rest of the crate depends on them:
//!
//! - **Observations carry truth, not hints.** A producer stats before it emits. Filesystem
//!   events on most platforms carry no metadata, so a raw event is never a delta.
//! - **Conditional observations cannot overwrite newer state.** Revalidation attaches
//!   state plus generation and revision guards from the start of its check. If another
//!   producer commits a conflicting change first, arbitration rejects the delayed
//!   observation.
//! - **Commits contain changes, not attempts.** No-ops and stale observations do not
//!   advance the public clock or consume journal space.

use std::path::{Path, PathBuf};

use crate::stored_state::EntryScope;

/// A monotonic logical clock, in the spirit of Watchman's clockspec but process-local.
///
/// Every [`Commit`] is stamped, so a consumer can ask "what changed since C?"
/// rather than having to hold a live subscription.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Clock(pub u64);

impl Clock {
    /// The clock before anything has been applied.
    pub const ZERO: Clock = Clock(0);

    /// The next clock value, or `None` when the process-local clock is exhausted.
    #[inline]
    #[must_use]
    pub const fn checked_next(self) -> Option<Clock> {
        match self.0.checked_add(1) {
            Some(value) => Some(Clock(value)),
            None => None,
        }
    }
}

/// What kind of filesystem entry a record describes.
///
/// The numeric values reach the snapshot format, so they are pinned: never renumber a
/// variant, only append.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum EntryKind {
    /// Regular file.
    File = 0,
    /// Directory.
    Dir = 1,
    /// Symbolic link retained without following it.
    Symlink = 2,
    /// Other filesystem object such as a socket or device.
    Other = 3,
}

impl EntryKind {
    /// Recover a kind from its pinned on-disk value.
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::File),
            1 => Some(Self::Dir),
            2 => Some(Self::Symlink),
            3 => Some(Self::Other),
            _ => None,
        }
    }

    #[inline]
    /// Whether this kind is a directory.
    pub const fn is_dir(self) -> bool {
        matches!(self, Self::Dir)
    }
}

/// Declares a public fieldless enum, and a private `DECLARED` array of its variants in
/// declaration order, from one list of variants.
///
/// An enum whose `ALL` a binding or test is held to builds `ALL` from `DECLARED`, so a
/// variant added to the enum is in `ALL` by construction. A test can check a list's order
/// and labels but not that nothing is missing from it, and an exhaustive match that names
/// a new variant does not put it in the list (review B3 on #242).
macro_rules! enum_with_declared_variants {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident,)+
        }
    ) => {
        $(#[$meta])*
        pub enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            /// Every variant, in declaration order: the one list the enum is declared from.
            const DECLARED: [Self; [$(stringify!($variant)),+].len()] = [$(Self::$variant),+];
        }
    };
}

/// For an enum declared elsewhere in the crate whose `ALL` a binding is held to, such as
/// `content::ContentUnit`.
pub(crate) use enum_with_declared_variants;

enum_with_declared_variants! {
    /// Which clock a report reads an entry's time from.
    ///
    /// One report reads one clock everywhere: its time windows, its time sort, the tree's age
    /// column, `recent`, `ages`, and every row's age.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
    pub enum TimeBasis {
        /// When the entry last changed in any way, its content or its metadata, arriving by
        /// copy or extraction included: the newer of its modification and status-change times
        /// ([`Attrs::times`]).
        ///
        /// The default, because its errors point the safe way for both questions a time
        /// answers: asked what is new, it over-includes (a `chmod` looks new) rather than
        /// omits a copy that kept old times; asked what is old, it holds back a just-restored
        /// backup rather than calling it stale.
        ///
        /// A link count is the file's own metadata, so making or removing a hard link to a
        /// file anywhere moves the status change of every other name it has: a package store
        /// that installs by linking (`uv`, `pnpm`), `cp -l`, and `git clone --local` move it
        /// in every tree sharing the files. A watch or an observing opened root reads a name
        /// again only where an event names it, so another name keeps its old status change
        /// until it is next read (review G3 on #209).
        #[default]
        Changed,
        /// When the entry's content was last written, as `ls -l` shows: for content age, or
        /// when a bulk `chmod`, `chown`, or relabel moved every status-change time at once, or
        /// in a tree whose files are hard-linked from elsewhere, which no link moves.
        Modified,
    }
}

impl TimeBasis {
    /// Every basis, in declaration order: the vocabulary each surface states, and the one
    /// the Python package is held to (`contract()["time_bases"]`).
    ///
    /// Built from the enum's own declaration, so a basis added there is listed here, and
    /// this array's length fails to compile until it is updated.
    pub const ALL: [Self; 2] = Self::DECLARED;

    /// Parse the library's spelling: `changed` or `modified`.
    ///
    /// The expectation only, as [`crate::query::ViewSpec::parse`] returns it, so each
    /// surface names its own knob in front of it.
    pub fn parse(value: &str) -> std::result::Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "changed" => Ok(Self::Changed),
            "modified" => Ok(Self::Modified),
            _ => Err("expected one of changed, modified".to_owned()),
        }
    }

    /// Stable label, the inverse of [`Self::parse`].
    pub const fn label(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Modified => "modified",
        }
    }
}

/// An entry's time on both clocks, in nanoseconds since the Unix epoch.
///
/// A directory's is the newest of each clock beneath it, so the index maintains both and
/// a report reads either without another pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Times {
    /// Modification time.
    pub modified: i64,
    /// Change time: the newer of modification and status change.
    pub changed: i64,
}

impl Times {
    /// Below every time on both clocks, so a maximum absorbs it: a subtree with nothing in
    /// it.
    pub const NONE: Self = Self { modified: i64::MIN, changed: i64::MIN };

    /// The time on `basis`'s clock.
    #[inline]
    pub const fn get(self, basis: TimeBasis) -> i64 {
        match basis {
            TimeBasis::Changed => self.changed,
            TimeBasis::Modified => self.modified,
        }
    }

    /// The newer of two times on each clock separately.
    #[inline]
    #[must_use]
    pub const fn max(self, other: Self) -> Self {
        Self {
            modified: if other.modified > self.modified { other.modified } else { self.modified },
            changed: if other.changed > self.changed { other.changed } else { self.changed },
        }
    }
}

/// The stat fields an entry contributes to roll-ups, plus the ones that identify it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Attrs {
    /// Apparent size in bytes.
    pub size: u64,
    /// Allocated size in bytes (block count x 512 on Unix). Falls back to `size` on
    /// platforms that do not report block counts.
    pub allocated: u64,
    /// Modification time, nanoseconds since the Unix epoch.
    pub mtime_ns: i64,
    /// Inode change time, nanoseconds since the Unix epoch. Zero where unavailable.
    pub ctime_ns: i64,
    /// Inode number. Zero where unavailable.
    pub inode: u64,
    /// Device number. Zero where unavailable.
    pub dev: u64,
}

impl Attrs {
    /// When the entry last changed: the newer of its modification time and its status
    /// change time, or `None` where the status change time was not observed.
    ///
    /// A status change time is set by the kernel whenever data or metadata is written,
    /// so it catches what modification time misses: a copy or an extracted archive that
    /// restored an old modification time is still new by this clock. The maximum rather
    /// than `ctime_ns` alone keeps an entry whose modification time was set into the
    /// future from hiding behind an older status change. Unobserved is unknown, never
    /// old: an entry read without a handle on Windows has no status change time, and
    /// treating its zero as 1970 would put new data in the oldest band.
    #[inline]
    pub const fn change_time_ns(&self) -> Option<i64> {
        if self.ctime_ns == 0 {
            None
        } else if self.ctime_ns > self.mtime_ns {
            Some(self.ctime_ns)
        } else {
            Some(self.mtime_ns)
        }
    }

    /// The entry's time on both clocks.
    ///
    /// An entry whose status change was not observed is timed by its modification time
    /// on the change-time clock: a lower bound of its change time, never a zero. One such
    /// entry almost never moves a directory's time, which is the newest of everything
    /// beneath it, while leaving it unknown would blank the age of every ancestor; a
    /// report counts the files so timed where a window or `ages` counted one
    /// ([`Self::change_time_ns`] still says whether a status change was observed).
    #[inline]
    pub const fn times(&self) -> Times {
        let changed = match self.change_time_ns() {
            Some(changed) => changed,
            None => self.mtime_ns,
        };
        Times { modified: self.mtime_ns, changed }
    }

    /// The change-detection fingerprint for these attributes.
    #[inline]
    pub const fn fingerprint(&self) -> Fingerprint {
        Fingerprint {
            size: self.size,
            mtime_ns: self.mtime_ns,
            ctime_ns: self.ctime_ns,
            inode: self.inode,
            dev: self.dev,
        }
    }
}

/// The fingerprint used to decide whether an entry really changed.
///
/// Size and mtime alone are not enough. mtime is user-settable, and some applications
/// roll it back after modifying a file; ctime is kernel-controlled and cannot be set
/// directly. Borg keys on ctime/size/inode and restic requires both mtime and ctime to
/// match, and this engine follows them: an index that keys purely on mtime is trusting a
/// value userspace can forge.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Fingerprint {
    /// Apparent file size.
    pub size: u64,
    /// Modification time in nanoseconds since the Unix epoch.
    pub mtime_ns: i64,
    /// Inode-change time in nanoseconds since the Unix epoch.
    pub ctime_ns: i64,
    /// Platform inode or file identity component.
    pub inode: u64,
    /// Platform device or volume identity component.
    pub dev: u64,
}

/// Semantic inputs that decide which entries and derived values belong in an index.
///
/// Operational settings such as producer batch size are intentionally absent. A
/// snapshot may be reused only when this value matches exactly.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct ScanScope {
    /// Maximum retained relative depth, or unlimited when absent.
    pub max_depth: Option<usize>,
    /// Whether directory symlinks are followed.
    pub follow_symlinks: bool,
    /// Whether traversal stays on the root filesystem.
    pub one_filesystem: bool,
    /// Identity of leading-dot component admission and its exact-name allowlist.
    pub hidden_fingerprint: u64,
    /// Whether filesystem objects outside files, directories, and symlinks are excluded.
    pub exclude_special: bool,
    /// Ignored population retained by this scan.
    pub population: crate::query::IgnoredEntries,
    /// Identity of the compiled ignore policy.
    pub ignore_rules_fingerprint: u64,
    /// Identity of the compiled type-classification policy.
    pub type_rules_fingerprint: u64,
    /// Identity of the enabled reducer set.
    pub reducers_fingerprint: u64,
}

/// Answer-semantics identity derived from validated classification and reducer rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct SemanticIdentity {
    /// Identity of the compiled ignore policy.
    pub ignore_rules_fingerprint: u64,
    /// Identity of the compiled type-classification policy.
    pub type_rules_fingerprint: u64,
    /// Identity of the enabled reducer set.
    pub reducers_fingerprint: u64,
}

/// Opaque identity of one opened-root lifetime.
///
/// This process-local value prevents a cursor or expected version from one open from
/// being accepted by another whose sequence happens to match. It is not a credential
/// and is never persisted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct SessionId(pub(crate) u64);

impl SessionId {
    /// Return the process-local opaque value for a language or wire adapter.
    ///
    /// This value is an identity, not a credential. Consumers should preserve it exactly
    /// and must not infer ordering or lifetime from it.
    pub const fn opaque(self) -> u64 {
        self.0
    }

    /// Recover an opaque session identity previously returned by [`Self::opaque`].
    ///
    /// Zero is reserved and never identifies a live opened root.
    pub const fn from_opaque(value: u64) -> Option<Self> {
        if value == 0 { None } else { Some(Self(value)) }
    }
}

/// Identity and exact sequence of one committed opened-root state.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct EngineVersion {
    /// Live owner that minted this version.
    pub session: SessionId,
    /// Exact committed index sequence observed by the read.
    pub sequence: Clock,
    /// Filesystem-fact identity bound when the root was opened.
    pub scope: EntryScope,
    /// Classification and reducer identity bound when the root was opened.
    pub semantics: SemanticIdentity,
}

impl ScanScope {
    /// Whether an index of this scope observed `.gitignore` control state.
    ///
    /// False when the scan ran with [`ScanConfig::read_controls`](crate::ScanConfig) off:
    /// no control file was read and no entry was classified. Such an index cannot say
    /// whether an entry is ignored, so
    /// [`Index::is_ignored`](crate::Index::is_ignored),
    /// [`Index::controls`](crate::Index::controls), and the partition accessors
    /// ([`Index::partition_total`](crate::Index::partition_total) and its per-directory
    /// forms) refuse with [`Error::ControlStateNotObserved`] rather than answer "not
    /// ignored" for everything, and a shared
    /// [`ChildSnapshot`](crate::ChildSnapshot) carries no ignore bit or partitions.
    ///
    /// The ignore-rules fingerprint is derived from the scope's
    /// [`ControlTierIdentity`](crate::ControlTierIdentity), which reserves zero for a tier
    /// that observed nothing; a caller holding the identity asks it directly.
    pub const fn observes_controls(self) -> bool {
        self.ignore_rules_fingerprint != 0
    }

    /// The part of this validated scope that determines retained filesystem facts.
    pub const fn entry_scope(self) -> EntryScope {
        EntryScope {
            max_depth: self.max_depth,
            follow_symlinks: self.follow_symlinks,
            one_filesystem: self.one_filesystem,
            hidden_fingerprint: self.hidden_fingerprint,
            exclude_special: self.exclude_special,
            population: self.population,
            control_fingerprint: if matches!(self.population, crate::query::IgnoredEntries::Include)
            {
                0
            } else {
                self.ignore_rules_fingerprint
            },
        }
    }

    /// The part of this validated scope that determines classifications and roll-ups.
    pub const fn semantic_identity(self) -> SemanticIdentity {
        SemanticIdentity {
            ignore_rules_fingerprint: self.ignore_rules_fingerprint,
            type_rules_fingerprint: self.type_rules_fingerprint,
            reducers_fingerprint: self.reducers_fingerprint,
        }
    }
}

/// Where a value came from, so a consumer can trade speed for certainty knowingly.
///
/// Ordered weakest-last: comparing two sources yields the one to trust less, which is
/// what a roll-up needs when combining a subtree.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Default)]
pub enum Source {
    /// Observed from the filesystem by this process.
    #[default]
    Scanned,
    /// Loaded from a snapshot and re-verified by a fresh stat this session.
    Revalidated,
    /// Loaded from a snapshot; a change journal reported nothing touching this subtree
    /// since the cursor, and nothing has re-checked it.
    ///
    /// Named for what actually happened — a journal *scoped* the work — rather than for
    /// what a reader might wish it meant. Nothing here was confirmed against the
    /// filesystem: a scoped revalidation stats the paths the journal names and does not
    /// stat the rest, so this value rests on the journal having been complete.
    ///
    /// It is deliberately weaker than [`Self::Revalidated`] because that assumption is
    /// known to fail. macOS `FSEvents` will report `HistoryDone` after silently dropping
    /// history, with no degradation flag, which means a journal answer can be wrong
    /// without announcing it. Journal-assisted revalidation therefore bounds exposure
    /// with a maximum age and a periodic full sweep; those are risk controls, not
    /// proofs, and they do not make any individual answer here verified.
    JournalScoped,
    /// Loaded from a snapshot and not re-checked since.
    Cached,
}

/// Whether a value covers everything beneath its path.
///
/// This is the **structural coverage** axis, and only that. How far to *trust* what is
/// covered is [`Source`], and the two are deliberately independent: a cached value
/// covers the whole subtree but may be out of date, while a half-built one covers less
/// than the subtree but every byte in it was just observed.
///
/// An enum rather than a boolean because coverage will gain more ways to be incomplete
/// — truncated by a cap, cancelled, failed — and ordered worst-last so roll-ups combine
/// by taking the maximum. Those variants are not here yet; see the progressive-results
/// plan for the lifecycle they belong to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Default)]
#[non_exhaustive]
pub enum Status {
    /// The value accounts for everything beneath this path that is in scope.
    #[default]
    Complete,
    /// The value does not account for everything beneath this path.
    ///
    /// **Not a promise of monotonicity.** A value being built by an additive walk only
    /// grows, but one left incomplete by reconciliation errors can move either way once
    /// the missing part is read. Monotonicity is a property of the *producer* that is
    /// running, not of this status, and a consumer that needs it must know a walk is in
    /// progress rather than infer it from here.
    Partial,
}

/// Everything a consumer needs to decide how far to trust one value.
///
/// A *view* type, built on demand rather than stored: the index keeps one [`Source`]
/// byte per entry and its observation timestamps once, because on a tree of millions
/// of entries the timestamps are shared by nearly all of them and a per-entry struct
/// would cost more memory than the information is worth.
///
/// The three facts are independent on purpose, because they answer different
/// questions. [`Status`] asks how much of the subtree the number covers;
/// [`Source`] asks how far to trust what it covers; `observed_at_ns` asks when.
/// A [`Status::Complete`] but [`Source::Cached`] value is a point estimate that may
/// move either way and reads as "about 3.2 GB, as of two minutes ago", while a
/// [`Status::Partial`] value is missing part of its subtree and reads as "3.2 GB so
/// far". Collapsing them would make a shrinking number look like a defect.
///
/// Note that "3.2 GB so far" is only a *lower bound that grows* while an additive walk
/// is running. See [`Status::Partial`]: the status records coverage, not direction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Provenance {
    /// Where the value came from.
    pub source: Source,
    /// When the underlying filesystem observation was made, in nanoseconds since the
    /// Unix epoch. For [`Source::Cached`] this is when the snapshot captured it — the
    /// "as of" a consumer displays. Zero when unknown.
    pub observed_at_ns: i64,
    /// How settled the value is.
    pub status: Status,
}

impl Source {
    /// Whether a value from this source was checked against the filesystem during
    /// this session.
    pub const fn is_verified(self) -> bool {
        matches!(self, Self::Scanned | Self::Revalidated)
    }
}

impl Provenance {
    /// Freshly observed by this process, complete.
    pub const fn scanned(observed_at_ns: i64) -> Self {
        Self { source: Source::Scanned, observed_at_ns, status: Status::Complete }
    }

    /// Combine with another value's provenance, taking the less trustworthy of each
    /// fact.
    ///
    /// This is what makes a directory only as trustworthy as its least trustworthy
    /// descendant: the weakest source, the oldest observation, and the worst status.
    ///
    /// Every fact fails closed, including time: an unknown `observed_at_ns` is
    /// absorbing rather than skipped, so a subtree with one contributor of unknown age
    /// reports an unknown age instead of a precise time it cannot prove.
    ///
    /// There is deliberately **no identity element**. Because unknown is absorbing, it
    /// cannot double as the seed of a fold, and a caller aggregating a possibly-empty
    /// set must represent emptiness separately (`Option<Provenance>`) rather than
    /// seeding with a zero timestamp — otherwise every roll-up would come out unknown.
    #[must_use]
    pub fn combine(self, other: Self) -> Self {
        Self {
            source: self.source.max(other.source),
            observed_at_ns: match (self.observed_at_ns, other.observed_at_ns) {
                // Unknown is contagious, not skipped. Zero means "we cannot say when",
                // and the honest combination of a known time with an unknown one is
                // still unknown: a parent that drops the unknown contributor would
                // advertise a precise "as of" it cannot prove for the whole subtree.
                // Unknown is not the identity for "oldest observation" — it is the
                // absorbing element.
                (0, _) | (_, 0) => 0,
                (mine, other) => mine.min(other),
            },
            status: self.status.max(other.status),
        }
    }

    /// Whether this value was checked against the filesystem during this session.
    pub const fn is_verified(self) -> bool {
        self.source.is_verified()
    }
}

/// Trust state for an index or queried subtree.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Freshness {
    /// Every path in scope has been reconciled successfully.
    Fresh,
    /// A reconciliation pass is currently checking this scope.
    Reconciling,
    /// A producer reported lost precision and reconciliation has not completed.
    Stale,
    /// Reconciliation encountered errors, so some state is unknown.
    Partial,
}

/// Current activity of one opened root.
///
/// Phase is deliberately independent of coverage and freshness. A stopped root may
/// still serve a useful partial image, and a watching root may temporarily be stale.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum LifecyclePhase {
    /// A cold walk is adding verified entries.
    Discovering,
    /// Explicit or gap-closing verification is in progress.
    Reconciling,
    /// The current retained image is available without a live observer.
    Ready,
    /// Native or polling observation is active.
    Watching,
    /// The owner will perform no more expanding work.
    Stopped,
    /// A terminal provider failure ended useful work.
    Failed,
}

/// Why an opened root cannot claim complete structural coverage.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CoverageReason {
    /// Initial discovery has not yet finished.
    Building,
    /// A configured resource budget refused additional admissible work.
    Budget,
    /// The owner was cancelled before the operation completed.
    Cancelled,
    /// Part of the configured scope could not be read.
    Inaccessible,
    /// A terminal provider failure prevented completion.
    Failed,
}

/// Structural coverage of one opened root.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Coverage {
    /// Every directory in scope has a complete child listing.
    Complete,
    /// Some in-scope absence remains unknowable for the stated reason.
    Partial(CoverageReason),
}

/// Maximum issue details retained by one index image.
pub const MAX_RETAINED_ISSUES: usize = 64;
/// Maximum UTF-8 bytes retained in one rendered issue message.
pub const MAX_ISSUE_MESSAGE_BYTES: usize = 512;
/// Maximum native encoded bytes retained for one issue path.
pub const MAX_ISSUE_PATH_BYTES: usize = 4_096;

enum_with_declared_variants! {
    /// Stable category for one non-fatal condition or terminal provider failure.
    ///
    /// Non-exhaustive, so a later cause is an additive change: a match outside this crate
    /// names the causes it acts on and handles the rest as a group, and labels any with
    /// [`Self::as_str`].
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
    #[non_exhaustive]
    pub enum IssueKind {
        /// The operating system refused access to a path.
        Permission,
        /// A path disappeared during verification.
        Disappeared,
        /// Filesystem metadata could not be interpreted.
        InvalidMetadata,
        /// A configured discovery resource bound refused work.
        ResourceBudget,
        /// The filesystem observer lost precision and required verified recovery.
        ObservationGap,
        /// The provider failed for another reason.
        ProviderFailure,
    }
}

impl IssueKind {
    /// Every cause, in declaration order: the labels the Python package's `IssueKind` is
    /// held to (`contract()["issue_kinds"]`), so a cause added here fails that check until
    /// Python decodes it, rather than failing a caller's read of a root that reports it.
    ///
    /// Built from the enum's own declaration, so a cause added there is listed here. A
    /// slice, so a later cause changes its length and not its type.
    pub const ALL: &'static [Self] = &Self::DECLARED;

    /// Stable label for wire adapters.
    ///
    /// Here rather than in each adapter, so a cause added later has its label where it is
    /// defined and every surface spells it the same way.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Disappeared => "disappeared",
            Self::InvalidMetadata => "invalid_metadata",
            Self::ResourceBudget => "resource_budget",
            Self::ObservationGap => "observation_gap",
            Self::ProviderFailure => "provider_failure",
        }
    }
}

/// Bounded diagnostic evidence retained with an index state.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct Issue {
    /// Machine-readable category.
    pub kind: IssueKind,
    /// Affected path when it fits the detail bound. Issues an opened root retains or
    /// returns name it relative to the root, the form its reads use; a message may still
    /// name the absolute path the operating system refused.
    pub path: Option<PathBuf>,
    /// Human-readable detail, truncated at a UTF-8 boundary when necessary.
    pub message: String,
    /// Operating-system error number when one was supplied.
    pub os_error: Option<i32>,
}

impl Issue {
    /// Convert one engine error without retaining unbounded rendered detail.
    pub fn from_error(error: &Error) -> Self {
        match error {
            Error::Io { path, source } => Self::from_io(path, source),
            other => Self {
                kind: IssueKind::ProviderFailure,
                path: None,
                message: bounded_issue_message(other.to_string()),
                os_error: None,
            },
        }
    }

    pub(crate) fn from_io(path: &Path, source: &std::io::Error) -> Self {
        Self {
            kind: match source.kind() {
                std::io::ErrorKind::PermissionDenied => IssueKind::Permission,
                std::io::ErrorKind::NotFound => IssueKind::Disappeared,
                std::io::ErrorKind::InvalidData | std::io::ErrorKind::InvalidInput => {
                    IssueKind::InvalidMetadata
                }
                _ => IssueKind::ProviderFailure,
            },
            path: bounded_issue_path(path),
            message: bounded_issue_message(format!("I/O error at {}: {source}", path.display())),
            os_error: source.raw_os_error(),
        }
    }

    /// Convert one error met while reading an opened root, naming its path relative to it.
    ///
    /// Scan errors carry the absolute path the operating system refused, and the message
    /// keeps it for whoever has to fix the permission. The `path` field is the root-relative
    /// form every other opened-root issue uses, so two issues about one directory agree and
    /// a consumer can match an issue to the path it reads.
    pub(crate) fn from_error_under(root: &Path, error: &Error) -> Self {
        let mut issue = Self::from_error(error);
        if let Error::Io { path, .. } = error {
            issue.relativize(root, path);
        }
        issue
    }

    /// [`Self::from_io`] for a path under an opened root, naming it relative to the root.
    pub(crate) fn from_io_under(root: &Path, path: &Path, source: &std::io::Error) -> Self {
        let mut issue = Self::from_io(path, source);
        issue.relativize(root, path);
        issue
    }

    fn relativize(&mut self, root: &Path, path: &Path) {
        if let Ok(relative) = path.strip_prefix(root) {
            self.path = bounded_issue_path(relative);
        }
    }

    /// Describe the first file refused by an opened-root resource budget.
    pub(crate) fn resource_budget(max_files: u64) -> Self {
        Self {
            kind: IssueKind::ResourceBudget,
            path: None,
            message: format!(
                "verified work refused an admissible file after retaining {max_files}"
            ),
            os_error: None,
        }
    }

    /// Describe observer loss without confusing it with consumer journal loss.
    pub(crate) fn observation_gap(path: &Path, reason: InvalidateReason) -> Self {
        Self {
            kind: IssueKind::ObservationGap,
            path: bounded_issue_path(path),
            message: bounded_issue_message(format!(
                "filesystem observation lost precision at {}: {reason:?}",
                path.display()
            )),
            os_error: None,
        }
    }

    /// Describe an operational provider failure when no structured OS error is available.
    pub(crate) fn provider_failure(path: Option<&Path>, message: String) -> Self {
        Self {
            kind: IssueKind::ProviderFailure,
            path: path.and_then(bounded_issue_path),
            message: bounded_issue_message(message),
            os_error: None,
        }
    }
}

fn bounded_issue_path(path: &Path) -> Option<PathBuf> {
    (path.as_os_str().as_encoded_bytes().len() <= MAX_ISSUE_PATH_BYTES).then(|| path.to_path_buf())
}

fn bounded_issue_message(mut message: String) -> String {
    if message.len() <= MAX_ISSUE_MESSAGE_BYTES {
        return message;
    }
    let mut end = MAX_ISSUE_MESSAGE_BYTES;
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message.truncate(end);
    message
}

/// Counts for the bounded issue details captured with a state.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct IssueSummary {
    /// Details retained and available to a coherent read.
    pub retained: u64,
    /// Additional details omitted after the bound was reached.
    pub omitted: u64,
}

/// Committed, bounded discovery counters.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct DiscoveryProgress {
    /// Regular files retained by cold discovery.
    pub files_retained: u64,
    /// Directories whose complete in-scope child listing was committed: by discovery, or
    /// by a later complete reconciliation that listed one the index did not yet hold as
    /// complete, such as a directory created afterwards or one discovery could not read.
    /// Each is one [`StateTransition::DirectoryComplete`].
    pub directories_complete: u64,
}

/// Durable live-observation status of an opened root, independent of
/// [`LifecyclePhase`], [`Coverage`], [`Freshness`], and the bounded retained [`Issue`]
/// ring.
///
/// A manual [`crate::OpenedIndex::refresh`] can make [`IndexState::freshness`]
/// [`Freshness::Fresh`] at an instant, and later issues can evict earlier entries from
/// the bounded diagnostics ring, without erasing that live observation is
/// [`Self::Unavailable`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[non_exhaustive]
pub enum ObservationState {
    /// The root was opened without live filesystem observation enabled.
    #[default]
    Disabled,
    /// Live observation was requested and is starting or completing handoff.
    Starting,
    /// Live filesystem observation is actively tracking mutations.
    Active,
    /// Live filesystem observation could not start or stopped after a recoverable backend
    /// failure. Retained data remains readable and manual refreshes continue to work.
    Unavailable {
        /// Stable category describing why live observation is unavailable.
        reason: IssueKind,
    },
}

/// Coherent public state captured at an index commit boundary.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct IndexState {
    /// Current activity of the opened root.
    pub phase: LifecyclePhase,
    /// Whether the retained tree covers all configured scope.
    pub coverage: Coverage,
    /// How current the retained facts are believed to be.
    pub freshness: Freshness,
    /// Weakest source represented by this first implementation.
    pub source: Source,
    /// Durable live-observation status, never cleared by manual refresh or issue eviction.
    pub observation: ObservationState,
    /// Stable counters advanced only by committed discovery and reconciliation work.
    pub progress: DiscoveryProgress,
    /// Bounded diagnostic evidence counts at this version.
    pub issues: IssueSummary,
}

/// Maximum native projections accepted by one coherent read.
pub const MAX_READ_PROJECTIONS: usize = 16;
/// Maximum relative paths accepted by one [`ReadProjection::LookupMany`] projection.
pub const MAX_LOOKUP_PATHS: usize = 1_024;
/// Maximum rows returned by one page projection.
pub const MAX_PAGE_ROWS: usize = 4_096;
/// Maximum deterministic work allowance accepted by one page projection.
pub const MAX_PAGE_WORK: u64 = 1_000_000;
/// Maximum report sections and reported omissions accepted in one opened read.
pub const MAX_REPORT_VIEWS: usize = 16;
/// Default cap for a selection count not backed by an exact maintained aggregate.
pub const DEFAULT_COUNT_CAP: u64 = 10_000;
/// Maximum caller-selected cap for an on-demand aggregate.
pub const MAX_COUNT_CAP: u64 = 1_000_000;
/// Maximum continuations one opened root retains at once.
///
/// Each page that stops early retains one record until it is resumed, which consumes it,
/// or evicted. Issuing a record past this bound evicts the oldest, and resuming an
/// evicted token refuses its projection with
/// [`ProjectionRefusal::ContinuationUnavailable`], so a caller holding more page chains
/// open at once than this loses the oldest.
pub const MAX_CONTINUATIONS: usize = 128;
/// Maximum retained payload for one handle-local continuation record.
///
/// Together with [`MAX_CONTINUATIONS`], this caps retained continuation payload at eight
/// MiB per opened root, excluding fixed map nodes and allocator bookkeeping.
pub const MAX_CONTINUATION_RECORD_BYTES: usize = 64 * 1_024;

/// Opaque identifier for resumable work retained by one opened root.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct ContinuationId {
    pub(crate) session: SessionId,
    pub(crate) ordinal: u64,
}

impl ContinuationId {
    /// Return the opaque parts a language or wire adapter must round-trip.
    pub const fn opaque_parts(self) -> (u64, u64) {
        (self.session.opaque(), self.ordinal)
    }

    /// Recover an opaque continuation previously returned by [`Self::opaque_parts`].
    ///
    /// Both zero values are reserved and never identify live continuation state.
    pub const fn from_opaque_parts(session: u64, ordinal: u64) -> Option<Self> {
        match SessionId::from_opaque(session) {
            Some(session) if ordinal != 0 => Some(Self { session, ordinal }),
            _ => None,
        }
    }
}

/// Output and work bounds for one resumable page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageRequest {
    /// Maximum variable rows to return, excluding the projection's fixed envelope.
    pub limit: usize,
    /// Retained-index rows the page may inspect, from 1 to [`MAX_PAGE_WORK`].
    ///
    /// The bound is inclusive, and reaching it is not a refusal. A projection stays
    /// complete until admissible work is actually refused, so one that needs exactly
    /// `max_work` rows returns its whole answer. A flat page that needs a row more stops
    /// short, with a continuation or a [`ProjectionResult::Limit`], and the same rule holds
    /// for [`ReadProjection::Aggregate`]'s and [`ReportRequest`]'s `max_work`.
    ///
    /// A tree page's allowance says where it stops, not how much it reads. It never stops
    /// before its first row, so every page makes progress; it counts the row it stops at;
    /// and it finishes a search for the next parent before checking. So its
    /// `work.rows_visited` can exceed `max_work`, and a tree that needed more than its
    /// allowance can still answer whole. What holds for every page is the direction a
    /// caller relies on: one that came back with no continuation omits nothing.
    pub max_work: u64,
}

/// A retained entry's canonical POSIX-relative name, in the form ordered pages use.
///
/// **This is not the filename.** It is a derived name, and it differs from the native one
/// whenever a component holds bytes that are not valid UTF-8, holds a literal `%`, or holds
/// a backslash (`%5C`). Never open, stat, or compare a filesystem path against one of
/// these directly: pass [`EntryPath::Portable`] back into fdu's APIs or decode through
/// [`Self::to_native_path`], and use [`EntryValue::path`] for direct filesystem identity.
/// The newtype exists so that mistake is a compile error rather than a convention, because
/// a bare `String` here reads exactly like a path and every test tree an author thinks to
/// write is pure UTF-8, so the substitution passes locally and fails on a real disk.
///
/// Every entry has one. A native path is not obliged to be UTF-8 — Unix filenames are
/// arbitrary non-NUL bytes, Windows filenames may hold unpaired surrogates — so three kinds
/// of byte are percent-escaped: those that do not decode, `%` itself (`%25`), and a
/// backslash (`%5C`). Escaping `%` is what makes the mapping injective. A file named
/// `caf%FF.txt` is valid UTF-8 and a file named `caf<0xFF>.txt` is not; escaping only the
/// undecodable byte would give both the same wire name, which is the aliasing bug of
/// lossy conversion in better clothes. Escaping a backslash as `%5C` keeps every portable
/// component separator-free on every platform.
///
/// Nothing else is touched. This produces a JSON string, not a URL, so spaces, `#`, `?`
/// and every non-ASCII scalar pass through: `café/naïve.txt` is unchanged.
///
/// Totality is why ordered pages and native roll-ups answer over one population, why a
/// directory whose name has a stray byte still lists its children, and why a complete
/// directory that does not hold a name can answer `absent` rather than `unknown`. The
/// partial version that preceded it needed an omission count, bounded escaped examples,
/// and a second completeness flag on [`TreePage`] to describe what it could not name; all
/// three are gone.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PortablePath(String);

impl PortablePath {
    /// Wrap an already-canonical portable string.
    pub(crate) fn new(path: String) -> Self {
        Self(path)
    }

    /// Parse and validate a canonical portable path string.
    ///
    /// Accepts `""` for the root directory and `/`-joined canonical components otherwise,
    /// rejecting raw backslashes, leading or trailing slashes, empty or `.`/`..` traversal
    /// segments, non-canonical or lowercase `%XX` escapes, and escapes that cannot name a
    /// valid native filename component on this platform.
    pub fn parse(input: &str) -> Result<Self> {
        crate::path_identity::parse_portable_path(input)
    }

    /// Decode this canonical portable path to its unique relative native [`PathBuf`].
    #[must_use]
    pub fn to_native_path(&self) -> PathBuf {
        crate::path_identity::decode_portable_path(self)
    }

    /// Derive the canonical portable form of a relative native [`Path`].
    #[must_use]
    pub fn from_native_path(path: &Path) -> Self {
        crate::path_identity::portable_path(path)
    }

    /// The canonical POSIX-relative form, for transport and ordering only.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consume the wrapper, yielding the canonical POSIX-relative form.
    pub fn into_string(self) -> String {
        self.0
    }

    /// Heap payload retained when a continuation record owns this path.
    ///
    /// Named to match `Filter::retained_heap_bytes`, because both feed one cap and a
    /// component that accounts for itself differently is how a bound silently stops
    /// holding.
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        self.0.capacity()
    }
}

/// One caller-supplied relative entry path: either a validated [`PortablePath`] or a
/// literal native [`PathBuf`].
///
/// Keeping the two explicit in the type system prevents a returned portable path such as
/// `a%25b.py` (for a file natively named `a%b.py`) from ever aliasing a distinct file
/// literally named `a%25b.py` on input, without guessing from `%` characters.
///
/// `EntryPath` intentionally does not implement `From<&str>` or `From<String>`, so callers
/// passing a string choose explicitly between [`Self::parse_portable`] and
/// [`Self::native`].
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
#[non_exhaustive]
pub enum EntryPath {
    /// A validated canonical portable path, as returned in [`EntryValue::portable_path`].
    Portable(PortablePath),
    /// A literal native path relative to the opened root (never percent-unescaped).
    Native(PathBuf),
}

impl EntryPath {
    /// Construct from a validated [`PortablePath`].
    pub const fn portable(path: PortablePath) -> Self {
        Self::Portable(path)
    }

    /// Parse and validate a canonical portable path string.
    pub fn parse_portable(input: &str) -> Result<Self> {
        Ok(Self::Portable(PortablePath::parse(input)?))
    }

    /// Construct from a literal native path without percent-unescaping.
    pub fn native(path: impl Into<PathBuf>) -> Self {
        Self::Native(path.into())
    }

    /// Validate that this relative path does not escape the root, without allocating for
    /// already-validated [`PortablePath`] inputs.
    pub(crate) fn validate_relative(&self) -> Result<()> {
        match self {
            Self::Portable(_) => Ok(()),
            Self::Native(path) => crate::scan::normalize_subtree(path).map(|_| ()),
        }
    }

    /// Resolve to a normalized relative native path inside the root.
    pub(crate) fn to_native_normalized(&self) -> Result<PathBuf> {
        match self {
            Self::Portable(portable) => Ok(portable.to_native_path()),
            Self::Native(path) => crate::scan::normalize_subtree(path),
        }
    }

    /// Resolve to a native path for [`crate::OpenedIndex::refresh`], preserving out-of-root
    /// native paths so refresh classifies them as [`RefreshRejection::OutsideRoot`].
    pub(crate) fn to_refresh_native(&self) -> PathBuf {
        match self {
            Self::Portable(portable) => portable.to_native_path(),
            Self::Native(path) => path.clone(),
        }
    }
}

impl From<PortablePath> for EntryPath {
    fn from(path: PortablePath) -> Self {
        Self::Portable(path)
    }
}

impl From<&PortablePath> for EntryPath {
    fn from(path: &PortablePath) -> Self {
        Self::Portable(path.clone())
    }
}

impl From<PathBuf> for EntryPath {
    fn from(path: PathBuf) -> Self {
        Self::Native(path)
    }
}

impl From<&PathBuf> for EntryPath {
    fn from(path: &PathBuf) -> Self {
        Self::Native(path.clone())
    }
}

impl From<&Path> for EntryPath {
    fn from(path: &Path) -> Self {
        Self::Native(path.to_path_buf())
    }
}

impl std::borrow::Borrow<str> for PortablePath {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for PortablePath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for PortablePath {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self> {
        Self::parse(input)
    }
}

impl std::fmt::Display for PortablePath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

// Transparent on purpose. These values appear in session goldens, where the reader is
// checking which path a page returned; a wrapper name repeated on every row would be
// noise in the one place the value has to stay legible.
impl std::fmt::Debug for PortablePath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, formatter)
    }
}

/// Opt-in `.gitignore` provenance for one entry: the 0-based path-component depth of the
/// first effectively ignored component, including the entry itself when matched directly.
///
/// Unrequested rows carry `Option::None`. When requested, this enum explicitly separates
/// unobserved or unverified control coverage ([`Self::Unknown`]), verified unignored
/// entries ([`Self::NotIgnored`]), and ignored entries ([`Self::Depth`]), where
/// `portable_path.split('/')[..=depth]` names the governing ignored component.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[non_exhaustive]
pub enum IgnoredFrom {
    /// Governing `.gitignore` rules were unobserved (`read_controls == false`) or a
    /// governing `.gitignore` file could not be read or was refused before any ignored
    /// ancestor was encountered.
    Unknown,
    /// Governing `.gitignore` rules were observed and verified, and no component is ignored.
    NotIgnored,
    /// First effectively ignored at 0-based component depth `d` (0 = direct child of root).
    Depth(u32),
}

/// One immutable retained entry returned by an opened-root read.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields; only the engine builds one.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct EntryValue {
    /// Native path relative to the opened root.
    pub path: PathBuf,
    /// Canonical POSIX-relative form. Every entry has one. See [`PortablePath`].
    pub portable_path: PortablePath,
    /// Retained filesystem kind.
    pub kind: EntryKind,
    /// Retained filesystem attributes.
    pub attrs: Attrs,
    /// Effective fixed-control classification.
    pub ignored: bool,
    /// Opt-in 0-based depth of the first effectively ignored path component; `None` when
    /// not requested.
    pub ignored_from: Option<IgnoredFrom>,
    /// Name- and registry-derived identity for a regular file.
    ///
    /// Projected at read time so detached indexes and the standalone CLI retain no
    /// duplicate strings or interactive-only classification payload.
    pub classification: Option<crate::classify::NameClassification>,
    /// Both constant-size maintained aggregate partitions for a directory.
    pub rollup: Option<crate::index::PartitionRollUpSummary>,
    /// Whether a directory's complete in-scope child set is known.
    pub children_complete: Option<bool>,
}

/// Three-valued knowledge for a path lookup.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Knowledge<T> {
    /// The requested value is retained.
    Present(T),
    /// Complete relevant coverage proves the path is absent.
    Absent,
    /// Current coverage cannot prove presence or absence.
    Unknown {
        /// Why the relevant scope is incomplete.
        reason: CoverageReason,
    },
}

/// What [`ReadProjection::Continue`] does when the opened index has committed a newer
/// version since the previous page.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[non_exhaustive]
pub enum ContinuePolicy {
    /// Refuse with [`Error::ContinuationStale`] whenever the index version moved.
    ///
    /// The default: every page of the chain came from one exact committed version.
    #[default]
    Fail,
    /// Resume from the stored ordering position at the current live version.
    ///
    /// Returned pages mark [`TreePage::mixed_versions`] / [`FlatPage::mixed_versions`]
    /// whenever the chain crossed a version boundary, and retain `first_version` beside
    /// `page_version` so live clients can follow `changes(after = first_version)` and
    /// reconcile without treating a mixed chain as an exact single-version snapshot.
    ///
    /// For [`ReadProjection::Tree`], directory-first partitioning means replacing directory
    /// `a` with file `a` after an earlier page emitted directory `a` can visit file `a` in
    /// the non-directory partition on a later page. Consumers should apply path-keyed
    /// replacement semantics (replacing any prior entry at that `portable_path` and
    /// evicting prior children when a directory becomes a non-directory). Progress is
    /// guaranteed under finite churn; unbounded insertions strictly ahead of the cursor
    /// can prevent termination.
    Resume,
}

/// One fdu-native projection requested under a coherent read boundary.
///
/// Non-exhaustive, so a later projection, such as a lookup of many paths, is an additive
/// change: a match outside this crate carries a wildcard arm, and every variant is still
/// built as written. [`Self::Lookup`], [`Self::LookupMany`], [`Self::RollUp`],
/// [`Self::Tree`], and [`Self::Continue`] are non-exhaustive too, so a field one gains
/// later, such as a tree page's row shape, is an additive change: code outside the engine
/// builds them with [`Self::lookup`], [`Self::lookup_many`], [`Self::rollup`],
/// [`Self::tree`], [`Self::continue_from`], and [`Self::continue_with_policy`], and
/// matches them with `..`. A later field is set through a new constructor that takes it:
/// outside this crate a built variant's field is reached only through a pattern
/// (`if let … = &mut`), never assigned by name.
#[derive(Clone, Debug)]
#[non_exhaustive]
#[allow(clippy::large_enum_variant)]
pub enum ReadProjection {
    /// Look up one relative path with three-valued, portable-safe absence.
    ///
    /// Built outside the engine with [`Self::lookup`] or [`Self::lookup_with_ignored_from`].
    #[non_exhaustive]
    Lookup {
        /// Validated portable or literal native path relative to the opened root.
        path: EntryPath,
        /// Whether to compute opt-in 0-based `ignored_from` provenance on the returned row.
        include_ignored_from: bool,
    },
    /// Look up up to [`MAX_LOOKUP_PATHS`] relative paths at one coherent version.
    ///
    /// Built outside the engine with [`Self::lookup_many`].
    #[non_exhaustive]
    LookupMany {
        /// Validated portable or literal native paths relative to the opened root.
        paths: Vec<EntryPath>,
        /// Compact or full retained row shape, including optional `ignored_from`.
        shape: RowShape,
    },
    /// Return both maintained aggregate partitions for one directory.
    ///
    /// Built outside the engine with [`Self::rollup`].
    #[non_exhaustive]
    RollUp {
        /// Validated portable or literal native directory path relative to the opened root.
        path: EntryPath,
    },
    /// Return one page of portable descendants, level by level to `depth`.
    ///
    /// Built outside the engine with [`Self::tree`] or [`Self::tree_with_ignored_from`].
    #[non_exhaustive]
    Tree {
        /// Validated portable or literal native directory path relative to the opened root.
        path: EntryPath,
        /// How many levels below `path` the page descends.
        ///
        /// `Limit(1)` is this directory's own children. Rows arrive in breadth-first
        /// level order, so a page cut short by `page` withholds depth rather than
        /// breadth: the caller can always tell how wide each level it received was.
        depth: crate::query::Bound,
        /// Whether entries in the fixed ignored partition are traversed.
        ///
        /// `false` prunes the excluded directory's whole subtree, contributing neither
        /// it nor any descendant, rather than filtering its row and descending anyway.
        include_ignored: bool,
        /// Whether to compute opt-in 0-based `ignored_from` provenance on returned rows.
        include_ignored_from: bool,
        /// Page output and work bounds.
        page: PageRequest,
    },
    /// Return one portable-path-ordered page under a unified compiled [`crate::query::Filter`].
    Flat {
        /// Admission-only filter compiled against the opened root's scope and type registry.
        filter: crate::query::Filter,
        /// Compact or full retained row shape.
        shape: RowShape,
        /// Page output and work bounds.
        page: PageRequest,
    },
    /// Count portable entries under one unified [`crate::query::Filter`], exactly or to an
    /// explicit cap.
    Aggregate {
        /// Admission-only filter compiled against the opened root's scope and type registry.
        filter: crate::query::Filter,
        /// Maximum matches counted before returning a lower bound.
        count_cap: u64,
        /// Maximum portable index rows inspected, inclusive: a count that needs exactly
        /// this many is exact, as [`PageRequest::max_work`] states.
        max_work: u64,
    },
    /// Evaluate the existing pure fdu query/report machinery at this read boundary.
    Report(ReportRequest),
    /// Resume a tree or flat page from handle-local retained traversal state.
    ///
    /// Built outside the engine with [`Self::continue_from`] or
    /// [`Self::continue_with_policy`].
    #[non_exhaustive]
    Continue {
        /// Opaque continuation returned by a prior page.
        continuation: ContinuationId,
        /// Bounds for this page; query identity remains in the handle.
        page: PageRequest,
        /// How to handle a version change since the prior page.
        on_moved: ContinuePolicy,
    },
    /// Return fixed-size owner, scope, and retained-issue diagnostics.
    Diagnostics,
}

impl ReadProjection {
    /// Look up one path relative to the opened root ([`Self::Lookup`]).
    pub fn lookup(path: impl Into<EntryPath>) -> Self {
        Self::Lookup { path: path.into(), include_ignored_from: false }
    }

    /// Look up one path relative to the opened root, including opt-in `ignored_from`
    /// provenance ([`Self::Lookup`]).
    pub fn lookup_with_ignored_from(path: impl Into<EntryPath>) -> Self {
        Self::Lookup { path: path.into(), include_ignored_from: true }
    }

    /// Look up up to [`MAX_LOOKUP_PATHS`] paths relative to the opened root at one coherent
    /// version ([`Self::LookupMany`]).
    pub fn lookup_many<I, P>(paths: I, shape: RowShape) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<EntryPath>,
    {
        Self::LookupMany { paths: paths.into_iter().map(Into::into).collect(), shape }
    }

    /// Return both maintained aggregate partitions for one directory ([`Self::RollUp`]).
    pub fn rollup(path: impl Into<EntryPath>) -> Self {
        Self::RollUp { path: path.into() }
    }

    /// One page of `path`'s descendants to `depth` levels, bounded by `page`, traversing
    /// the ignored partition only when `include_ignored` is set ([`Self::Tree`]).
    pub fn tree(
        path: impl Into<EntryPath>,
        depth: crate::query::Bound,
        include_ignored: bool,
        page: PageRequest,
    ) -> Self {
        Self::Tree { path: path.into(), depth, include_ignored, include_ignored_from: false, page }
    }

    /// [`Self::tree`], additionally computing opt-in `ignored_from` provenance on rows.
    pub fn tree_with_ignored_from(
        path: impl Into<EntryPath>,
        depth: crate::query::Bound,
        include_ignored: bool,
        page: PageRequest,
    ) -> Self {
        Self::Tree { path: path.into(), depth, include_ignored, include_ignored_from: true, page }
    }

    /// Resume the page chain `continuation` names, bounded by `page`, failing if the
    /// index version moved ([`Self::Continue`]).
    pub const fn continue_from(continuation: ContinuationId, page: PageRequest) -> Self {
        Self::Continue { continuation, page, on_moved: ContinuePolicy::Fail }
    }

    /// Resume the page chain `continuation` names, bounded by `page`, under `on_moved`
    /// ([`Self::Continue`]).
    pub const fn continue_with_policy(
        continuation: ContinuationId,
        page: PageRequest,
        on_moved: ContinuePolicy,
    ) -> Self {
        Self::Continue { continuation, page, on_moved }
    }
}

/// Fixed-size diagnostics captured with a coherent read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReadDiagnostics {
    /// Absolute filesystem root owned by this handle.
    pub root: PathBuf,
    /// Validated filesystem and semantic scope.
    pub scope: ScanScope,
    /// Live retained entries, including the root.
    pub entries: u64,
    /// Bounded typed issue details at this version.
    pub issues: Vec<Issue>,
    /// Which `.gitignore` files apply and which were refused, at this version. An opened
    /// root always observes control state.
    pub controls: crate::control::ControlObservation,
}

/// One structural page of a directory's descendants, to the requested depth.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields; only the engine builds one.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct TreePage {
    /// Directory whose descendants are listed.
    pub directory: EntryValue,
    /// Portable rows in breadth-first level order; each parent's children are
    /// directories-first in canonical byte order.
    pub rows: Vec<EntryValue>,
    /// Opaque continuation when another page exists.
    pub next: Option<ContinuationId>,
    /// Whether this directory's complete in-scope child set is known.
    pub complete: bool,
    /// Version at which page 1 of this chain was read.
    pub first_version: EngineVersion,
    /// Exact version at which this page was read.
    pub page_version: EngineVersion,
    /// Whether this page or any earlier page in the chain crossed a version boundary.
    pub mixed_versions: bool,
}

/// Retained fields copied into portable page rows.
///
/// Non-exhaustive, so a later shape is an additive change: a match outside this crate
/// carries a wildcard arm.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[non_exhaustive]
pub enum RowShape {
    /// Path, kind, attributes, and classification without directory roll-ups.
    #[default]
    Compact,
    /// Compact fields plus maintained directory roll-ups and completeness.
    Full,
    /// Compact fields plus opt-in 0-based `ignored_from` provenance.
    CompactWithIgnoredFrom,
    /// Full fields plus opt-in 0-based `ignored_from` provenance.
    FullWithIgnoredFrom,
}

impl RowShape {
    /// Whether this shape retains directory roll-ups and `children_complete`.
    pub const fn is_full(self) -> bool {
        matches!(self, Self::Full | Self::FullWithIgnoredFrom)
    }

    /// Whether this shape computes opt-in 0-based `ignored_from` provenance.
    pub const fn includes_ignored_from(self) -> bool {
        matches!(self, Self::CompactWithIgnoredFrom | Self::FullWithIgnoredFrom)
    }
}

/// One portable flat-entry page.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields; only the engine builds one.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct FlatPage {
    /// Rows in complete canonical POSIX-relative UTF-8 byte order.
    pub rows: Vec<EntryValue>,
    /// Opaque continuation when another matching row exists.
    pub next: Option<ContinuationId>,
    /// Version at which page 1 of this chain was read.
    pub first_version: EngineVersion,
    /// Exact version at which this page was read.
    pub page_version: EngineVersion,
    /// Whether this page or any earlier page in the chain crossed a version boundary.
    pub mixed_versions: bool,
}

/// Product count whose exactness is explicit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CountResult {
    /// Every matching row was counted.
    Exact(u64),
    /// Additional matches exist beyond this proven lower bound.
    AtLeast(u64),
}

/// The read half of a request at an opened root, plus one read's work bound.
///
/// The basis is the opened root's own and is never supplied here: a caller names what each
/// read asks -- the query and the instant it is asked at -- and [`crate::query::Request`]
/// composes the two for validation.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine builds
/// one with [`Self::new`] and sets any other public field it needs.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ReportRequest {
    /// Existing selection and view vocabulary shared by one-shot surfaces.
    pub query: crate::query::Query,
    /// The instant this read resolves against, which is also the report's `generated_at`.
    ///
    /// Caller-supplied, keeping the projection deterministic.
    pub now: std::time::SystemTime,
    /// Maximum retained-index and maintained-index rows read by the report, inclusive: a
    /// report that needs exactly this many is answered whole, as
    /// [`PageRequest::max_work`] states.
    pub max_work: u64,
}

impl ReportRequest {
    /// A report of `query` resolved against `now`, reading at most `max_work` rows.
    pub const fn new(
        query: crate::query::Query,
        now: std::time::SystemTime,
        max_work: u64,
    ) -> Self {
        Self { query, now, max_work }
    }
}

/// Projection whose deterministic work allowance was exhausted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum LimitedProjection {
    /// Structural tree page.
    Tree,
    /// Portable flat page.
    Flat,
    /// Existing query/report projection.
    Report,
    /// Selection count outside the maintained aggregate set.
    Aggregate,
}

/// Typed bounded-query result; no partial calculation is presented as exact.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct QueryLimit {
    /// Projection that exhausted its allowance.
    pub projection: LimitedProjection,
    /// Work allowance supplied by the caller.
    pub max_work: u64,
    /// Rows examined before stopping.
    pub rows_visited: u64,
}

/// Input to one coherent opened-root read.
#[derive(Clone, Debug, Default)]
pub struct ReadRequest {
    /// Projections to return, in this exact order.
    pub projections: Vec<ReadProjection>,
    /// Exact version required by a caller assembling a multi-read result.
    pub expected: Option<EngineVersion>,
}

/// Why one projection of a read refused, while every other projection still answered.
///
/// A read fails as a whole only when no projection in it can be trusted: the request's
/// shape is invalid, the root is closed, or the version it pinned is not the one the index
/// holds. A refusal is narrower. It depends on what one projection found at that version,
/// so the lookup of a path beside a tree page that refused the same path still answers,
/// and a caller never has to prove a path is a directory before it may batch the question.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ProjectionRefusal {
    /// A tree page or roll-up named a retained path that is not a directory.
    ///
    /// A lookup of the same path answers `Present`, so neither three-valued answer fits:
    /// `Absent` claims coverage proves the path missing, and `Unknown` claims coverage
    /// cannot tell, which for a retained path never resolves. It depends on index state:
    /// the same projection answers while the path is a directory and refuses once it has
    /// become a file, so a path taken from an earlier page can start refusing between
    /// reads.
    NotADirectory {
        /// The normalized path the projection named.
        path: PathBuf,
    },
    /// A page stopped with rows left, and the record that would resume it exceeds
    /// [`MAX_CONTINUATION_RECORD_BYTES`].
    ///
    /// The page is refused rather than returned without a way to continue, which would
    /// present a truncated page as a finished one. Only very long paths or a very large
    /// selection reach it. A refused continued page keeps its continuation, so the caller
    /// may retry it with a different page bound.
    ContinuationRecordLimit {
        /// Structural payload bytes the record would retain.
        attempted: usize,
        /// Maximum structural payload retained by one record.
        limit: usize,
    },
    /// A `Continue` named a continuation this root issued but no longer retains.
    ///
    /// An earlier page consumed it, or the root's bound on retained continuations evicted
    /// it to make room for newer pages. Both depend on what other pages did, not on the
    /// request, so a token that worked a moment ago costs only its own projection. Start
    /// the page again from its first request. A token from another opened root, or one
    /// this root never issued, still fails the whole read with
    /// [`Error::ContinuationUnavailable`].
    ContinuationUnavailable,
}

/// One projection result, in the same position as its request.
///
/// Non-exhaustive, so the result of a later projection is an additive change: a match
/// outside this crate carries a wildcard arm. A new result answers only a new
/// [`ReadProjection`], so a caller meets it only after asking for that projection.
// One result per projection, built once and matched once; boxing the report would change
// the payload of a public variant every caller matches on.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ProjectionResult {
    /// Three-valued retained-entry lookup.
    Lookup(Knowledge<EntryValue>),
    /// Three-valued batched retained-entry lookups in request path order.
    LookupMany(Vec<Knowledge<EntryValue>>),
    /// Three-valued directory roll-up lookup.
    RollUp(Knowledge<crate::index::PartitionRollUpSummary>),
    /// Three-valued structural tree page.
    Tree(Knowledge<TreePage>),
    /// Portable flat entry page.
    Flat(FlatPage),
    /// Exact maintained or explicitly capped portable selection count.
    Aggregate(CountResult),
    /// Existing fdu query report.
    Report(crate::query::Report),
    /// Fixed-size provider and lifecycle diagnostics.
    Diagnostics(ReadDiagnostics),
    /// A bounded projection stopped without returning a misleading partial answer.
    Limit(QueryLimit),
    /// This projection refused; the rest of the read answered.
    Refused(ProjectionRefusal),
}

/// One coherent opened-root response.
#[derive(Clone, Debug)]
pub struct ReadResponse {
    /// Exact live-session version observed by every returned field.
    pub version: EngineVersion,
    /// State captured at the same commit boundary as every projection.
    pub state: IndexState,
    /// Projection results in request order.
    pub results: Vec<ProjectionResult>,
    /// Deterministic work charged while assembling the response.
    pub work: Work,
    /// Cursor from which a consumer can later resume exact changes.
    pub change_cursor: EngineVersion,
}

/// What payload one [`crate::OpenedIndex::changes`] poll returns when commits arrived.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[non_exhaustive]
pub enum ChangeDetail {
    /// Return every included exact [`Commit`] plus their combined [`Impact`]
    /// ([`ChangeOutcome::Changes`]).
    #[default]
    Commits,
    /// Fold the included commits' [`Impact`] in place without cloning commit bodies
    /// ([`ChangeOutcome::ImpactOnly`]).
    Impact,
}

/// Input to one blocking opened-root journal poll.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine builds
/// one with [`Self::new`] and sets any other public field it needs.
///
/// A cancel is not a field. [`crate::OpenedIndex::changes_cancellable`] takes a
/// [`crate::ChangeCancel`], which is shared state, neither `Copy` nor `Eq`, so as a field
/// it would cost this request both derives and give one call two spellings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct ChangeRequest {
    /// Exact live version after which commits are requested.
    pub after: EngineVersion,
    /// Maximum time to wait when the journal has not advanced.
    pub timeout: std::time::Duration,
    /// Maximum commits to include in one poll, or unlimited when `None`.
    pub max_commits: Option<std::num::NonZeroU32>,
    /// Whether to return exact commits or only their folded [`Impact`].
    pub detail: ChangeDetail,
}

impl ChangeRequest {
    /// A poll for commits after `after`, waiting at most `timeout` for one.
    pub const fn new(after: EngineVersion, timeout: std::time::Duration) -> Self {
        Self { after, timeout, max_commits: None, detail: ChangeDetail::Commits }
    }

    /// Limit this poll to at most `max_commits` retained commits.
    #[must_use]
    pub const fn with_max_commits(mut self, max_commits: std::num::NonZeroU32) -> Self {
        self.max_commits = Some(max_commits);
        self
    }

    /// Choose whether this poll returns exact commits or only their folded [`Impact`].
    #[must_use]
    pub const fn with_detail(mut self, detail: ChangeDetail) -> Self {
        self.detail = detail;
        self
    }
}

/// Journal outcome at one coherent terminal version and state.
///
/// Non-exhaustive, and so is each variant with named fields, so a later outcome or field
/// is an additive change: a match outside this crate carries a wildcard arm and reads a
/// variant's fields with `..`; only the engine builds one.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ChangeOutcome {
    /// Every included exact commit after the requested version, oldest first.
    #[non_exhaustive]
    Changes {
        /// Exact engine commits; consumers invalidate and coherently reread projections.
        commits: Vec<Commit>,
        /// Bounded union of the commits' answer invalidations.
        impact: Impact,
    },
    /// Folded invalidation guidance across one or more commits after `after`, without
    /// cloning commit bodies (returned when [`ChangeRequest::detail`] is
    /// [`ChangeDetail::Impact`]).
    #[non_exhaustive]
    ImpactOnly {
        /// Exact version of the first commit folded into `impact`.
        first_version: EngineVersion,
        /// Exact version of the last commit folded into `impact` (equals
        /// [`ChangePoll::version`]).
        last_version: EngineVersion,
        /// Number of commits folded into `impact`.
        commit_count: u64,
        /// Bounded union of the included commits' answer invalidations.
        impact: Impact,
    },
    /// No newer commit arrived before the timeout, or before the poll's
    /// [`crate::ChangeCancel`] was cancelled.
    Idle,
    /// The requested version predates retained history and the consumer must reread.
    #[non_exhaustive]
    Reset {
        /// Complete invalidation guidance; lost paths are never presented as enumerable.
        impact: Impact,
    },
}

/// Result of one opened-root journal poll.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields; only the engine builds one.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct ChangePoll {
    /// Cursor to use for the next poll; equals [`Self::version`] for non-idle polls and
    /// is unchanged for [`ChangeOutcome::Idle`].
    pub cursor: EngineVersion,
    /// Exact version of the last commit included in this poll (or the current live
    /// version for [`ChangeOutcome::Idle`] and [`ChangeOutcome::Reset`]).
    pub version: EngineVersion,
    /// Current live head version of the index when this poll ran.
    ///
    /// When `version.sequence < head_version.sequence`, more retained commits are already
    /// queued behind this bounded cut.
    pub head_version: EngineVersion,
    /// Complete public state captured at [`Self::version`] (at the cut, never leaked from
    /// a later commit in [`Self::head_version`]).
    pub state: IndexState,
    /// Changes, impact-only summary, timeout, or consumer-history recovery.
    pub outcome: ChangeOutcome,
    /// Deterministic journal work performed while assembling the result.
    pub work: Work,
}

/// Why one requested refresh path was not verified.
///
/// Rejections are values rather than dropped inputs so a hint producer can distinguish
/// "verified and unchanged" from "not examined" without parsing an error message.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[non_exhaustive]
pub enum RefreshRejection {
    /// The path was absolute or traversed above the opened root.
    OutsideRoot,
    /// The path is deeper than the opened root's semantic depth boundary.
    BeyondDepth,
    /// A fixed admission rule excludes the path from retained truth.
    NotAdmitted,
    /// A symlink or filesystem boundary makes the requested ancestry unsafe to walk.
    UnsafeAncestry,
    /// Verifying the path could expand a resource-stopped retained set.
    ResourceBudget,
}

impl RefreshRejection {
    /// Stable label for wire adapters.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OutsideRoot => "outside_root",
            Self::BeyondDepth => "beyond_depth",
            Self::NotAdmitted => "not_admitted",
            Self::UnsafeAncestry => "unsafe_ancestry",
            Self::ResourceBudget => "resource_budget",
        }
    }
}

/// One refresh path that the engine declined, with its typed reason.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct RejectedRefreshPath {
    /// Path exactly as supplied by the caller.
    pub path: PathBuf,
    /// Rule that prevented verification.
    pub reason: RefreshRejection,
}

/// Result of one bounded, multi-path refresh.
///
/// Every commit created by this operation lies in the half-open journal interval
/// `(after, version]`. Concurrent producers may also commit within that interval, so
/// `impact` covers the complete interval rather than trying to identify a producer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RefreshResult {
    /// Coherent engine version immediately before refresh state was announced.
    pub after: EngineVersion,
    /// Coherent terminal engine version after every accepted scope was closed.
    pub version: EngineVersion,
    /// Complete public state at `version`.
    pub state: IndexState,
    /// Unique canonical paths accepted for verification, in stable path order.
    pub accepted: Vec<PathBuf>,
    /// Rejected request entries in caller order.
    pub rejected: Vec<RejectedRefreshPath>,
    /// Bounded union of every invalidation in `(after, version]`, or `all_dirty` when
    /// the journal floor advanced before the receipt was assembled.
    pub impact: Impact,
    /// Deterministic filesystem and commit work performed by this refresh.
    pub work: Work,
    /// Bounded operational issues encountered while verification continued.
    pub issues: Vec<Issue>,
    /// Additional issues omitted after the public detail bound.
    pub omitted_issues: u64,
}

impl Default for IndexState {
    fn default() -> Self {
        Self {
            phase: LifecyclePhase::Ready,
            coverage: Coverage::Complete,
            freshness: Freshness::Fresh,
            source: Source::Scanned,
            observation: ObservationState::Disabled,
            progress: DiscoveryProgress::default(),
            issues: IssueSummary::default(),
        }
    }
}

impl Freshness {
    pub(crate) const fn rank(self) -> u8 {
        match self {
            Self::Fresh => 0,
            Self::Reconciling => 1,
            Self::Stale => 2,
            Self::Partial => 3,
        }
    }
}

/// Why a producer had to escalate to [`Op::InvalidateSubtree`] instead of describing a
/// change precisely.
///
/// Each variant corresponds to a real, documented platform limitation rather than a
/// defensive catch-all, and the scan layer resolves every one of them the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum InvalidateReason {
    /// The kernel dropped events: inotify `Q_OVERFLOW`, `FSEvents` `MustScanSubDirs`, or a
    /// Windows `ReadDirectoryChangesW` buffer overrun. All three surface through notify
    /// as `Flag::Rescan`, and swallowing that flag silently corrupts any index built on
    /// events.
    WatchOverflow,
    /// A rename left entries no event describes. Renames arrive one side at a time
    /// (`FSEvents` reports each path with no mechanism to associate old and new), and
    /// each side is verified as its own path, so this is raised only where a side's own
    /// path does not settle it: a directory that arrived by rename is relisted, because
    /// no backend reports a moved tree's contents; a renamed name its parent does not
    /// list exactly (a case-only rename on an insensitive filesystem) reconciles the
    /// parent; and a rename of the root itself, or from a backend that may never name
    /// the new side (kqueue), reconciles the whole root.
    UnpairedRename,
    /// A directory was created and its watch registered a moment later; anything created
    /// inside that window produced no event at all. The observer also reports a directory
    /// it watches at last this way, which ends a [`Self::WatchRegistrationFailed`] gap at or
    /// below it.
    WatchSetupRace,
    /// The observer could not register a watch for a directory: the system's watch limit,
    /// or another backend failure. Nothing inside it produces an event, so reading it again
    /// verifies what it holds now and does not keep it current. Its observation gap
    /// therefore outlasts the reconciliation it requests, and its subtree stays `Stale`,
    /// until the observer reports it watched ([`Self::WatchSetupRace`] at or above it) or
    /// it is removed.
    WatchRegistrationFailed,
    /// A periodic reconciliation sweep, for backends that cannot signal drops at all
    /// (kqueue).
    PeriodicSweep,
    /// Stat verification failed without proving the path is gone. The known entry must
    /// remain until reconciliation can retry and report the underlying I/O error.
    VerificationFailed,
    /// A verified child arrived below ancestry the index has not verified. The child is
    /// withheld while reconciliation starts from the nearest known directory.
    UnknownAncestry,
    /// Repeated concurrent commits prevented a watch sample from reaching a stable
    /// arbitration boundary. The root is reconciled instead of doing filesystem I/O
    /// under the index lock or allowing an old sample to win.
    WatchContention,
    /// A control edit may admit or remove entries under a narrowed ignored population,
    /// including entries absent from the current index. Revisit its parent directory.
    ControlPopulationChanged,
    /// Requested by the caller.
    Requested,
}

/// A single change to one path.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Op {
    /// The entry appeared or changed. Always carries a fresh stat, never a bare event.
    Upsert {
        /// Path relative to the index root.
        path: PathBuf,
        /// Newly observed entry kind.
        kind: EntryKind,
        /// Newly observed metadata.
        attrs: Attrs,
    },
    /// The entry is gone. Implies removal of every descendant.
    Remove {
        /// Path relative to the index root.
        path: PathBuf,
    },
    /// Exact bytes read from a verified `.gitignore` control file.
    ///
    /// This is separate from the file entry upsert so admission may retain the signal
    /// without creating a visible row. Producers normally emit both while control files
    /// are visible and only this operation when later admission excludes the row.
    ControlUpsert {
        /// Control-file path relative to the index root.
        path: PathBuf,
        /// Complete source bytes, bounded by the receiving control table.
        source: Vec<u8>,
    },
    /// A previously observed `.gitignore` control file is absent.
    ControlRemove {
        /// Control-file path relative to the index root.
        path: PathBuf,
    },
    /// The producer could not describe the change precisely; the consumer must re-scan
    /// this subtree. The scan layer turns this back into precise ops, so escalation is
    /// closed-loop rather than a dead end.
    InvalidateSubtree {
        /// Relative root of the scope that must be reconciled.
        path: PathBuf,
        /// Why the producer could not report precise changes.
        reason: InvalidateReason,
    },
}

impl Op {
    /// The path this op applies to.
    pub fn path(&self) -> &Path {
        match self {
            Self::Upsert { path, .. }
            | Self::Remove { path }
            | Self::ControlUpsert { path, .. }
            | Self::ControlRemove { path }
            | Self::InvalidateSubtree { path, .. } => path,
        }
    }
}

/// The complete indexed state of one path at an observation boundary.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum PathState {
    /// The path was not indexed.
    Absent,
    /// The path was indexed with these observed fields.
    Present {
        /// Indexed entry kind.
        kind: EntryKind,
        /// Indexed metadata.
        attrs: Attrs,
    },
}

/// Generation- and revision-safe identity for one indexed entry.
///
/// The fields are intentionally opaque. Producers obtain identities through
/// [`crate::Index::expectation`] rather than manufacturing handles that could
/// accidentally alias a recycled arena slot or bypass ABA detection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) struct EntryIdentity {
    slot: u32,
    generation: u64,
    revision: u64,
    children_revision: u64,
    directory: bool,
}

impl EntryIdentity {
    pub(crate) const fn new(
        slot: u32,
        generation: u64,
        revision: u64,
        children_revision: u64,
        directory: bool,
    ) -> Self {
        Self { slot, generation, revision, children_revision, directory }
    }

    pub(crate) const fn same_target(self, other: Self, require_structure: bool) -> bool {
        self.slot == other.slot
            && self.generation == other.generation
            && self.revision == other.revision
            && (!require_structure || self.children_revision == other.children_revision)
    }

    pub(crate) const fn same_absence_guard(self, other: Self) -> bool {
        self.slot == other.slot
            && self.generation == other.generation
            && self.children_revision == other.children_revision
            && (other.directory || self.revision == other.revision)
    }
}

/// State and entry revisions captured at one observation boundary.
///
/// Present paths carry a generation-safe target identity and direct revision so a
/// change-away-and-back cannot masquerade as the original state. Absent paths carry the
/// nearest existing ancestor's structural revision, closing create/remove and parent
/// replacement races without making unrelated subtrees conflict.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct PathExpectation {
    /// Visible state captured at the observation boundary.
    pub state: PathState,
    entry: Option<EntryIdentity>,
    absence_guard: Option<EntryIdentity>,
}

impl PathExpectation {
    pub(crate) const fn new(
        state: PathState,
        entry: Option<EntryIdentity>,
        absence_guard: Option<EntryIdentity>,
    ) -> Self {
        Self { state, entry, absence_guard }
    }

    pub(crate) const fn entry(self) -> Option<EntryIdentity> {
        self.entry
    }

    pub(crate) const fn absence_guard(self) -> Option<EntryIdentity> {
        self.absence_guard
    }
}

/// The condition under which an observation may be committed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Expectation {
    /// Commit according to arrival order. Used by freshly verified watch observations
    /// and cold-scan bootstrap data.
    Any,
    /// Commit only if the target state and relevant structural revisions still match the
    /// producer baseline.
    State(PathExpectation),
}

/// One observed operation together with its arbitration precondition.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ObservationOp {
    /// Proposed path mutation.
    pub op: Op,
    /// Arbitration precondition for that mutation.
    pub expectation: Expectation,
}

impl ObservationOp {
    /// An operation whose fresh verification makes arrival order authoritative.
    pub const fn unconditional(op: Op) -> Self {
        Self { op, expectation: Expectation::Any }
    }

    /// An operation valid only while `expected` still matches the index.
    pub const fn if_state(op: Op, expected: PathExpectation) -> Self {
        Self { op, expectation: Expectation::State(expected) }
    }
}

/// A producer batch awaiting arbitration by the index.
///
/// Batching is not just an efficiency detail: producers coalesce per path within a batch
/// and stat once per batch rather than once per event.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Observation {
    /// Ordered operations in this producer batch.
    pub ops: Vec<ObservationOp>,
}

impl Observation {
    /// Build an unconditional batch from freshly verified operations.
    pub fn new(ops: Vec<Op>) -> Self {
        Self { ops: ops.into_iter().map(ObservationOp::unconditional).collect() }
    }

    /// Build a batch whose operations already carry explicit expectations.
    pub const fn from_ops(ops: Vec<ObservationOp>) -> Self {
        Self { ops }
    }

    #[inline]
    /// Whether the batch contains no operations.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    #[inline]
    /// Number of operations in the batch.
    pub fn len(&self) -> usize {
        self.ops.len()
    }
}

/// One exact fact mutation performed by the index.
///
/// These are deliberately more specific than [`Op`]. An observation says what a
/// producer requested; an effective change says what the index actually did. One
/// upsert may, for example, replace a subtree and insert a differently typed entry.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EffectiveChange {
    /// A previously absent entry was inserted.
    Inserted {
        /// Relative path of the inserted entry.
        path: PathBuf,
        /// Filesystem kind retained for the entry.
        kind: EntryKind,
        /// Metadata retained for the entry.
        attrs: Attrs,
    },
    /// An existing entry retained its kind and changed metadata.
    Updated {
        /// Relative path of the updated entry.
        path: PathBuf,
        /// Filesystem kind retained for the entry.
        kind: EntryKind,
        /// Metadata before the commit.
        previous: Attrs,
        /// Metadata after the commit.
        current: Attrs,
    },
    /// One entry was removed. Removing a subtree records one change per entry.
    Removed {
        /// Relative path of the removed entry.
        path: PathBuf,
        /// Filesystem kind the entry had before removal.
        kind: EntryKind,
        /// Metadata the entry had before removal.
        attrs: Attrs,
    },
    /// Exact control source identity changed.
    ControlUpdated {
        /// Relative `.gitignore` path.
        path: PathBuf,
        /// Previous source identity, or absence.
        previous: Option<crate::control::ControlIdentity>,
        /// Current source identity, or absence.
        current: Option<crate::control::ControlIdentity>,
    },
    /// A control file was refused, or its refusal lifted, so ignore classification's
    /// coverage changed.
    ///
    /// A refusal replacing a retained source arrives with the [`Self::ControlUpdated`]
    /// that drops the source; a refusal of a file no rule came from arrives alone.
    ControlRefusalUpdated {
        /// Relative `.gitignore` path.
        path: PathBuf,
        /// Why the file was refused before the commit, or absence.
        previous: Option<crate::control::ControlRefusalReason>,
        /// Why the file is refused after the commit, or absence.
        current: Option<crate::control::ControlRefusalReason>,
    },
    /// One retained entry moved between the fixed ignored and unignored partitions.
    Reclassified {
        /// Relative retained-entry path.
        path: PathBuf,
        /// Effective ignore classification before the commit.
        previous_ignored: bool,
        /// Effective ignore classification after the commit.
        current_ignored: bool,
    },
    /// A producer reported uncertainty that requires verified reconciliation.
    Invalidated {
        /// Relative root of the invalidated subtree.
        path: PathBuf,
        /// Why precise facts were unavailable.
        reason: InvalidateReason,
    },
}

impl EffectiveChange {
    /// Relative path affected by this change.
    pub fn path(&self) -> &Path {
        match self {
            Self::Inserted { path, .. }
            | Self::Updated { path, .. }
            | Self::Removed { path, .. }
            | Self::ControlUpdated { path, .. }
            | Self::ControlRefusalUpdated { path, .. }
            | Self::Reclassified { path, .. }
            | Self::Invalidated { path, .. } => path,
        }
    }
}

/// A stable fdu-native answer domain that one commit may have made stale.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum ImpactDomain {
    /// Entry presence, kind, parentage, or child membership.
    Topology,
    /// Filesystem metadata on retained entries.
    Metadata,
    /// Type or ignore classification.
    Classification,
    /// Maintained directory and whole-tree aggregates.
    Aggregates,
    /// Derived content records or aggregates.
    Content,
    /// Trust, coverage, or lifecycle state.
    State,
}

/// Maximum prefix tombstones retained in [`Impact::removed_subtrees`] before escalating
/// to [`Impact::all_dirty`].
///
/// Subtree removals are collapsed to their highest removed root before checking this
/// bound, so deleting a 500-file directory counts as one root entry rather than 500.
pub const MAX_REMOVED_SUBTREES: usize = 256;
/// Maximum exact modified/inserted/reclassified paths retained in
/// [`Impact::changed_paths`] before escalating to [`Impact::all_dirty`].
pub const MAX_CHANGED_PATHS: usize = 256;
/// Maximum aggregate-only ancestor directories retained in [`Impact::ancestor_paths`]
/// before escalating to [`Impact::all_dirty`].
pub const MAX_ANCESTOR_PATHS: usize = 256;

// Compile-time proof that the maximum non-`all_dirty` reread set fits in one `LookupMany`
// projection (`A10`), preventing a bounded impact from ever forcing multi-version splits.
const _: () = assert!(
    MAX_REMOVED_SUBTREES + MAX_CHANGED_PATHS + MAX_ANCESTOR_PATHS <= MAX_LOOKUP_PATHS,
    "structured Impact bounds must fit inside MAX_LOOKUP_PATHS"
);

/// Bounded invalidation guidance derived from exact effective changes.
///
/// Consumers following live deltas apply [`Self::removed_subtrees`] as prefix tombstones
/// **before** rereading and upserting [`Self::changed_paths`] and refreshing roll-ups for
/// [`Self::ancestor_paths`]. That order ensures remove-and-recreate within one commit or
/// merged poll evicts stale descendants before inserting surviving entries.
///
/// Non-exhaustive, so a later field is an additive change: code outside the engine reads
/// its fields, and builds one only from [`Default`], then by field, as a test oracle does.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct Impact {
    /// Answer domains that may have changed, in stable enum order without duplicates.
    pub domains: Vec<ImpactDomain>,
    /// Ordered prefix tombstones naming removed or moved-away roots, collapsed before
    /// checking [`MAX_REMOVED_SUBTREES`]. Apply before [`Self::changed_paths`].
    pub removed_subtrees: Vec<PortablePath>,
    /// Exact inserted, modified, reclassified, or kind-changed entries, bounded by
    /// [`MAX_CHANGED_PATHS`].
    ///
    /// When a lookup returns a non-file entry for a path listed here, file-catalog
    /// consumers must evict any prior file record at that path unconditionally.
    pub changed_paths: Vec<PortablePath>,
    /// Ancestor directories whose aggregates or completeness changed without an exact
    /// leaf edit of their own, bounded by [`MAX_ANCESTOR_PATHS`].
    pub ancestor_paths: Vec<PortablePath>,
    /// Whether any path category exceeded its bound or history required full
    /// invalidation. When `true`, all three path lists are empty while [`Self::domains`]
    /// retains every affected domain.
    pub all_dirty: bool,
}

impl Impact {
    /// Complete invalidation guidance across every answer domain (used on journal reset).
    pub(crate) fn full_reset() -> Self {
        Self {
            domains: vec![
                ImpactDomain::Topology,
                ImpactDomain::Metadata,
                ImpactDomain::Classification,
                ImpactDomain::Aggregates,
                ImpactDomain::Content,
                ImpactDomain::State,
            ],
            removed_subtrees: Vec::new(),
            changed_paths: Vec::new(),
            ancestor_paths: Vec::new(),
            all_dirty: true,
        }
    }

    /// Fold a chronologically later [`Impact`] into `self`, preserving prefix-tombstone
    /// ordering, collapsing overlapping `removed_subtrees` before checking overflow,
    /// pruning prior `changed_paths` and `ancestor_paths` superseded by later removals,
    /// and preserving affected [`Self::domains`] even on overflow.
    pub fn merge(&mut self, other: &Self) {
        if self.all_dirty || other.all_dirty {
            let mut mask = impact_domains_mask(&self.domains);
            mask |= impact_domains_mask(&other.domains);
            self.domains = impact_domains_from_mask(mask);
            self.escalate_all_dirty();
            return;
        }
        let mut accumulator = ImpactAccumulator::from_impact(std::mem::take(self));
        accumulator.fold(other);
        *self = accumulator.finish();
    }

    /// Whether `path` equals `prefix` or lies strictly beneath `prefix` in canonical
    /// portable path order (`""` covers every path; `"src"` covers `"src"` and `"src/a"`,
    /// never `"src-old"`).
    pub fn is_subtree_prefix(prefix: &PortablePath, path: &PortablePath) -> bool {
        let p = prefix.as_str();
        let target = path.as_str();
        if p.is_empty() {
            return true;
        }
        target == p
            || (target.len() > p.len()
                && target.starts_with(p)
                && target.as_bytes()[p.len()] == b'/')
    }

    fn escalate_all_dirty(&mut self) {
        self.all_dirty = true;
        self.removed_subtrees.clear();
        self.changed_paths.clear();
        self.ancestor_paths.clear();
    }
}

pub(crate) const fn impact_domain_bit(domain: ImpactDomain) -> u8 {
    match domain {
        ImpactDomain::Topology => 1 << 0,
        ImpactDomain::Metadata => 1 << 1,
        ImpactDomain::Classification => 1 << 2,
        ImpactDomain::Aggregates => 1 << 3,
        ImpactDomain::Content => 1 << 4,
        ImpactDomain::State => 1 << 5,
    }
}

pub(crate) fn impact_domains_mask(domains: &[ImpactDomain]) -> u8 {
    let mut mask = 0_u8;
    for &domain in domains {
        mask |= impact_domain_bit(domain);
    }
    mask
}

pub(crate) fn impact_domains_from_mask(mask: u8) -> Vec<ImpactDomain> {
    let mut out = Vec::with_capacity(mask.count_ones() as usize);
    for domain in [
        ImpactDomain::Topology,
        ImpactDomain::Metadata,
        ImpactDomain::Classification,
        ImpactDomain::Aggregates,
        ImpactDomain::Content,
        ImpactDomain::State,
    ] {
        if mask & impact_domain_bit(domain) != 0 {
            out.push(domain);
        }
    }
    out
}

/// Single-pass impact folder that keeps persistent `BTreeSet`s and a `u8` domain bitmask
/// across an entire journal range, avoiding per-commit `Vec` <-> `BTreeSet` rebuilds.
#[derive(Default)]
pub(crate) struct ImpactAccumulator {
    domains: u8,
    removed: std::collections::BTreeSet<PortablePath>,
    changed: std::collections::BTreeSet<PortablePath>,
    ancestors: std::collections::BTreeSet<PortablePath>,
    all_dirty: bool,
}

impl ImpactAccumulator {
    fn from_impact(impact: Impact) -> Self {
        let domains = impact_domains_mask(&impact.domains);
        if impact.all_dirty {
            return Self { domains, all_dirty: true, ..Self::default() };
        }
        Self {
            domains,
            removed: impact.removed_subtrees.into_iter().collect(),
            changed: impact.changed_paths.into_iter().collect(),
            ancestors: impact.ancestor_paths.into_iter().collect(),
            all_dirty: false,
        }
    }

    pub(crate) fn fold(&mut self, other: &Impact) {
        self.domains |= impact_domains_mask(&other.domains);
        if self.all_dirty || other.all_dirty {
            self.escalate_all_dirty();
            return;
        }

        // 1. Apply later prefix tombstones first: collapse all of `other.removed_subtrees`
        //    into `self.removed` before checking `MAX_REMOVED_SUBTREES` so a later parent
        //    tombstone collapses earlier children before overflow (`A4`), and prune any
        //    earlier `changed` or `ancestors` entries wiped out by the later removal.
        for subtree in &other.removed_subtrees {
            let _ = insert_collapsed_removed_subtree(&mut self.removed, subtree);
            prune_covered_by_prefix(&mut self.changed, subtree);
            prune_covered_by_prefix(&mut self.ancestors, subtree);
        }
        if self.removed.len() > MAX_REMOVED_SUBTREES {
            self.escalate_all_dirty();
            return;
        }

        // 2. Apply later exact changes. Do not clear `removed`: an earlier or same-commit
        //    tombstone must still run before the consumer upserts the recreated path.
        for path in &other.changed_paths {
            self.ancestors.remove(path);
            if !self.changed.contains(path) {
                self.changed.insert(path.clone());
                if self.changed.len() > MAX_CHANGED_PATHS {
                    self.escalate_all_dirty();
                    return;
                }
            }
        }

        // 3. Apply later aggregate-only ancestors not already covered by exact changes or
        //    still dead beneath a prefix tombstone (a recreated directory is always listed
        //    in `changed`).
        for path in &other.ancestor_paths {
            if !self.changed.contains(path)
                && !self.ancestors.contains(path)
                && !is_covered_by_removed(&self.removed, path.as_str())
            {
                self.ancestors.insert(path.clone());
                if self.ancestors.len() > MAX_ANCESTOR_PATHS {
                    self.escalate_all_dirty();
                    return;
                }
            }
        }
    }

    pub(crate) fn finish(self) -> Impact {
        if self.all_dirty {
            Impact {
                domains: impact_domains_from_mask(self.domains),
                removed_subtrees: Vec::new(),
                changed_paths: Vec::new(),
                ancestor_paths: Vec::new(),
                all_dirty: true,
            }
        } else {
            Impact {
                domains: impact_domains_from_mask(self.domains),
                removed_subtrees: self.removed.into_iter().collect(),
                changed_paths: self.changed.into_iter().collect(),
                ancestor_paths: self.ancestors.into_iter().collect(),
                all_dirty: false,
            }
        }
    }

    fn escalate_all_dirty(&mut self) {
        self.all_dirty = true;
        self.removed.clear();
        self.changed.clear();
        self.ancestors.clear();
    }
}

fn prefix_range_bounds(text: &str) -> (String, String) {
    let mut lower = String::with_capacity(text.len() + 1);
    lower.push_str(text);
    lower.push('/');
    let mut upper = String::with_capacity(text.len() + 1);
    upper.push_str(text);
    upper.push('0');
    (lower, upper)
}

/// Insert `candidate` into a prefix-collapsed set of removed subtree roots.
///
/// Returns `false` without allocating when an existing entry already covers `candidate`.
/// Otherwise removes any stricter descendants already in `removed`, inserts `candidate`,
/// and returns `true`.
pub(crate) fn insert_collapsed_removed_subtree(
    removed: &mut std::collections::BTreeSet<PortablePath>,
    candidate: &PortablePath,
) -> bool {
    let text = candidate.as_str();
    if removed.contains("") {
        return false;
    }
    if text.is_empty() {
        removed.clear();
        removed.insert(PortablePath::new(String::new()));
        return true;
    }
    // Check every ancestor prefix (and exact match) without allocating.
    if !removed.is_empty() {
        let mut end = 0;
        for segment in text.split('/') {
            if end > 0 {
                end += 1;
            }
            end += segment.len();
            if removed.contains(&text[..end]) {
                return false;
            }
        }
        // Remove any existing stricter descendants strictly inside `[text/, text0)`.
        let (lower, upper) = prefix_range_bounds(text);
        let covered: Vec<PortablePath> = removed
            .range::<str, _>((
                std::ops::Bound::Included(lower.as_str()),
                std::ops::Bound::Excluded(upper.as_str()),
            ))
            .cloned()
            .collect();
        for descendant in covered {
            removed.remove(&descendant);
        }
    }
    removed.insert(candidate.clone());
    true
}

/// Whether `candidate` equals or lies beneath any prefix in `removed`.
pub(crate) fn is_covered_by_removed(
    removed: &std::collections::BTreeSet<PortablePath>,
    candidate: &str,
) -> bool {
    if removed.is_empty() {
        return false;
    }
    if removed.contains("") {
        return true;
    }
    if candidate.is_empty() {
        return false;
    }
    let mut end = 0;
    for segment in candidate.split('/') {
        if end > 0 {
            end += 1;
        }
        end += segment.len();
        if removed.contains(&candidate[..end]) {
            return true;
        }
    }
    false
}

/// Remove `prefix` and every stricter descendant of `prefix` from `set`.
pub(crate) fn prune_covered_by_prefix(
    set: &mut std::collections::BTreeSet<PortablePath>,
    prefix: &PortablePath,
) {
    if set.is_empty() {
        return;
    }
    let text = prefix.as_str();
    if text.is_empty() {
        set.clear();
        return;
    }
    set.remove(text);
    if set.is_empty() {
        return;
    }
    let (lower, upper) = prefix_range_bounds(text);
    let covered: Vec<PortablePath> = set
        .range::<str, _>((
            std::ops::Bound::Included(lower.as_str()),
            std::ops::Bound::Excluded(upper.as_str()),
        ))
        .cloned()
        .collect();
    for descendant in covered {
        set.remove(&descendant);
    }
}

/// One observable transition that did not change a retained filesystem entry.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StateTransition {
    /// The trust state visible for a subtree changed.
    Freshness {
        /// Relative root of the affected subtree.
        path: PathBuf,
        /// State before the commit.
        previous: Freshness,
        /// State after the commit.
        current: Freshness,
    },
    /// A completed reconciliation verified every retained path beneath this root.
    Verified {
        /// Relative root covered by the reconciliation.
        path: PathBuf,
    },
    /// One directory's complete in-scope child listing became known.
    DirectoryComplete {
        /// Relative directory whose child set is now authoritative.
        path: PathBuf,
    },
    /// Previously known child-listing completeness was withdrawn after failed verification.
    DirectoryIncomplete {
        /// Relative directory whose child set is no longer authoritative.
        path: PathBuf,
    },
    /// The coherent opened-root state changed.
    IndexState {
        /// State before this commit.
        previous: IndexState,
        /// State after this commit.
        current: IndexState,
    },
}

impl StateTransition {
    /// Relative path affected by this transition.
    pub fn path(&self) -> &Path {
        match self {
            Self::Freshness { path, .. }
            | Self::Verified { path }
            | Self::DirectoryComplete { path }
            | Self::DirectoryIncomplete { path } => path,
            Self::IndexState { .. } => Path::new(""),
        }
    }
}

/// Bounded work performed while committing producer input or serving engine reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Work {
    /// Producer operations considered.
    pub observations: u64,
    /// Accepted operations whose complete observed state already matched.
    pub unchanged: u64,
    /// Conditional observations rejected at the commit boundary.
    pub stale: u64,
    /// File observations refused at the commit boundary by a resource budget.
    pub resource_refused: u64,
    /// Retained index rows examined by a read projection.
    pub rows_visited: u64,
    /// Rows copied into read projection results.
    pub rows_returned: u64,
    /// Lookups against commit-maintained projection indexes.
    pub maintained_index_work: u64,
    /// Retained journal commits examined by a change poll.
    pub commits_visited: u64,
    /// Exact journal commits copied into a change result.
    pub commits_returned: u64,
    /// Filesystem directories successfully enumerated by verified work.
    pub directories_read: u64,
    /// Filesystem entries whose metadata was examined by verified work.
    pub entries_visited: u64,
    /// Regular files whose metadata was examined by verified work.
    pub files_visited: u64,
    /// Apparent bytes represented by regular files examined by verified work.
    pub bytes_visited: u64,
}

/// Bytes [`Commit::retained_cost`] charges for a commit's own frame in the journal.
const RETAINED_COMMIT_BYTES: usize = 256;
/// Bytes [`Commit::retained_cost`] charges for each retained change, transition, or dirty
/// path, before the bytes of the path it names.
const RETAINED_ITEM_BYTES: usize = 128;
/// Smallest journal budget, in bytes, an opened root accepts.
///
/// The floor refuses a count passed where bytes are expected. Until the budget was stated
/// in bytes it counted retained items, and its default was this same number, so a caller
/// still thinking in counts passes at most that: every smaller count is refused, and the
/// old default itself, read as bytes, is a working budget.
///
/// It also guarantees history worth polling, as [`Commit::retained_cost`] charges it. The
/// cheapest commit a tree produces, one change to a one-byte name at the root, costs the
/// frame, three items (the change, the root it dirties, and its own path), and two path
/// bytes: 642 bytes. The floor holds about a hundred of those, or one commit of some two
/// hundred changes to short names in one directory. A budget that held only a few would
/// answer [`ChangeOutcome::Reset`] to a consumer barely behind, for a cause it cannot see.
pub const MIN_JOURNAL_CAPACITY_BYTES: usize = 64 * 1024;

/// One atomic, exact index transition.
///
/// Detached indexes use the process-local [`Clock`] as their version sequence. The
/// opened-root layer later binds that sequence to its own lifetime identity without
/// putting live-session identity into clonable detached state.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Commit {
    /// Logical commit clock minted for the complete transition.
    pub clock: Clock,
    /// Exact retained fact mutations in application order.
    pub changes: Vec<EffectiveChange>,
    /// Bounded answer invalidation derived from `changes` and `state`.
    pub impact: Impact,
    /// Observable non-entry transitions committed at the same boundary.
    pub state: Vec<StateTransition>,
    /// Work performed to reach this commit.
    pub work: Work,
}

impl Commit {
    /// Whether this value carries no effective fact or state transition.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.state.is_empty()
    }

    /// Approximate bytes this commit retains in the bounded journal.
    ///
    /// The estimate is a fixed allowance for the commit's own frame plus, for every
    /// change, transition, and dirty path, a fixed allowance for the item and the bytes of
    /// the path it names. Paths are the part that varies, so charging their bytes makes
    /// [`crate::DEFAULT_JOURNAL_CAPACITY_BYTES`] mean what it says whatever the tree's paths
    /// look like; a charge per item would let long paths hold many times the budget, and
    /// every change poll clones what the journal holds. The allowances are fixed rather
    /// than measured with `size_of` so the budget means the same on every target: the
    /// retained types differ in size by platform, and a recorded journal work count would
    /// otherwise differ with them.
    pub fn retained_cost(&self) -> usize {
        let impact_paths = self
            .impact
            .removed_subtrees
            .iter()
            .chain(self.impact.changed_paths.iter())
            .chain(self.impact.ancestor_paths.iter());
        let paths = self
            .changes
            .iter()
            .map(|change| change.path().as_os_str().len())
            .chain(self.state.iter().map(|transition| transition.path().as_os_str().len()))
            .chain(impact_paths.map(|path| path.as_str().len()))
            .sum::<usize>();
        let items = self.changes.len()
            + self.state.len()
            + self.impact.removed_subtrees.len()
            + self.impact.changed_paths.len()
            + self.impact.ancestor_paths.len();
        RETAINED_COMMIT_BYTES + items * RETAINED_ITEM_BYTES + paths
    }
}

/// Errors the engine can report.
///
/// Non-exhaustive, so a later error, such as a new request bound's refusal, is an additive
/// change: a match outside this crate carries a wildcard arm. A surface that maps errors to
/// classes of its own asks the engine's classification first, [`Self::is_request_bound`],
/// so a later bound reaches the class every bound has rather than the wildcard's.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A filesystem operation failed at a specific path.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path whose operation failed.
        path: PathBuf,
        #[source]
        /// Underlying operating-system error.
        source: std::io::Error,
    },

    /// An observation or subtree path was not relative to the index root.
    #[error("path escapes the index root: {0}")]
    PathEscapesRoot(PathBuf),

    /// A caller-supplied portable path string was not canonical or safe.
    #[error("invalid portable path {input:?}: {reason}")]
    InvalidPortablePath {
        /// Rejected input string.
        input: String,
        /// Exact validation rule that failed.
        reason: &'static str,
    },

    /// A live upsert named a child below ancestry the index has not verified.
    #[error("upsert {path:?} has unknown ancestry; reconcile from {reconcile_from:?}")]
    UnknownAncestry {
        /// Child whose parent chain is not known.
        path: PathBuf,
        /// Nearest known directory from which a producer can reconcile safely.
        reconcile_from: PathBuf,
    },

    /// A control observation did not name the fixed control filename.
    #[error("invalid control-file path: {0:?}")]
    InvalidControlPath(PathBuf),

    /// Snapshot persistence failed after a usable snapshot had been selected.
    #[error("snapshot is not usable: {0}")]
    Snapshot(String),

    /// A scan or watch setting has no supported safe semantics.
    ///
    /// Raised only where no request was built: a bound root, a raw scan, a watch
    /// configuration, a scanner batch. A scope axis a request names is refused by
    /// [`Request::validate`](crate::query::Request::validate) as
    /// [`RequestError::ScopeUnsupported`](crate::query::RequestError::ScopeUnsupported)
    /// before any stored state is read, so a surface renders it in its own words and
    /// classifies it as the refused request it is. Both print the same sentence, because
    /// both ask [`ScopeAxis::reason`](crate::query::ScopeAxis::reason) for it.
    #[error("unsupported scan configuration: {0}")]
    UnsupportedScanConfig(&'static str),

    /// An index or report built without observing `.gitignore` control state was asked
    /// about it, was asked to select entries by it, or was handed control input.
    ///
    /// Such a scan read no control file and classified no entry, so answering "not
    /// ignored" for every entry, handing back an empty control table, or selecting every
    /// entry or none by ignored state would state a fact nobody observed. Nor does an index
    /// accept a `ControlUpsert` or `ControlRemove` ([`Op`]): its scope says no rule was
    /// read, and a table installed anyway would contradict it, in the index and in every
    /// snapshot saved from it. Scanning with [`ScanConfig::read_controls`](crate::ScanConfig)
    /// on, as it is by default, makes the answers exact.
    #[error(
        "this scan did not observe .gitignore control state, so it neither says nor selects \
         what is ignored and accepts no control input; scan with read_controls to observe it"
    )]
    ControlStateNotObserved,

    /// An index's control table enforces other limits than the ones its scan scope was
    /// taken under.
    ///
    /// The scope's ignore-rules identity names the limits that decide which `.gitignore`
    /// rules apply, so a table refusing under other limits would contradict it, in the index
    /// and in every snapshot saved from it. [`Index::new_with_scope`](crate::Index) applies
    /// the default limits whatever its scope claims;
    /// [`Index::new_with_config`](crate::Index::new_with_config) builds a table and a scope
    /// from one configuration, so they agree.
    #[error(
        "this index's .gitignore limits ({limits}) are not the ones its scan scope was taken \
         under; build it with Index::new_with_config from the ScanConfig that made its scope"
    )]
    ControlLimitsOutsideScope {
        /// The limits the index's control table enforces.
        limits: crate::control::ControlLimits,
    },

    /// An opened root's journal budget is below [`MIN_JOURNAL_CAPACITY_BYTES`].
    #[error(
        "journal_capacity_bytes is {requested} bytes, below the {minimum}-byte minimum; it is \
         a size in bytes, not a count, so set it to at least {minimum} bytes, or leave it \
         unset for the default"
    )]
    JournalCapacityTooSmall {
        /// The budget requested, in bytes.
        requested: usize,
        /// [`MIN_JOURNAL_CAPACITY_BYTES`].
        minimum: usize,
    },

    /// Requested scan semantics differ from the index's immutable scope.
    #[error("scan scope mismatch: index has {indexed:?}, requested {requested:?}")]
    ScanScopeMismatch {
        /// Scope represented by the index.
        indexed: ScanScope,
        /// Scope requested by the operation.
        requested: ScanScope,
    },

    /// A requested relative subtree lies beyond the configured scan boundary.
    #[error("subtree {path:?} lies outside scan scope {scope:?}")]
    SubtreeOutsideScanScope {
        /// Rejected relative path.
        path: PathBuf,
        /// Scope that excludes the path.
        scope: ScanScope,
    },

    /// A writer panicked while owning the shared index lock.
    #[error("index lock was poisoned by a panicking writer")]
    IndexLockPoisoned,

    /// No further logical commit clock can be represented.
    #[error("the process-local index clock is exhausted")]
    ClockExhausted,

    /// A tree, or a batch, would leave a whole-tree total no `u64` can hold.
    ///
    /// Roll-ups are `u64` counts and byte totals, and every route that counts a tree
    /// refuses one whose total leaves that range, with this error, rather than wrapping
    /// or panicking. A filesystem can produce one: tmpfs, XFS, and btrfs let a sparse file
    /// claim up to 8 EiB apparent without allocating anything, so three such files sum
    /// past `u64::MAX`.
    ///
    /// - A one-shot report, whether it folds a summary or builds a full or folded index,
    ///   fails at the first file the root's total cannot hold, and reports nothing.
    /// - A batch committed to an index ([`Index::apply`](crate::Index::apply), and every
    ///   scan, refresh, reconciliation, and watch commit) is applied in order, so the index
    ///   must be representable after each of its operations: a batch that removes before
    ///   it adds is accepted where the reverse order is not. The batch is refused before
    ///   any of it is applied, and the index, its clock, and its journal are as they were.
    #[error(
        "counting {path:?} would carry the tree's {counter} total past what a u64 can hold, \
         so nothing that includes it was applied or reported"
    )]
    UnrepresentableTotal {
        /// The entry, or the batch operation, at which the total would leave the
        /// representable range.
        path: PathBuf,
        /// Which total: `files`, `directories`, `bytes`, or `allocated bytes`.
        counter: &'static str,
    },

    /// No further live-session identity can be represented in this process.
    #[error("the process-local opened-index identity space is exhausted")]
    OpenedIdentityExhausted,

    /// An operation was attempted after shared shutdown began.
    #[error("the opened index is closed")]
    OpenedIndexClosed,

    /// An expanding operation was attempted after a resource stop.
    #[error("the opened index is stopped and cannot expand its retained set")]
    OpenedIndexStopped,

    /// A priority request exceeded the public per-call bound.
    #[error("priority request contains {attempted} paths; limit is {limit}")]
    PriorityPathLimit {
        /// Paths supplied by the caller.
        attempted: usize,
        /// Maximum paths accepted by one request.
        limit: usize,
    },

    /// A refresh request exceeded the public per-call input bound.
    #[error("refresh request contains {attempted} paths; limit is {limit}")]
    RefreshPathLimit {
        /// Paths supplied by the caller.
        attempted: usize,
        /// Maximum paths accepted by one request.
        limit: usize,
    },

    /// A coherent read requested more projections than one bounded call accepts.
    #[error("read request contains {attempted} projections; limit is {limit}")]
    ReadProjectionLimit {
        /// Projections supplied by the caller.
        attempted: usize,
        /// Maximum projections accepted by one request.
        limit: usize,
    },

    /// A batched path lookup exceeded [`MAX_LOOKUP_PATHS`].
    #[error("lookup_many request contains {attempted} paths; limit is {limit}")]
    LookupPathLimit {
        /// Paths supplied by the caller.
        attempted: usize,
        /// Maximum paths accepted by one batched lookup.
        limit: usize,
    },

    /// A pinned coherent read named a foreign or no-longer-current version.
    #[error("requested opened-index version {requested:?} is unavailable; current is {current:?}")]
    VersionUnavailable {
        /// Version required by the caller.
        requested: Box<EngineVersion>,
        /// Only version the live image can currently answer.
        current: Box<EngineVersion>,
    },

    /// A page output bound was zero or exceeded the public maximum.
    #[error("page row limit {attempted} is outside 1..={limit}")]
    PageRowLimit {
        /// Rejected row limit.
        attempted: usize,
        /// Maximum accepted row limit.
        limit: usize,
    },

    /// A page work bound was zero or exceeded the public maximum.
    #[error("page work limit {attempted} is outside 1..={limit}")]
    PageWorkLimit {
        /// Rejected work limit.
        attempted: u64,
        /// Maximum accepted work limit.
        limit: u64,
    },

    /// A tree page asked for zero levels.
    ///
    /// Distinct from the page bounds above, which are about how much of a level fits.
    /// Zero levels is not a small page, it is a request with no rows to return, and
    /// reporting it as a row-limit failure sends a caller to inspect the wrong argument.
    #[error("tree page depth must be at least one level")]
    TreeDepthZero,

    /// A flat page attempted to use presentation axes whose ordering is not resumable.
    #[error(
        "flat opened-index pages use fixed portable path order; selection cannot set depth, limit, sort, or reverse"
    )]
    UnsupportedFlatSelection,

    /// An aggregate cap was zero or exceeded the public maximum.
    #[error("aggregate count cap {attempted} is outside 1..={limit}")]
    CountCapLimit {
        /// Rejected count cap.
        attempted: u64,
        /// Maximum accepted count cap.
        limit: u64,
    },

    /// A request no holder of its own basis could answer, or that this holder cannot.
    ///
    /// The refusal is a value, rendered here in the library's field names; a surface that
    /// built the request renders the same value in its own words through
    /// [`RequestError::message`](crate::query::RequestError::message), which is why every
    /// door refuses one request with one rule.
    #[error(transparent)]
    InvalidRequest(crate::query::RequestError),

    /// A report request exceeded the bounded section vocabulary for one read.
    #[error("report request contains {attempted} views or omissions; limit is {limit}")]
    ReportViewLimit {
        /// Views and omitted-view records supplied by the caller.
        attempted: usize,
        /// Maximum accepted combined records.
        limit: usize,
    },

    /// A continuation belongs to another opened root, or names an ordinal this root never
    /// issued.
    ///
    /// Either is a malformed request, so the whole read fails. A token this root issued and
    /// no longer retains -- consumed or evicted -- refuses only its own projection with
    /// [`ProjectionRefusal::ContinuationUnavailable`].
    #[error(
        "the page continuation was not issued by this opened index; continue from a token a \
         page of this root returned"
    )]
    ContinuationUnavailable,

    /// No further handle-local continuation identifier can be represented.
    #[error("the opened index continuation identity space is exhausted")]
    ContinuationIdentityExhausted,

    /// A continuation was pinned to an older committed image.
    #[error("the page continuation version {requested:?} is stale; current is {current:?}")]
    ContinuationStale {
        /// Version captured by the continuation.
        requested: Box<EngineVersion>,
        /// Current live version.
        current: Box<EngineVersion>,
    },

    /// A change cursor belongs to another handle, has incompatible identities, or is in
    /// the future.
    #[error("change cursor {requested:?} is unavailable; current is {current:?}")]
    ChangeCursorUnavailable {
        /// Cursor supplied by the consumer.
        requested: Box<EngineVersion>,
        /// Current live version against which it was validated.
        current: Box<EngineVersion>,
    },

    /// A panic poisoned opened-root journal wait coordination.
    #[error("opened-index journal wait state was poisoned by a panic")]
    OpenedJournalPoisoned,

    /// A producer tried to complete a path that was not a retained directory.
    #[error("directory completion named an unknown or non-directory path: {0:?}")]
    InvalidDirectoryCompletion(PathBuf),

    /// A panic poisoned the opened index's lifecycle coordination state.
    #[error("opened-index lifecycle state was poisoned by a panic")]
    OpenedLifecyclePoisoned,

    /// An owned opened-index worker panicked.
    ///
    /// Joined shutdown reports it, and so does a change poll that would otherwise wait for
    /// commits the root can no longer make.
    #[error("opened-index worker {worker} panicked")]
    OpenedWorkerPanicked {
        /// Stable role of the failed worker.
        worker: &'static str,
    },

    /// An owned opened-index worker returned a terminal error during joined shutdown.
    #[error("opened-index worker {worker} failed: {source}")]
    OpenedWorkerFailed {
        /// Stable role of the failed worker.
        worker: &'static str,
        /// Original typed engine error, shared so repeated close returns the same cause.
        #[source]
        source: std::sync::Arc<Error>,
    },

    /// An operating-system thread could not be created for an opened-index worker.
    #[error("could not start opened-index worker {worker}: {source}")]
    OpenedWorkerSpawn {
        /// Stable role of the worker that could not start.
        worker: &'static str,
        #[source]
        /// Underlying operating-system error.
        source: std::io::Error,
    },

    /// The watch worker ended permanently without panicking.
    #[error("watch worker stopped before another observation was available")]
    WatchStopped,

    /// The watch worker panicked; its bounded channel is no longer live.
    #[error("watch worker panicked and stopped")]
    WatchWorkerPanicked,

    /// A scripted watch backend's event file could not be used.
    #[cfg(all(feature = "watch", test))]
    #[error("invalid watch script: {0}")]
    WatchScript(String),

    /// System entropy could not supply an identity for an explicit prepared capture.
    #[error("could not create a prepared capture identity: {0}")]
    CaptureIdentity(#[source] std::io::Error),

    /// Capture began, but verification could not establish a complete live baseline.
    #[error("filesystem observation handoff could not establish a complete verified baseline")]
    ObservationHandoffIncomplete,

    #[cfg(test)]
    /// A test-only reducer preflight rejected a prepared transition.
    #[error("prepared commit rejected by {0}")]
    CommitRejected(&'static str),

    /// An argument value did not match its documented grammar.
    ///
    /// Carries a suggestion rather than only a rejection, because these values are typed
    /// by humans and agents at a prompt: the whole point of a closed grammar is that a
    /// near miss can say what the near-hit spelling would be.
    #[error("invalid {kind} {value:?}: {hint}")]
    InvalidValue {
        /// Which grammar was expected, for the message: `time` or `size`.
        kind: &'static str,
        /// The rejected input, as written.
        value: String,
        /// What to write instead.
        hint: String,
    },

    /// A watcher was paired with an index rooted at a different directory.
    #[error("watch root {watched:?} does not match index root {indexed:?}")]
    WatchRootMismatch {
        /// Canonical root owned by the watcher.
        watched: PathBuf,
        /// Canonical root owned by the index.
        indexed: PathBuf,
    },
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }

    /// Whether this error refuses a request outside one of the engine's public per-request
    /// bounds, the `MAX_*` constants a caller sizes its requests from. The whole request is
    /// refused and nothing is truncated; one within the limit the error names is not
    /// refused for it.
    ///
    /// The engine classifies its own errors, in a match with no wildcard, so a bound added
    /// later does not compile until it is classified here, and a surface that maps by this
    /// class, as the Python binding's `OpenedIndexLimitError` does, maps it without naming
    /// it (review B2 on #242). A tree page of zero levels and a journal budget below its
    /// minimum are argument errors instead: neither has a `MAX_*` bound to size from.
    pub const fn is_request_bound(&self) -> bool {
        match self {
            Self::PriorityPathLimit { .. }
            | Self::RefreshPathLimit { .. }
            | Self::ReadProjectionLimit { .. }
            | Self::LookupPathLimit { .. }
            | Self::PageRowLimit { .. }
            | Self::PageWorkLimit { .. }
            | Self::CountCapLimit { .. }
            | Self::ReportViewLimit { .. } => true,
            Self::Io { .. }
            | Self::PathEscapesRoot(_)
            | Self::InvalidPortablePath { .. }
            | Self::UnknownAncestry { .. }
            | Self::InvalidControlPath(_)
            | Self::Snapshot(_)
            | Self::UnsupportedScanConfig(_)
            | Self::ControlStateNotObserved
            | Self::ControlLimitsOutsideScope { .. }
            | Self::JournalCapacityTooSmall { .. }
            | Self::ScanScopeMismatch { .. }
            | Self::SubtreeOutsideScanScope { .. }
            | Self::IndexLockPoisoned
            | Self::ClockExhausted
            | Self::UnrepresentableTotal { .. }
            | Self::OpenedIdentityExhausted
            | Self::CaptureIdentity(_)
            | Self::OpenedIndexClosed
            | Self::OpenedIndexStopped
            | Self::VersionUnavailable { .. }
            | Self::TreeDepthZero
            | Self::UnsupportedFlatSelection
            | Self::InvalidRequest(_)
            | Self::ContinuationUnavailable
            | Self::ContinuationIdentityExhausted
            | Self::ContinuationStale { .. }
            | Self::ChangeCursorUnavailable { .. }
            | Self::OpenedJournalPoisoned
            | Self::InvalidDirectoryCompletion(_)
            | Self::OpenedLifecyclePoisoned
            | Self::OpenedWorkerPanicked { .. }
            | Self::OpenedWorkerFailed { .. }
            | Self::OpenedWorkerSpawn { .. }
            | Self::WatchStopped
            | Self::WatchWorkerPanicked
            | Self::ObservationHandoffIncomplete
            | Self::InvalidValue { .. }
            | Self::WatchRootMismatch { .. } => false,
            #[cfg(all(feature = "watch", test))]
            Self::WatchScript(_) => false,
            #[cfg(test)]
            Self::CommitRejected(_) => false,
        }
    }
}

/// Result alias for engine operations.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every basis's label parses back to it, and the labels are the ones each surface
    /// states. `ALL` is what the Python package's `TimeBasis` is held to, and it lists every
    /// basis by construction, since it is the list the enum is declared from: a basis added
    /// there is listed, and `ALL`'s length fails to compile until it is updated (review F6
    /// on #209, review B3 on #242).
    #[test]
    fn every_time_basis_round_trips_through_its_label() {
        for basis in TimeBasis::ALL {
            assert_eq!(TimeBasis::parse(basis.label()), Ok(basis));
        }
        assert_eq!(TimeBasis::ALL.map(TimeBasis::label), ["changed", "modified"]);
        assert_eq!(TimeBasis::ALL[0], TimeBasis::default());
    }

    /// Every issue cause has a distinct label, and the labels are the ones every surface
    /// prints. `ALL` is what the Python package's `IssueKind` is held to, so a cause missing
    /// from it would leave Python raising `ValueError` on a root that reports it (review A5
    /// on #242); it lists every cause by construction, since it is the list the enum is
    /// declared from, so a cause added there is in it and fails Python's check until Python
    /// decodes it (review B3 on #242).
    #[test]
    fn every_issue_kind_has_a_distinct_stable_label() {
        let labels: Vec<&str> = IssueKind::ALL.iter().map(|kind| kind.as_str()).collect();
        assert_eq!(
            labels,
            [
                "permission",
                "disappeared",
                "invalid_metadata",
                "resource_budget",
                "observation_gap",
                "provider_failure",
            ]
        );
    }

    /// Every projection result and change outcome, matched without a wildcard, as only this
    /// crate can match them. The Python binding must match both with one, and its wildcard
    /// arms raise `OpenedIndexError`, so a variant added here would compile there and fail
    /// a caller's read or poll at run time. It fails to compile here instead, until its
    /// author adds its arm below and teaches `projection_result_dict` and `change_poll_dict`
    /// (`crates/fdu-py/src/opened_binding.rs`) to decode it (review B4 on #242).
    #[test]
    fn every_result_and_outcome_is_one_the_python_binding_decodes() {
        fn projection_result(result: &ProjectionResult) {
            match result {
                // Each is decoded by the binding's `projection_result_dict`.
                ProjectionResult::Lookup(_)
                | ProjectionResult::LookupMany(_)
                | ProjectionResult::RollUp(_)
                | ProjectionResult::Tree(_)
                | ProjectionResult::Flat(_)
                | ProjectionResult::Aggregate(_)
                | ProjectionResult::Report(_)
                | ProjectionResult::Diagnostics(_)
                | ProjectionResult::Limit(_)
                | ProjectionResult::Refused(_) => {}
            }
        }
        fn change_outcome(outcome: &ChangeOutcome) {
            match outcome {
                // Each is decoded by the binding's `change_poll_dict`.
                ChangeOutcome::Changes { .. }
                | ChangeOutcome::ImpactOnly { .. }
                | ChangeOutcome::Idle
                | ChangeOutcome::Reset { .. } => {}
            }
        }
        projection_result(&ProjectionResult::Refused(ProjectionRefusal::ContinuationUnavailable));
        change_outcome(&ChangeOutcome::Idle);
    }

    #[test]
    fn clock_advances_monotonically() {
        let c = Clock::ZERO;
        assert_eq!(c.checked_next(), Some(Clock(1)));
        assert!(c.checked_next().is_some_and(|next| next > c));
        assert_eq!(Clock(u64::MAX).checked_next(), None);
    }

    #[test]
    fn entry_kind_roundtrips_through_its_pinned_value() {
        for kind in [EntryKind::File, EntryKind::Dir, EntryKind::Symlink, EntryKind::Other] {
            assert_eq!(EntryKind::from_u8(kind as u8), Some(kind));
        }
        assert_eq!(EntryKind::from_u8(99), None);
    }

    #[test]
    fn fingerprint_ignores_allocated_size_but_tracks_ctime() {
        let base = Attrs { size: 10, allocated: 4096, mtime_ns: 5, ctime_ns: 7, inode: 42, dev: 1 };
        // Allocation changes alone are not a content change.
        let repacked = Attrs { allocated: 8192, ..base };
        assert_eq!(base.fingerprint(), repacked.fingerprint());

        // A ctime bump is, even when mtime was rolled back to look unchanged.
        let touched = Attrs { ctime_ns: 9, ..base };
        assert_ne!(base.fingerprint(), touched.fingerprint());
    }

    #[test]
    fn change_time_is_the_newer_clock_and_unknown_when_unobserved() {
        let base = Attrs { size: 1, allocated: 1, mtime_ns: 5, ctime_ns: 7, inode: 1, dev: 1 };
        assert_eq!(base.change_time_ns(), Some(7));
        // A modification time set into the future is not hidden by an older status change.
        assert_eq!(Attrs { mtime_ns: 9, ..base }.change_time_ns(), Some(9));
        // A copy that restored an old modification time is new by its status change.
        assert_eq!(Attrs { mtime_ns: -40, ..base }.change_time_ns(), Some(7));
        // Zero is the walkers' spelling of "not observed", never the epoch.
        assert_eq!(Attrs { ctime_ns: 0, ..base }.change_time_ns(), None);
    }

    #[test]
    fn scan_scope_separates_admission_from_answer_semantics() {
        let base = ScanScope::default();
        let changed_admission = ScanScope { exclude_special: !base.exclude_special, ..base };
        let changed_semantics =
            ScanScope { reducers_fingerprint: base.reducers_fingerprint.wrapping_add(1), ..base };

        assert_ne!(base.entry_scope(), changed_admission.entry_scope());
        assert_eq!(base.semantic_identity(), changed_admission.semantic_identity());
        assert_eq!(base.entry_scope(), changed_semantics.entry_scope());
        assert_ne!(base.semantic_identity(), changed_semantics.semantic_identity());
    }
}

#[cfg(test)]
mod provenance_tests {
    use super::*;

    #[test]
    fn sources_order_from_most_to_least_trustworthy() {
        assert!(Source::Scanned < Source::Revalidated);
        assert!(Source::Revalidated < Source::JournalScoped);
        assert!(Source::JournalScoped < Source::Cached);
    }

    #[test]
    fn combining_takes_the_least_trustworthy_of_each_fact() {
        let verified =
            Provenance { source: Source::Scanned, observed_at_ns: 900, status: Status::Complete };
        let stale =
            Provenance { source: Source::Cached, observed_at_ns: 100, status: Status::Partial };
        let combined = verified.combine(stale);
        assert_eq!(combined.source, Source::Cached, "weakest source wins");
        assert_eq!(combined.observed_at_ns, 100, "oldest observation wins");
        assert_eq!(combined.status, Status::Partial, "worst status wins");
        assert_eq!(combined, stale.combine(verified), "combination is commutative");
    }

    #[test]
    fn an_unknown_timestamp_makes_the_combination_unknown() {
        // Fail closed. Zero means "we cannot say when", so a subtree containing one
        // contributor of unknown age has an unknown age too. Returning the known
        // timestamp instead would let a directory advertise a precise "as of" that is
        // wrong for part of what it summarises — the silent lie the provenance model
        // exists to prevent.
        let known = Provenance::scanned(500);
        let unknown = Provenance { observed_at_ns: 0, ..Provenance::scanned(0) };
        assert_eq!(known.combine(unknown).observed_at_ns, 0);
        assert_eq!(unknown.combine(known).observed_at_ns, 0);
        assert_eq!(known.combine(unknown), unknown.combine(known), "combination stays commutative");
    }

    #[test]
    fn only_this_session_counts_as_verified() {
        assert!(Provenance::scanned(1).is_verified());
        assert!(Provenance { source: Source::Revalidated, ..Provenance::scanned(1) }.is_verified());
        // The journal can omit history without saying so, so its word is not a check.
        assert!(
            !Provenance { source: Source::JournalScoped, ..Provenance::scanned(1) }.is_verified()
        );
        assert!(!Provenance { source: Source::Cached, ..Provenance::scanned(1) }.is_verified());
    }
}
