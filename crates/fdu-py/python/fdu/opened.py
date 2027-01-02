"""Long-lived opened-root API over the native fdu engine.

The public objects in this module are immutable value carriers. ``OpenedIndex`` owns
only the native shared handle; it adds validation and conversion but no scheduler,
journal, cache, or application-specific query layer.
"""

from __future__ import annotations

import math
import os
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field, replace
from datetime import UTC, datetime
from enum import StrEnum
from pathlib import Path
from types import TracebackType
from typing import Any, Final, Literal, cast

from . import _native
from ._api import (
    FduError,
    FilesystemError,
    InvalidArgumentError,
    PortablePath,
    _bound,
    _epoch_nanos,
    _filter_wire_fields,
    _query_kwargs,
)
from ._models import (
    Bound,
    ControlObservation,
    ControlRefusalReason,
    DirectoryMetricBasis,
    EntryKind,
    ExtensionLevel,
    Filter,
    Freshness,
    IgnoredFrom,
    IgnoredFromState,
    NamePredicate,
    NamePredicateKind,
    Query,
    Report,
    Selection,
    SubtreeScope,
    ValueSource,
    _check_control_limits,
    control_observation_from_dict,
    report_from_dict,
)

__all__ = [
    "DEFAULT_COUNT_CAP",
    "DEFAULT_JOURNAL_CAPACITY_BYTES",
    "MAX_ANCESTOR_PATHS",
    "MAX_CHANGED_PATHS",
    "MAX_CONTINUATIONS",
    "MAX_CONTINUATION_RECORD_BYTES",
    "MAX_COUNT_CAP",
    "MAX_ISSUE_MESSAGE_BYTES",
    "MAX_ISSUE_PATH_BYTES",
    "MAX_LOOKUP_PATHS",
    "MAX_PAGE_ROWS",
    "MAX_PAGE_WORK",
    "MAX_PRIORITY_PATHS",
    "MAX_READ_PROJECTIONS",
    "MAX_REFRESH_PATHS",
    "MAX_REMOVED_SUBTREES",
    "MAX_REPORT_VIEWS",
    "MAX_RETAINED_ISSUES",
    "MIN_JOURNAL_CAPACITY_BYTES",
    "Aggregate",
    "AggregateResult",
    "Attributes",
    "Bound",
    "ChangeCancel",
    "ChangeCursorUnavailableError",
    "ChangeDetail",
    "ChangeOutcome",
    "ChangeOutcomeKind",
    "ChangePoll",
    "Commit",
    "Continuation",
    "ContinuationUnavailableError",
    "Continue",
    "ContinuePolicy",
    "ControlIdentity",
    "Count",
    "CountKind",
    "CoverageKind",
    "CoverageReason",
    "CoverageState",
    "Diagnostics",
    "DiagnosticsResult",
    "DirectoryMetricBasis",
    "DirectoryRollUp",
    "DiscoveryProgress",
    "EffectiveChange",
    "EffectiveChangeKind",
    "EngineVersion",
    "Entry",
    "EntryKind",
    "EntryScope",
    "ExtensionLevel",
    "Filter",
    "Flat",
    "FlatPage",
    "FlatResult",
    "Freshness",
    "IgnoredFrom",
    "IgnoredFromState",
    "Impact",
    "ImpactDomain",
    "InvalidateReason",
    "Issue",
    "IssueKind",
    "IssueSummary",
    "Knowledge",
    "KnowledgeKind",
    "LifecyclePhase",
    "LimitResult",
    "LimitedProjection",
    "Lookup",
    "LookupMany",
    "LookupManyResult",
    "LookupResult",
    "NameClassification",
    "NamePredicate",
    "NamePredicateKind",
    "ObservationState",
    "ObservationStateKind",
    "OpenedIndex",
    "OpenedIndexClosedError",
    "OpenedIndexError",
    "OpenedIndexLimitError",
    "OpenedIndexPanicError",
    "OpenedIndexStoppedError",
    "OpenedOptions",
    "OpenedState",
    "Page",
    "PartitionRollUpSummary",
    "PortablePath",
    "Projection",
    "ProjectionResult",
    "Query",
    "ReadDiagnostics",
    "ReadResponse",
    "RefreshReceipt",
    "RefreshRejection",
    "RefusalReason",
    "RefusedResult",
    "RejectedRefreshPath",
    "Report",
    "ReportProjection",
    "ReportResult",
    "RollUpResult",
    "RollUpSummary",
    "RowShape",
    "ScanScope",
    "Selection",
    "SemanticIdentity",
    "StateTransition",
    "StateTransitionKind",
    "SubtreeScope",
    "Tree",
    "TreePage",
    "TreeResult",
    "ValueSource",
    "VersionUnavailableError",
    "Work",
]


class OpenedIndexError(FduError):
    """An opened-root operation failed after its arguments were accepted."""


class OpenedIndexClosedError(OpenedIndexError):
    """The shared opened root has begun or completed shutdown."""


class OpenedIndexStoppedError(OpenedIndexError):
    """A resource-stopped root cannot perform expanding work."""


class VersionUnavailableError(OpenedIndexError):
    """A coherent read version is foreign, stale, or otherwise unavailable."""


class ContinuationUnavailableError(OpenedIndexError):
    """A page continuation came from another root, was never issued, or is stale.

    A continuation this root issued and has since consumed or evicted does not raise: its
    ``Continue`` returns a :class:`RefusedResult` with
    ``RefusalReason.CONTINUATION_UNAVAILABLE`` and the rest of the read answers.
    """


class ChangeCursorUnavailableError(OpenedIndexError):
    """A change cursor is foreign, incompatible, or in the future."""


class OpenedIndexLimitError(OpenedIndexError):
    """A request exceeded one of the opened engine's explicit public bounds."""


class OpenedIndexPanicError(OpenedIndexError):
    """The native engine panicked during the call, which is a bug in fdu.

    The message is the panic's. A panic while the engine held its index write lock also
    poisons the root, so every later operation on it raises ``OpenedIndexError``; the
    root's other state is never served half-updated.

    Only opened-root calls map a panic this way. A panic in a retained or one-shot call,
    :func:`fdu.open`, :func:`fdu.scan`, :func:`fdu.report`, or a method of the
    ``fdu.Index`` they return, still raises PyO3's ``PanicException``, a
    ``BaseException`` that ``except FduError`` does not catch: those calls do not fail
    closed the way an opened root does, so the bug is left to surface rather than be
    handled.
    """


# The engine's bounds, under its own names and taken from it, so a caller sizes its
# requests from these rather than copying numbers. A request past an input bound raises
# ``OpenedIndexLimitError`` naming the limit; nothing is truncated.

#: Projections one ``read`` accepts.
MAX_READ_PROJECTIONS: Final[int] = _native.MAX_READ_PROJECTIONS
#: Paths one ``LookupMany`` projection accepts.
MAX_LOOKUP_PATHS: Final[int] = _native.MAX_LOOKUP_PATHS
#: The largest ``Page.limit``.
MAX_PAGE_ROWS: Final[int] = _native.MAX_PAGE_ROWS
#: The largest ``max_work`` of a ``Page``, an ``Aggregate``, or a ``ReportProjection``.
MAX_PAGE_WORK: Final[int] = _native.MAX_PAGE_WORK
#: Views and omitted-view records one ``ReportProjection`` accepts.
MAX_REPORT_VIEWS: Final[int] = _native.MAX_REPORT_VIEWS
#: ``Aggregate.count_cap`` when none is given.
DEFAULT_COUNT_CAP: Final[int] = _native.DEFAULT_COUNT_CAP
#: The largest ``Aggregate.count_cap``.
MAX_COUNT_CAP: Final[int] = _native.MAX_COUNT_CAP
#: Continuations one root retains at once. Issuing one past it evicts the oldest, whose
#: ``Continue`` then returns a :class:`RefusedResult` with
#: ``RefusalReason.CONTINUATION_UNAVAILABLE``.
MAX_CONTINUATIONS: Final[int] = _native.MAX_CONTINUATIONS
#: Bytes one continuation may retain; a page whose continuation would retain more is
#: refused with ``RefusalReason.CONTINUATION_RECORD_LIMIT``.
MAX_CONTINUATION_RECORD_BYTES: Final[int] = _native.MAX_CONTINUATION_RECORD_BYTES
#: Paths one ``refresh`` accepts.
MAX_REFRESH_PATHS: Final[int] = _native.MAX_REFRESH_PATHS
#: Paths one ``prioritize`` accepts.
MAX_PRIORITY_PATHS: Final[int] = _native.MAX_PRIORITY_PATHS
#: Collapsed prefix tombstones retained in ``Impact.removed_subtrees`` before ``all_dirty``.
MAX_REMOVED_SUBTREES: Final[int] = _native.MAX_REMOVED_SUBTREES
#: Exact paths retained in ``Impact.changed_paths`` before ``all_dirty``.
MAX_CHANGED_PATHS: Final[int] = _native.MAX_CHANGED_PATHS
#: Ancestor directories retained in ``Impact.ancestor_paths`` before ``all_dirty``.
MAX_ANCESTOR_PATHS: Final[int] = _native.MAX_ANCESTOR_PATHS
#: Issues a root retains with detail; ``IssueSummary.omitted`` counts the rest.
MAX_RETAINED_ISSUES: Final[int] = _native.MAX_RETAINED_ISSUES
#: UTF-8 bytes retained of one issue's message.
MAX_ISSUE_MESSAGE_BYTES: Final[int] = _native.MAX_ISSUE_MESSAGE_BYTES
#: Encoded bytes of the longest path an issue retains.
MAX_ISSUE_PATH_BYTES: Final[int] = _native.MAX_ISSUE_PATH_BYTES
#: The smallest ``OpenedOptions.journal_capacity_bytes``.
MIN_JOURNAL_CAPACITY_BYTES: Final[int] = _native.MIN_JOURNAL_CAPACITY_BYTES
#: The journal budget when ``OpenedOptions.journal_capacity_bytes`` is ``None``.
DEFAULT_JOURNAL_CAPACITY_BYTES: Final[int] = _native.DEFAULT_JOURNAL_CAPACITY_BYTES


class LifecyclePhase(StrEnum):
    DISCOVERING = "discovering"
    RECONCILING = "reconciling"
    READY = "ready"
    WATCHING = "watching"
    STOPPED = "stopped"
    FAILED = "failed"


class CoverageKind(StrEnum):
    COMPLETE = "complete"
    PARTIAL = "partial"


class CoverageReason(StrEnum):
    BUILDING = "building"
    BUDGET = "budget"
    CANCELLED = "cancelled"
    INACCESSIBLE = "inaccessible"
    FAILED = "failed"


class IssueKind(StrEnum):
    PERMISSION = "permission"
    DISAPPEARED = "disappeared"
    INVALID_METADATA = "invalid_metadata"
    RESOURCE_BUDGET = "resource_budget"
    OBSERVATION_GAP = "observation_gap"
    PROVIDER_FAILURE = "provider_failure"


class ImpactDomain(StrEnum):
    TOPOLOGY = "topology"
    METADATA = "metadata"
    CLASSIFICATION = "classification"
    AGGREGATES = "aggregates"
    CONTENT = "content"
    STATE = "state"


class RowShape(StrEnum):
    COMPACT = "compact"
    FULL = "full"
    COMPACT_WITH_IGNORED_FROM = "compact_with_ignored_from"
    FULL_WITH_IGNORED_FROM = "full_with_ignored_from"


class KnowledgeKind(StrEnum):
    PRESENT = "present"
    ABSENT = "absent"
    UNKNOWN = "unknown"


class CountKind(StrEnum):
    EXACT = "exact"
    AT_LEAST = "at_least"


class ObservationStateKind(StrEnum):
    DISABLED = "disabled"
    STARTING = "starting"
    ACTIVE = "active"
    UNAVAILABLE = "unavailable"


class ContinuePolicy(StrEnum):
    """What :class:`Continue` does when the index committed a newer version."""

    FAIL = "fail"
    RESUME = "resume"


class ChangeDetail(StrEnum):
    """What payload :meth:`OpenedIndex.changes` returns when commits arrived."""

    COMMITS = "commits"
    IMPACT = "impact"


class ChangeOutcomeKind(StrEnum):
    CHANGES = "changes"
    IMPACT_ONLY = "impact_only"
    IDLE = "idle"
    RESET = "reset"


class LimitedProjection(StrEnum):
    TREE = "tree"
    FLAT = "flat"
    REPORT = "report"
    AGGREGATE = "aggregate"


class RefusalReason(StrEnum):
    """Why one projection of a read refused while the rest of the read answered."""

    #: A ``Tree`` or ``DirectoryRollUp`` named a retained path that is not a directory. It
    #: depends on the index: the same projection answers while the path is a directory.
    NOT_A_DIRECTORY = "not_a_directory"
    #: A page stopped with rows left, and the record that would resume it is larger than
    #: one continuation may retain. A refused ``Continue`` keeps its continuation.
    CONTINUATION_RECORD_LIMIT = "continuation_record_limit"
    #: A ``Continue`` named a continuation this root issued but no longer retains: an
    #: earlier page consumed it, or newer pages evicted it. Start the page again.
    CONTINUATION_UNAVAILABLE = "continuation_unavailable"


class EffectiveChangeKind(StrEnum):
    INSERTED = "inserted"
    UPDATED = "updated"
    REMOVED = "removed"
    CONTROL_UPDATED = "control_updated"
    CONTROL_REFUSAL_UPDATED = "control_refusal_updated"
    RECLASSIFIED = "reclassified"
    INVALIDATED = "invalidated"


class InvalidateReason(StrEnum):
    CONTROL_POPULATION_CHANGED = "control_population_changed"
    WATCH_OVERFLOW = "watch_overflow"
    UNPAIRED_RENAME = "unpaired_rename"
    WATCH_SETUP_RACE = "watch_setup_race"
    WATCH_REGISTRATION_FAILED = "watch_registration_failed"
    PERIODIC_SWEEP = "periodic_sweep"
    VERIFICATION_FAILED = "verification_failed"
    UNKNOWN_ANCESTRY = "unknown_ancestry"
    WATCH_CONTENTION = "watch_contention"
    REQUESTED = "requested"


class StateTransitionKind(StrEnum):
    FRESHNESS = "freshness"
    VERIFIED = "verified"
    DIRECTORY_COMPLETE = "directory_complete"
    DIRECTORY_INCOMPLETE = "directory_incomplete"
    INDEX_STATE = "index_state"


class RefreshRejection(StrEnum):
    OUTSIDE_ROOT = "outside_root"
    BEYOND_DEPTH = "beyond_depth"
    NOT_ADMITTED = "not_admitted"
    UNSAFE_ANCESTRY = "unsafe_ancestry"
    RESOURCE_BUDGET = "resource_budget"


@dataclass(frozen=True, slots=True)
class OpenedOptions:
    """Scope, resource, observation, and journal policy for one opened root."""

    batch_size: int | None = None
    follow_symlinks: bool = False
    one_filesystem: bool = False
    prune_hidden: bool = False
    hidden_allow: tuple[str, ...] = ()
    exclude_special: bool = False
    max_files: int | None = None
    #: Start native observation, which verifies the paths the backend's events name. A
    #: hard link made or removed moves the change time of every other name of the file,
    #: which no event names, so those keep their old change time until a ``refresh`` or
    #: a later change reads them; ``TimeBasis.MODIFIED`` reads a clock no link moves.
    observe: bool = False
    #: A byte budget for the exact change journal ``changes()`` reads from, or ``None``
    #: for :data:`DEFAULT_JOURNAL_CAPACITY_BYTES`, 8 MiB. The smallest budget is
    #: :data:`MIN_JOURNAL_CAPACITY_BYTES`: a floor that refuses an item count passed
    #: where bytes are expected, so a smaller positive value raises ``InvalidArgumentError``
    #: at open, and the error names the minimum. Bytes are estimated rather than measured:
    #: each retained commit costs a fixed allowance, plus, for every change, state
    #: transition, and dirty path it holds, a fixed allowance and the bytes of the path it
    #: names. A consumer that falls further behind than the budget is told so with a
    #: ``RESET`` outcome and re-reads state; there is no unbounded setting.
    journal_capacity_bytes: int | None = None
    #: The file-type registry: the text of the File Rollup registry document (what
    #: MetaBrowser calls "the registry", ``recommended-file-types.toml``), or ``None`` for
    #: the rules compiled into fdu. A ``[[kind]]`` type-rule manifest is also accepted.
    #: The name follows the identity it produces: the engine parses and validates the
    #: document at open and derives ``SemanticIdentity.type_rules_fingerprint`` from what
    #: it parsed, so the fingerprint a read reports identifies this registry. A document
    #: that does not parse raises ``InvalidArgumentError`` before discovery starts.
    type_rules: str | None = None
    #: Bytes of retained ``.gitignore`` charge before further files are refused: an int, a
    #: size such as ``"16MiB"``, ``Bound.ALL`` for no bound, which also reads every
    #: ``.gitignore`` whole however large, or ``None`` for the engine default of 4 MiB. It
    #: never changes the line limit. A refused file ends nothing;
    #: ``ReadDiagnostics.controls`` names it and the limit that fired.
    control_budget: int | Bound | str | None = None
    #: Longest ``.gitignore`` line applied before its file is refused: an int, a size such
    #: as ``"64KiB"``, ``Bound.ALL`` for no bound, or ``None`` for the engine default of
    #: 16 KiB. It never changes the budget.
    control_line_limit: int | Bound | str | None = None

    def __post_init__(self) -> None:
        if isinstance(self.hidden_allow, str):
            raise TypeError("hidden_allow must be a tuple of names, not a string")
        type_rules = cast(object, self.type_rules)
        if type_rules is not None and not isinstance(type_rules, str):
            # A path here is the likely mistake, and reading it as the document would
            # fail in the parser with a message about the path's spelling instead.
            raise TypeError("type_rules takes the registry document's text; read the file first")
        for name, value in (
            ("batch_size", self.batch_size),
            ("journal_capacity_bytes", self.journal_capacity_bytes),
        ):
            if value is not None and value <= 0:
                raise ValueError(f"{name} must be positive")
        if self.max_files is not None and self.max_files <= 0:
            raise ValueError("max_files must be positive")
        _check_control_limits(self.control_budget, self.control_line_limit)
        if self.hidden_allow and not self.prune_hidden:
            raise ValueError("hidden_allow requires prune_hidden=True")


@dataclass(frozen=True, slots=True)
class EntryScope:
    max_depth: int | None
    follow_symlinks: bool
    one_filesystem: bool
    hidden_fingerprint: int
    population: str
    control_fingerprint: int
    exclude_special: bool


@dataclass(frozen=True, slots=True)
class SemanticIdentity:
    ignore_rules_fingerprint: int
    type_rules_fingerprint: int
    reducers_fingerprint: int


@dataclass(frozen=True, slots=True)
class EngineVersion:
    session: int
    sequence: int
    scope: EntryScope
    semantics: SemanticIdentity


@dataclass(frozen=True, slots=True)
class CoverageState:
    kind: CoverageKind
    reason: CoverageReason | None


@dataclass(frozen=True, slots=True)
class DiscoveryProgress:
    files_retained: int
    directories_complete: int


@dataclass(frozen=True, slots=True)
class IssueSummary:
    retained: int
    omitted: int


@dataclass(frozen=True, slots=True)
class ObservationState:
    """Durable live-observation status, independent of freshness and the bounded issues ring."""

    kind: ObservationStateKind
    reason: IssueKind | None = None


@dataclass(frozen=True, slots=True)
class OpenedState:
    phase: LifecyclePhase
    coverage: CoverageState
    freshness: Freshness
    source: ValueSource
    progress: DiscoveryProgress
    issues: IssueSummary
    observation: ObservationState = field(
        default_factory=lambda: ObservationState(ObservationStateKind.DISABLED)
    )


@dataclass(frozen=True, slots=True)
class Work:
    observations: int
    unchanged: int
    stale: int
    resource_refused: int
    rows_visited: int
    rows_returned: int
    maintained_index_work: int
    commits_visited: int
    commits_returned: int
    directories_read: int
    entries_visited: int
    files_visited: int
    bytes_visited: int


@dataclass(frozen=True, slots=True)
class Attributes:
    size: int
    allocated: int
    mtime_ns: int
    ctime_ns: int
    inode: int
    dev: int


@dataclass(frozen=True, slots=True)
class RollUpSummary:
    files: int
    dirs: int
    bytes: int
    allocated: int
    #: The newest descendant file's modification time, or ``None`` with none.
    newest_mtime_ns: int | None
    #: The newest descendant file's change time, the newer of modification and status
    #: change, or ``None`` with none.
    newest_changed_ns: int | None
    symlinks: int = 0
    others: int = 0
    incomplete_dirs: int = 0


@dataclass(frozen=True, slots=True)
class PartitionRollUpSummary:
    all: RollUpSummary
    unignored: RollUpSummary


@dataclass(frozen=True, slots=True)
class NameClassification:
    """How the type registry reads one file name.

    Its two extensions are two of the three levels tabulated under "Classification and
    Extension Levels" in docs/project/architecture/fdu-engine-architecture.md and in the
    ``fdu_core::classify`` module. Neither is the raw level ``RollUp.by_extension`` uses.
    """

    #: The File Rollup logical level, ``fdu_core::classify::logical_ext``: up to two
    #: trailing alphanumeric components, so ``release.v2.zip`` is ``.v2.zip`` and
    #: ``file.c++`` has none.
    logical_extension: str | None
    #: The canonical match level: the declared extension the logical one matched, whole or
    #: by its final component, so ``release.v2.zip`` is ``.zip`` under the compiled
    #: registry and ``file.c++`` has none. ``None`` when nothing declared matches, or when
    #: an exact filename wins first.
    canonical_extension: str | None
    kind_id: str | None
    family_id: str | None
    group_id: str | None
    content_family: str


@dataclass(frozen=True, slots=True)
class Entry:
    path: Path
    portable_path: PortablePath
    kind: EntryKind
    attrs: Attributes
    ignored: bool
    classification: NameClassification | None
    rollup: PartitionRollUpSummary | None
    children_complete: bool | None
    ignored_from: IgnoredFrom | None = None


@dataclass(frozen=True, slots=True)
class Issue:
    kind: IssueKind
    path: Path | None
    message: str
    os_error: int | None


@dataclass(frozen=True, slots=True)
class Continuation:
    session: int
    ordinal: int


@dataclass(frozen=True, slots=True)
class Page:
    """Output and work bounds for one resumable page."""

    #: Rows to return at most, excluding the projection's fixed envelope.
    limit: int = 256
    #: Retained-index rows the page may inspect. The bound is inclusive, and reaching it is
    #: not a refusal: a projection stays complete until admissible work is actually
    #: refused, so one that needs exactly ``max_work`` rows returns its whole answer. A
    #: flat page that needs a row more stops short, with a continuation or a
    #: :class:`LimitResult`, and ``Aggregate`` and ``ReportProjection`` follow the same
    #: rule. A tree page's allowance says where it stops, not how much it reads: it never
    #: stops before its first row, so every page makes progress, it counts the row it stops
    #: at, and it finishes a search for the next parent before checking. Its
    #: ``work.rows_visited`` can exceed ``max_work``, and a tree that needed more can still
    #: answer whole. Any page that came back with no continuation omits nothing.
    max_work: int = 100_000

    def __post_init__(self) -> None:
        if self.limit <= 0:
            raise ValueError("page limit must be positive")
        if self.max_work <= 0:
            raise ValueError("page max_work must be positive")


def _native_path_arg(path: os.PathLike[str] | str) -> Path | str:
    raw = cast(object, path)
    if isinstance(raw, PortablePath):
        raise TypeError(
            "native() does not accept PortablePath; use portable() or path.to_native_path()"
        )
    if isinstance(raw, str):
        return "" if raw == "" else Path(raw)
    if isinstance(raw, os.PathLike):
        fspath: object = os.fspath(cast(os.PathLike[Any], raw))
        if isinstance(fspath, str):
            return "" if fspath == "" else Path(fspath)
        raise TypeError(f"path must resolve to str, got {type(fspath).__name__}")
    raise TypeError(f"path must be PathLike or str, got {type(raw).__name__}")


def _entry_path_key(path: object) -> tuple[bool, object]:
    if isinstance(path, PortablePath):
        return (True, str(path))
    if isinstance(path, str):
        return (False, "" if path == "" else Path(path))
    if isinstance(path, os.PathLike):
        fspath: object = os.fspath(cast(os.PathLike[Any], path))
        if isinstance(fspath, str):
            return (False, "" if fspath == "" else Path(fspath))
    return (False, cast(object, path))


@dataclass(frozen=True, slots=True, eq=False)
class Lookup:
    path: PortablePath | os.PathLike[str] | str
    include_ignored_from: bool = False

    def __post_init__(self) -> None:
        if not isinstance(cast(object, self.include_ignored_from), bool):
            raise TypeError("Lookup.include_ignored_from must be a bool")

    @classmethod
    def portable(cls, path: PortablePath | str, *, include_ignored_from: bool = False) -> Lookup:
        """Look up by validated canonical portable path."""

        return cls(
            path if isinstance(path, PortablePath) else PortablePath.parse(path),
            include_ignored_from=include_ignored_from,
        )

    @classmethod
    def native(cls, path: os.PathLike[str] | str, *, include_ignored_from: bool = False) -> Lookup:
        """Look up by literal native path without percent-unescaping."""

        return cls(_native_path_arg(path), include_ignored_from=include_ignored_from)

    def __eq__(self, other: object) -> bool:
        if type(self) is not type(other):
            return NotImplemented
        rhs = cast(Lookup, other)
        return (
            _entry_path_key(self.path) == _entry_path_key(rhs.path)
            and self.include_ignored_from == rhs.include_ignored_from
        )

    def __hash__(self) -> int:
        return hash((Lookup, _entry_path_key(self.path), self.include_ignored_from))


@dataclass(frozen=True, slots=True)
class LookupMany:
    """Look up up to :data:`MAX_LOOKUP_PATHS` relative paths at one coherent version."""

    paths: Sequence[PortablePath | Path | str]
    shape: RowShape = RowShape.FULL

    def __post_init__(self) -> None:
        raw_paths = cast(object, self.paths)
        if isinstance(raw_paths, (str, Path, PortablePath)):
            raise TypeError("LookupMany.paths must be a sequence of paths, not a single path")
        if not isinstance(cast(object, self.shape), RowShape):
            raise TypeError("LookupMany.shape must be a RowShape")


@dataclass(frozen=True, slots=True, eq=False)
class DirectoryRollUp:
    path: PortablePath | os.PathLike[str] | str = ""

    @classmethod
    def portable(cls, path: PortablePath | str) -> DirectoryRollUp:
        """Read roll-ups by validated canonical portable path."""

        return cls(path if isinstance(path, PortablePath) else PortablePath.parse(path))

    @classmethod
    def native(cls, path: os.PathLike[str] | str = "") -> DirectoryRollUp:
        """Read roll-ups by literal native path without percent-unescaping."""

        return cls(_native_path_arg(path))

    def __eq__(self, other: object) -> bool:
        if type(self) is not type(other):
            return NotImplemented
        return _entry_path_key(self.path) == _entry_path_key(cast(DirectoryRollUp, other).path)

    def __hash__(self) -> int:
        return hash((DirectoryRollUp, _entry_path_key(self.path)))


@dataclass(frozen=True, slots=True, eq=False)
class Tree:
    """One breadth-first page of the portable descendants of a directory.

    ``depth`` counts levels below ``path``: ``1`` is the directory's own children and
    ``Bound.ALL`` descends without limit. Rows arrive in level order, so a page cut short
    withholds depth rather than breadth. ``include_ignored=False`` prunes an ignored
    directory's whole subtree instead of filtering its row and descending anyway.
    """

    path: PortablePath | os.PathLike[str] | str = ""
    page: Page = field(default_factory=Page)
    depth: int | Bound = 1
    include_ignored: bool = True
    include_ignored_from: bool = False

    @classmethod
    def portable(
        cls,
        path: PortablePath | str,
        *,
        page: Page | None = None,
        depth: int | Bound = 1,
        include_ignored: bool = True,
        include_ignored_from: bool = False,
    ) -> Tree:
        """List descendants of a directory named by validated canonical portable path."""

        return cls(
            path if isinstance(path, PortablePath) else PortablePath.parse(path),
            page=page if page is not None else Page(),
            depth=depth,
            include_ignored=include_ignored,
            include_ignored_from=include_ignored_from,
        )

    @classmethod
    def native(
        cls,
        path: os.PathLike[str] | str = "",
        *,
        page: Page | None = None,
        depth: int | Bound = 1,
        include_ignored: bool = True,
        include_ignored_from: bool = False,
    ) -> Tree:
        """List descendants of a directory named by literal native path."""

        return cls(
            _native_path_arg(path),
            page=page if page is not None else Page(),
            depth=depth,
            include_ignored=include_ignored,
            include_ignored_from=include_ignored_from,
        )

    def __eq__(self, other: object) -> bool:
        if type(self) is not type(other):
            return NotImplemented
        rhs = cast(Tree, other)
        return (
            _entry_path_key(self.path) == _entry_path_key(rhs.path)
            and self.page == rhs.page
            and self.depth == rhs.depth
            and self.include_ignored == rhs.include_ignored
            and self.include_ignored_from == rhs.include_ignored_from
        )

    def __hash__(self) -> int:
        return hash(
            (
                Tree,
                _entry_path_key(self.path),
                self.page,
                self.depth,
                self.include_ignored,
                self.include_ignored_from,
            )
        )

    def __post_init__(self) -> None:
        depth = cast(object, self.depth)
        # `bool` is an `int`, so `depth=True` would otherwise be one level by accident.
        if isinstance(depth, bool) or not isinstance(depth, int | Bound):
            raise TypeError("tree depth must be a positive int or Bound.ALL")
        if isinstance(depth, int) and depth <= 0:
            raise ValueError("tree depth must be at least one level, or Bound.ALL")
        include_ignored = cast(object, self.include_ignored)
        if not isinstance(include_ignored, bool):
            raise TypeError("tree include_ignored must be a bool")
        include_ignored_from = cast(object, self.include_ignored_from)
        if not isinstance(include_ignored_from, bool):
            raise TypeError("tree include_ignored_from must be a bool")


@dataclass(frozen=True, slots=True)
class Flat:
    filter: Filter = field(default_factory=Filter)
    shape: RowShape = RowShape.COMPACT
    page: Page = field(default_factory=Page)


@dataclass(frozen=True, slots=True)
class Aggregate:
    filter: Filter = field(default_factory=Filter)
    count_cap: int = DEFAULT_COUNT_CAP
    #: Portable index rows to inspect at most, inclusive: a count that needs exactly
    #: ``max_work`` rows is exact, as :attr:`Page.max_work` states.
    max_work: int = 100_000

    def __post_init__(self) -> None:
        if self.count_cap <= 0 or self.max_work <= 0:
            raise ValueError("aggregate count_cap and max_work must be positive")


@dataclass(frozen=True, slots=True)
class ReportProjection:
    query: Query = field(default_factory=Query)
    generated_at: datetime = field(default_factory=lambda: datetime.now(UTC))
    #: Index rows the report may read, inclusive: a report that needs exactly ``max_work``
    #: rows is answered whole, as :attr:`Page.max_work` states.
    max_work: int = 100_000

    def __post_init__(self) -> None:
        if self.max_work <= 0:
            raise ValueError("report max_work must be positive")


@dataclass(frozen=True, slots=True)
class Continue:
    """Resume a page chain from a prior continuation token.

    Under ``on_moved=ContinuePolicy.RESUME``, a chain may span multiple committed versions
    and returns ``mixed_versions=True`` beside ``first_version`` and ``page_version``.
    For ``Tree`` chains, directory-first partitioning means replacing directory ``a`` with
    file ``a`` mid-chain can visit file ``a`` in the non-directory partition on a later
    page; consumers should apply path-keyed replacement semantics.
    """

    continuation: Continuation
    page: Page = field(default_factory=Page)
    on_moved: ContinuePolicy = ContinuePolicy.FAIL

    def __post_init__(self) -> None:
        if not isinstance(cast(object, self.on_moved), ContinuePolicy):
            raise TypeError("Continue.on_moved must be a ContinuePolicy")


@dataclass(frozen=True, slots=True)
class Diagnostics:
    """Request fixed-size owner, scope, and issue diagnostics."""


type Projection = (
    Lookup
    | LookupMany
    | DirectoryRollUp
    | Tree
    | Flat
    | Aggregate
    | ReportProjection
    | Continue
    | Diagnostics
)


@dataclass(frozen=True, slots=True)
class Knowledge[T]:
    kind: KnowledgeKind
    value: T | None
    reason: CoverageReason | None = None


@dataclass(frozen=True, slots=True)
class TreePage:
    directory: Entry
    rows: tuple[Entry, ...]
    next: Continuation | None
    complete: bool
    first_version: EngineVersion
    page_version: EngineVersion
    mixed_versions: bool = False


@dataclass(frozen=True, slots=True)
class FlatPage:
    rows: tuple[Entry, ...]
    next: Continuation | None
    first_version: EngineVersion
    page_version: EngineVersion
    mixed_versions: bool = False


@dataclass(frozen=True, slots=True)
class Count:
    kind: CountKind
    value: int


@dataclass(frozen=True, slots=True)
class ScanScope:
    max_depth: int | None
    follow_symlinks: bool
    one_filesystem: bool
    hidden_fingerprint: int
    population: str
    exclude_special: bool
    ignore_rules_fingerprint: int
    type_rules_fingerprint: int
    reducers_fingerprint: int


@dataclass(frozen=True, slots=True)
class ReadDiagnostics:
    root: Path
    scope: ScanScope
    entries: int
    issues: tuple[Issue, ...]
    #: The opened root always observes `.gitignore` control state.
    controls: ControlObservation


@dataclass(frozen=True, slots=True)
class LookupResult:
    kind: Literal["lookup"]
    value: Knowledge[Entry]


@dataclass(frozen=True, slots=True)
class LookupManyResult:
    kind: Literal["lookup_many"]
    values: tuple[Knowledge[Entry], ...]


@dataclass(frozen=True, slots=True)
class RollUpResult:
    kind: Literal["rollup"]
    value: Knowledge[PartitionRollUpSummary]


@dataclass(frozen=True, slots=True)
class TreeResult:
    kind: Literal["tree"]
    value: Knowledge[TreePage]


@dataclass(frozen=True, slots=True)
class FlatResult:
    kind: Literal["flat"]
    value: FlatPage


@dataclass(frozen=True, slots=True)
class AggregateResult:
    kind: Literal["aggregate"]
    value: Count


@dataclass(frozen=True, slots=True)
class ReportResult:
    kind: Literal["report"]
    value: Report


@dataclass(frozen=True, slots=True)
class DiagnosticsResult:
    kind: Literal["diagnostics"]
    value: ReadDiagnostics


@dataclass(frozen=True, slots=True)
class LimitResult:
    kind: Literal["limit"]
    projection: LimitedProjection
    max_work: int
    rows_visited: int


@dataclass(frozen=True, slots=True)
class RefusedResult:
    """One projection refused; every other projection in the same read still answered.

    A read raises only when none of its projections can be trusted: an invalid request, a
    closed root, or an ``expected`` version the root no longer holds. Anything one
    projection finds at that version is this result instead, in that projection's place.
    """

    kind: Literal["refused"]
    reason: RefusalReason
    #: The path a ``NOT_A_DIRECTORY`` projection named, as the engine normalized it.
    path: Path | None = None
    #: For ``CONTINUATION_RECORD_LIMIT``, the bytes the record would retain.
    attempted: int | None = None
    #: For ``CONTINUATION_RECORD_LIMIT``, the most one record may retain.
    limit: int | None = None


type ProjectionResult = (
    LookupResult
    | LookupManyResult
    | RollUpResult
    | TreeResult
    | FlatResult
    | AggregateResult
    | ReportResult
    | DiagnosticsResult
    | LimitResult
    | RefusedResult
)


@dataclass(frozen=True, slots=True)
class ReadResponse:
    version: EngineVersion
    state: OpenedState
    results: tuple[ProjectionResult, ...]
    work: Work
    change_cursor: EngineVersion


@dataclass(frozen=True, slots=True)
class Impact:
    """Structured invalidation guidance.

    Consumers apply ``removed_subtrees`` as prefix tombstones **before** rereading and
    upserting ``changed_paths`` and refreshing roll-ups for ``ancestor_paths``.
    """

    domains: tuple[ImpactDomain, ...]
    removed_subtrees: tuple[PortablePath, ...]
    changed_paths: tuple[PortablePath, ...]
    ancestor_paths: tuple[PortablePath, ...]
    all_dirty: bool

    @staticmethod
    def is_subtree_prefix(prefix: PortablePath, path: PortablePath) -> bool:
        """Whether ``path`` equals ``prefix`` or lies strictly beneath it in portable path order.

        ``""`` covers every path; ``"src"`` covers ``"src"`` and ``"src/a"``, never ``"src-old"``.
        """

        p = str(prefix)
        target = str(path)
        if not p:
            return True
        return target == p or (
            len(target) > len(p) and target.startswith(p) and target[len(p)] == "/"
        )


@dataclass(frozen=True, slots=True)
class ControlIdentity:
    bytes: int
    fingerprint: int


@dataclass(frozen=True, slots=True)
class EffectiveChange:
    kind: EffectiveChangeKind
    path: Path
    entry_kind: EntryKind | None = None
    attrs: Attributes | None = None
    previous_attrs: Attributes | None = None
    current_attrs: Attributes | None = None
    previous_control: ControlIdentity | None = None
    current_control: ControlIdentity | None = None
    previous_refusal: ControlRefusalReason | None = None
    current_refusal: ControlRefusalReason | None = None
    previous_ignored: bool | None = None
    current_ignored: bool | None = None
    reason: InvalidateReason | None = None


@dataclass(frozen=True, slots=True)
class StateTransition:
    kind: StateTransitionKind
    path: Path | None = None
    previous_freshness: Freshness | None = None
    current_freshness: Freshness | None = None
    previous_state: OpenedState | None = None
    current_state: OpenedState | None = None


@dataclass(frozen=True, slots=True)
class Commit:
    sequence: int
    changes: tuple[EffectiveChange, ...]
    impact: Impact
    state: tuple[StateTransition, ...]
    work: Work


@dataclass(frozen=True, slots=True)
class ChangeOutcome:
    kind: ChangeOutcomeKind
    commits: tuple[Commit, ...] = ()
    impact: Impact | None = None
    first_version: EngineVersion | None = None
    last_version: EngineVersion | None = None
    commit_count: int | None = None


@dataclass(frozen=True, slots=True)
class ChangePoll:
    cursor: EngineVersion
    version: EngineVersion
    head_version: EngineVersion
    state: OpenedState
    outcome: ChangeOutcome
    work: Work


@dataclass(frozen=True, slots=True)
class RejectedRefreshPath:
    path: Path
    reason: RefreshRejection


@dataclass(frozen=True, slots=True)
class RefreshReceipt:
    after: EngineVersion
    version: EngineVersion
    state: OpenedState
    accepted: tuple[Path, ...]
    rejected: tuple[RejectedRefreshPath, ...]
    impact: Impact
    work: Work
    issues: tuple[Issue, ...]
    omitted_issues: int


def _mapping(value: object, label: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise TypeError(f"{label} must be a mapping")
    return cast(dict[str, Any], value)


def _sequence(value: object, label: str) -> list[Any]:
    if not isinstance(value, list):
        raise TypeError(f"{label} must be a list")
    return cast(list[Any], value)


def _scope(value: object) -> EntryScope:
    raw = _mapping(value, "entry scope")
    return EntryScope(
        max_depth=int(raw["max_depth"]) if raw["max_depth"] is not None else None,
        follow_symlinks=bool(raw["follow_symlinks"]),
        one_filesystem=bool(raw["one_filesystem"]),
        hidden_fingerprint=int(raw["hidden_fingerprint"]),
        population=str(raw["population"]),
        control_fingerprint=int(raw["control_fingerprint"]),
        exclude_special=bool(raw["exclude_special"]),
    )


def _semantics(value: object) -> SemanticIdentity:
    raw = _mapping(value, "semantic identity")
    return SemanticIdentity(
        ignore_rules_fingerprint=int(raw["ignore_rules_fingerprint"]),
        type_rules_fingerprint=int(raw["type_rules_fingerprint"]),
        reducers_fingerprint=int(raw["reducers_fingerprint"]),
    )


def _version(value: object) -> EngineVersion:
    raw = _mapping(value, "engine version")
    return EngineVersion(
        session=int(raw["session"]),
        sequence=int(raw["sequence"]),
        scope=_scope(raw["scope"]),
        semantics=_semantics(raw["semantics"]),
    )


def _coverage(value: object) -> CoverageState:
    raw = _mapping(value, "coverage")
    reason = raw.get("reason")
    return CoverageState(
        kind=CoverageKind(str(raw["kind"])),
        reason=CoverageReason(str(reason)) if reason is not None else None,
    )


def _observation(value: object) -> ObservationState:
    raw = _mapping(value, "observation state")
    reason = raw.get("reason")
    return ObservationState(
        kind=ObservationStateKind(str(raw["kind"])),
        reason=IssueKind(str(reason)) if reason is not None else None,
    )


def _state(value: object) -> OpenedState:
    raw = _mapping(value, "opened state")
    progress = _mapping(raw["progress"], "discovery progress")
    issues = _mapping(raw["issues"], "issue summary")
    observation = (
        _observation(raw["observation"])
        if "observation" in raw
        else ObservationState(ObservationStateKind.DISABLED)
    )
    return OpenedState(
        phase=LifecyclePhase(str(raw["phase"])),
        coverage=_coverage(raw["coverage"]),
        freshness=Freshness(str(raw["freshness"])),
        source=ValueSource(str(raw["source"])),
        progress=DiscoveryProgress(
            files_retained=int(progress["files_retained"]),
            directories_complete=int(progress["directories_complete"]),
        ),
        issues=IssueSummary(retained=int(issues["retained"]), omitted=int(issues["omitted"])),
        observation=observation,
    )


def _work(value: object) -> Work:
    raw = _mapping(value, "work")
    return Work(**{name: int(raw[name]) for name in Work.__dataclass_fields__})


def _attrs(value: object) -> Attributes:
    raw = _mapping(value, "attributes")
    return Attributes(**{name: int(raw[name]) for name in Attributes.__dataclass_fields__})


def _rollup(value: object) -> RollUpSummary:
    raw = _mapping(value, "roll-up summary")
    return RollUpSummary(
        files=int(raw["files"]),
        dirs=int(raw["dirs"]),
        bytes=int(raw["bytes"]),
        allocated=int(raw["allocated"]),
        newest_mtime_ns=(
            int(raw["newest_mtime_ns"]) if raw["newest_mtime_ns"] is not None else None
        ),
        newest_changed_ns=(
            int(raw["newest_changed_ns"]) if raw["newest_changed_ns"] is not None else None
        ),
        symlinks=int(raw.get("symlinks", 0)),
        others=int(raw.get("others", 0)),
        incomplete_dirs=int(raw.get("incomplete_dirs", 0)),
    )


def _partition_rollup(value: object) -> PartitionRollUpSummary:
    raw = _mapping(value, "partition roll-up")
    return PartitionRollUpSummary(all=_rollup(raw["all"]), unignored=_rollup(raw["unignored"]))


_ENTRY_KINDS: dict[str, EntryKind] = {kind.value: kind for kind in EntryKind}

type _RollUpWire = tuple[int, int, int, int, int | None, int | None, int, int, int]
type _ClassificationWire = tuple[str | None, str | None, str | None, str | None, str | None, str]
type _EntryWire = tuple[
    str,
    str,
    str,
    tuple[int, int, int, int, int, int],
    bool,
    _ClassificationWire | None,
    tuple[_RollUpWire, _RollUpWire] | None,
    bool | None,
    str | int | None,
]


def _entry(value: object) -> Entry:
    """Build one row from the positional tuple the native module writes for it."""

    (
        path,
        portable_path,
        kind,
        attrs,
        ignored,
        classification,
        rollup,
        complete,
        ignored_from,
    ) = cast(_EntryWire, value)
    return Entry(
        Path(path),
        PortablePath._from_native(portable_path),
        _ENTRY_KINDS[kind],
        Attributes(*attrs),
        ignored,
        NameClassification(*classification) if classification is not None else None,
        (
            PartitionRollUpSummary(RollUpSummary(*rollup[0]), RollUpSummary(*rollup[1]))
            if rollup is not None
            else None
        ),
        complete,
        IgnoredFrom.from_wire(ignored_from) if ignored_from is not None else None,
    )


def _issue(value: object) -> Issue:
    raw = _mapping(value, "issue")
    return Issue(
        kind=IssueKind(str(raw["kind"])),
        path=Path(raw["path"]) if raw["path"] is not None else None,
        message=str(raw["message"]),
        os_error=int(raw["os_error"]) if raw["os_error"] is not None else None,
    )


def _continuation(value: object) -> Continuation:
    raw = _mapping(value, "continuation")
    return Continuation(session=int(raw["session"]), ordinal=int(raw["ordinal"]))


def _knowledge[T](value: object, converter: Callable[[object], T]) -> Knowledge[T]:
    raw = _mapping(value, "knowledge")
    kind = KnowledgeKind(str(raw["knowledge"]))
    reason = raw.get("reason")
    converted = converter(raw["value"]) if kind is KnowledgeKind.PRESENT else None
    return Knowledge(
        kind=kind,
        value=converted,
        reason=CoverageReason(str(reason)) if reason is not None else None,
    )


def _tree_page(value: object) -> TreePage:
    raw = _mapping(value, "tree page")
    continuation = raw.get("next")
    return TreePage(
        directory=_entry(raw["directory"]),
        rows=tuple(_entry(row) for row in _sequence(raw["rows"], "tree rows")),
        next=_continuation(continuation) if continuation is not None else None,
        complete=bool(raw["complete"]),
        first_version=_version(raw["first_version"]),
        page_version=_version(raw["page_version"]),
        mixed_versions=bool(raw["mixed_versions"]),
    )


def _flat_page(value: object) -> FlatPage:
    raw = _mapping(value, "flat page")
    continuation = raw.get("next")
    return FlatPage(
        rows=tuple(_entry(row) for row in _sequence(raw["rows"], "flat rows")),
        next=_continuation(continuation) if continuation is not None else None,
        first_version=_version(raw["first_version"]),
        page_version=_version(raw["page_version"]),
        mixed_versions=bool(raw["mixed_versions"]),
    )


def _scan_scope(value: object) -> ScanScope:
    raw = _mapping(value, "scan scope")
    return ScanScope(
        max_depth=int(raw["max_depth"]) if raw["max_depth"] is not None else None,
        follow_symlinks=bool(raw["follow_symlinks"]),
        one_filesystem=bool(raw["one_filesystem"]),
        hidden_fingerprint=int(raw["hidden_fingerprint"]),
        population=str(raw["population"]),
        exclude_special=bool(raw["exclude_special"]),
        ignore_rules_fingerprint=int(raw["ignore_rules_fingerprint"]),
        type_rules_fingerprint=int(raw["type_rules_fingerprint"]),
        reducers_fingerprint=int(raw["reducers_fingerprint"]),
    )


def _diagnostics(value: object) -> ReadDiagnostics:
    raw = _mapping(value, "read diagnostics")
    return ReadDiagnostics(
        root=Path(raw["root"]),
        scope=_scan_scope(raw["scope"]),
        entries=int(raw["entries"]),
        issues=tuple(_issue(issue) for issue in _sequence(raw["issues"], "diagnostic issues")),
        controls=control_observation_from_dict(_mapping(raw["controls"], "control coverage")),
    )


def _projection_result(value: object) -> ProjectionResult:
    raw = _mapping(value, "projection result")
    kind = str(raw["kind"])
    payload = raw["value"]
    if kind == "lookup":
        return LookupResult("lookup", _knowledge(payload, _entry))
    if kind == "lookup_many":
        return LookupManyResult(
            "lookup_many",
            tuple(_knowledge(item, _entry) for item in _sequence(payload, "lookup_many results")),
        )
    if kind == "rollup":
        return RollUpResult("rollup", _knowledge(payload, _partition_rollup))
    if kind == "tree":
        return TreeResult("tree", _knowledge(payload, _tree_page))
    if kind == "flat":
        return FlatResult("flat", _flat_page(payload))
    if kind == "aggregate":
        count = _mapping(payload, "count")
        return AggregateResult(
            "aggregate", Count(CountKind(str(count["kind"])), int(count["value"]))
        )
    if kind == "report":
        report = _mapping(payload, "report result")
        wire = _mapping(report["wire"], "report wire value")
        notes = tuple(str(note) for note in _sequence(report["notes"], "report notes"))
        handle = report["renderer"]

        def renderer(format: str, color: bool, bar_size: int) -> str:
            return cast(str, _opened_call(handle.render, format, color, bar_size))

        return ReportResult(
            "report",
            replace(
                report_from_dict(wire, notes),
                tips=tuple(str(tip) for tip in _sequence(report["tips"], "report tips")),
                warnings=tuple(
                    str(warning) for warning in _sequence(report["warnings"], "report warnings")
                ),
                _renderer=renderer,
            ),
        )
    if kind == "diagnostics":
        return DiagnosticsResult("diagnostics", _diagnostics(payload))
    if kind == "limit":
        limit = _mapping(payload, "query limit")
        return LimitResult(
            "limit",
            projection=LimitedProjection(str(limit["projection"])),
            max_work=int(limit["max_work"]),
            rows_visited=int(limit["rows_visited"]),
        )
    if kind == "refused":
        refusal = _mapping(payload, "projection refusal")
        return RefusedResult(
            "refused",
            reason=RefusalReason(str(refusal["reason"])),
            path=Path(refusal["path"]) if refusal.get("path") is not None else None,
            attempted=int(refusal["attempted"]) if refusal.get("attempted") is not None else None,
            limit=int(refusal["limit"]) if refusal.get("limit") is not None else None,
        )
    raise TypeError(f"unknown native projection result kind {kind!r}")


def _read_response(value: object) -> ReadResponse:
    raw = _mapping(value, "read response")
    return ReadResponse(
        version=_version(raw["version"]),
        state=_state(raw["state"]),
        results=tuple(
            _projection_result(result) for result in _sequence(raw["results"], "projection results")
        ),
        work=_work(raw["work"]),
        change_cursor=_version(raw["change_cursor"]),
    )


def _impact(value: object) -> Impact:
    raw = _mapping(value, "impact")
    return Impact(
        domains=tuple(ImpactDomain(str(domain)) for domain in raw["domains"]),
        removed_subtrees=tuple(
            PortablePath._from_native(str(path)) for path in raw["removed_subtrees"]
        ),
        changed_paths=tuple(PortablePath._from_native(str(path)) for path in raw["changed_paths"]),
        ancestor_paths=tuple(
            PortablePath._from_native(str(path)) for path in raw["ancestor_paths"]
        ),
        all_dirty=bool(raw["all_dirty"]),
    )


def _control_identity(value: object) -> ControlIdentity:
    raw = _mapping(value, "control identity")
    return ControlIdentity(bytes=int(raw["bytes"]), fingerprint=int(raw["fingerprint"]))


def _refusal_reason(
    raw: dict[str, Any], key: str, kind: EffectiveChangeKind
) -> ControlRefusalReason | None:
    if kind is not EffectiveChangeKind.CONTROL_REFUSAL_UPDATED or raw[key] is None:
        return None
    return ControlRefusalReason(str(raw[key]))


def _effective_change(value: object) -> EffectiveChange:
    raw = _mapping(value, "effective change")
    kind = EffectiveChangeKind(str(raw["kind"]))
    return EffectiveChange(
        kind=kind,
        path=Path(raw["path"]),
        entry_kind=EntryKind(str(raw["entry_kind"])) if "entry_kind" in raw else None,
        attrs=_attrs(raw["attrs"]) if "attrs" in raw else None,
        previous_attrs=_attrs(raw["previous"]) if kind is EffectiveChangeKind.UPDATED else None,
        current_attrs=_attrs(raw["current"]) if kind is EffectiveChangeKind.UPDATED else None,
        previous_control=(
            _control_identity(raw["previous"])
            if kind is EffectiveChangeKind.CONTROL_UPDATED and raw["previous"] is not None
            else None
        ),
        current_control=(
            _control_identity(raw["current"])
            if kind is EffectiveChangeKind.CONTROL_UPDATED and raw["current"] is not None
            else None
        ),
        previous_refusal=_refusal_reason(raw, "previous", kind),
        current_refusal=_refusal_reason(raw, "current", kind),
        previous_ignored=(
            bool(raw["previous_ignored"]) if kind is EffectiveChangeKind.RECLASSIFIED else None
        ),
        current_ignored=(
            bool(raw["current_ignored"]) if kind is EffectiveChangeKind.RECLASSIFIED else None
        ),
        reason=(
            InvalidateReason(str(raw["reason"]))
            if kind is EffectiveChangeKind.INVALIDATED
            else None
        ),
    )


def _transition(value: object) -> StateTransition:
    raw = _mapping(value, "state transition")
    kind = StateTransitionKind(str(raw["kind"]))
    return StateTransition(
        kind=kind,
        path=Path(raw["path"]) if "path" in raw else None,
        previous_freshness=(
            Freshness(str(raw["previous"])) if kind is StateTransitionKind.FRESHNESS else None
        ),
        current_freshness=(
            Freshness(str(raw["current"])) if kind is StateTransitionKind.FRESHNESS else None
        ),
        previous_state=(
            _state(raw["previous"]) if kind is StateTransitionKind.INDEX_STATE else None
        ),
        current_state=(_state(raw["current"]) if kind is StateTransitionKind.INDEX_STATE else None),
    )


def _commit(value: object) -> Commit:
    raw = _mapping(value, "commit")
    return Commit(
        sequence=int(raw["sequence"]),
        changes=tuple(
            _effective_change(change) for change in _sequence(raw["changes"], "effective changes")
        ),
        impact=_impact(raw["impact"]),
        state=tuple(
            _transition(transition) for transition in _sequence(raw["state"], "state transitions")
        ),
        work=_work(raw["work"]),
    )


def _change_poll(value: object) -> ChangePoll:
    raw = _mapping(value, "change poll")
    outcome = _mapping(raw["outcome"], "change outcome")
    kind = ChangeOutcomeKind(str(outcome["kind"]))
    impact = outcome.get("impact")
    first_version = outcome.get("first_version")
    last_version = outcome.get("last_version")
    commit_count = outcome.get("commit_count")
    return ChangePoll(
        cursor=_version(raw["cursor"]),
        version=_version(raw["version"]),
        head_version=_version(raw["head_version"]),
        state=_state(raw["state"]),
        outcome=ChangeOutcome(
            kind=kind,
            commits=tuple(
                _commit(commit)
                for commit in _sequence(outcome.get("commits", []), "change commits")
            ),
            impact=_impact(impact) if impact is not None else None,
            first_version=_version(first_version) if first_version is not None else None,
            last_version=_version(last_version) if last_version is not None else None,
            commit_count=int(commit_count) if commit_count is not None else None,
        ),
        work=_work(raw["work"]),
    )


def _refresh_receipt(value: object) -> RefreshReceipt:
    raw = _mapping(value, "refresh receipt")
    return RefreshReceipt(
        after=_version(raw["after"]),
        version=_version(raw["version"]),
        state=_state(raw["state"]),
        accepted=tuple(Path(path) for path in raw["accepted"]),
        rejected=tuple(
            RejectedRefreshPath(Path(item["path"]), RefreshRejection(str(item["reason"])))
            for item in (
                _mapping(rejected, "rejected refresh path")
                for rejected in _sequence(raw["rejected"], "rejected refresh paths")
            )
        ),
        impact=_impact(raw["impact"]),
        work=_work(raw["work"]),
        issues=tuple(_issue(issue) for issue in _sequence(raw["issues"], "refresh issues")),
        omitted_issues=int(raw["omitted_issues"]),
    )


def _version_wire(version: EngineVersion) -> dict[str, object]:
    return {
        "session": version.session,
        "sequence": version.sequence,
        "scope": {
            "max_depth": version.scope.max_depth,
            "follow_symlinks": version.scope.follow_symlinks,
            "one_filesystem": version.scope.one_filesystem,
            "hidden_fingerprint": version.scope.hidden_fingerprint,
            "population": version.scope.population,
            "control_fingerprint": version.scope.control_fingerprint,
            "exclude_special": version.scope.exclude_special,
        },
        "semantics": {
            "ignore_rules_fingerprint": version.semantics.ignore_rules_fingerprint,
            "type_rules_fingerprint": version.semantics.type_rules_fingerprint,
            "reducers_fingerprint": version.semantics.reducers_fingerprint,
        },
    }


def _page_wire(page: Page) -> dict[str, int]:
    return {"limit": page.limit, "max_work": page.max_work}


def _filter_wire(filt: Filter) -> dict[str, object]:
    return _filter_wire_fields(filt)


def _entry_path_wire(path: PortablePath | os.PathLike[str] | str) -> dict[str, object]:
    raw = cast(object, path)
    if isinstance(raw, PortablePath):
        return {"portable": str(raw)}
    if isinstance(raw, (Path, str)):
        return {"native": raw}
    if isinstance(raw, os.PathLike):
        fspath: object = os.fspath(cast(os.PathLike[Any], raw))
        if isinstance(fspath, str):
            return {"native": fspath}
        raise TypeError(f"path must resolve to str, got {type(fspath).__name__}")
    raise TypeError(f"path must be PortablePath, PathLike, or str, got {type(raw).__name__}")


def _projection_wire(projection: object) -> dict[str, object]:
    if isinstance(projection, Lookup):
        return {
            "kind": "lookup",
            "path": _entry_path_wire(projection.path),
            "include_ignored_from": projection.include_ignored_from,
        }
    if isinstance(projection, LookupMany):
        return {
            "kind": "lookup_many",
            "paths": [_entry_path_wire(path) for path in projection.paths],
            "shape": projection.shape.value,
        }
    if isinstance(projection, DirectoryRollUp):
        return {"kind": "rollup", "path": _entry_path_wire(projection.path)}
    if isinstance(projection, Tree):
        return {
            "kind": "tree",
            "path": _entry_path_wire(projection.path),
            "depth": projection.depth.value
            if isinstance(projection.depth, Bound)
            else projection.depth,
            "include_ignored": projection.include_ignored,
            "include_ignored_from": projection.include_ignored_from,
            "page": _page_wire(projection.page),
        }
    if isinstance(projection, Flat):
        return {
            "kind": "flat",
            "filter": _filter_wire(projection.filter),
            "shape": projection.shape.value,
            "page": _page_wire(projection.page),
        }
    if isinstance(projection, Aggregate):
        return {
            "kind": "aggregate",
            "filter": _filter_wire(projection.filter),
            "count_cap": projection.count_cap,
            "max_work": projection.max_work,
        }
    if isinstance(projection, ReportProjection):
        query = _query_kwargs(projection.query)
        return {
            "kind": "report",
            "request": {
                "selection": query["selection"],
                "views": query["views"],
                "words_per_page": query["words_per_page"],
                "format": query["format"],
                "generated_at_ns": _epoch_nanos(projection.generated_at),
                "max_work": projection.max_work,
            },
        }
    if isinstance(projection, Continue):
        return {
            "kind": "continue",
            "continuation": {
                "session": projection.continuation.session,
                "ordinal": projection.continuation.ordinal,
            },
            "page": _page_wire(projection.page),
            "on_moved": projection.on_moved.value,
        }
    if isinstance(projection, Diagnostics):
        return {"kind": "diagnostics"}
    raise TypeError(f"unsupported projection type: {type(projection).__name__}")


def _opened_call(function: Callable[..., Any], /, *args: object, **kwargs: object) -> Any:
    try:
        return function(*args, **kwargs)
    except _native.PanicException as error:
        # PyO3 makes a panic a `BaseException` so a broad handler cannot swallow a bug.
        # Here it is an `OpenedIndexError` instead: the root fails closed after a panic
        # that could leave it inconsistent, so nothing inconsistent is served, and a
        # caller's per-root `except OpenedIndexError` handles it as it handles a poisoned
        # root's later calls (fdu-e0dm).
        raise OpenedIndexPanicError(str(error)) from error
    except _native.OpenedIndexClosedError as error:
        raise OpenedIndexClosedError(str(error)) from error
    except _native.OpenedIndexStoppedError as error:
        raise OpenedIndexStoppedError(str(error)) from error
    except _native.VersionUnavailableError as error:
        raise VersionUnavailableError(str(error)) from error
    except _native.ContinuationUnavailableError as error:
        raise ContinuationUnavailableError(str(error)) from error
    except _native.ChangeCursorUnavailableError as error:
        raise ChangeCursorUnavailableError(str(error)) from error
    except _native.OpenedIndexLimitError as error:
        raise OpenedIndexLimitError(str(error)) from error
    except _native.OpenedIndexError as error:
        raise OpenedIndexError(str(error)) from error
    except OSError as error:
        raise FilesystemError(error.errno, error.strerror, error.filename) from error
    except ValueError as error:
        raise InvalidArgumentError(str(error)) from error
    except OverflowError as error:
        # Raised while converting an integer the native side cannot represent, such as a
        # negative id in a hand-built `EngineVersion` or `Continuation`: an argument error.
        raise InvalidArgumentError(str(error)) from error
    except RuntimeError as error:
        # Any other operational failure of an accepted call, as `_call` maps it: without
        # this arm it escaped as a bare `RuntimeError` that `except OpenedIndexError`,
        # the documented recovery pattern, does not catch.
        raise OpenedIndexError(str(error)) from error


class ChangeCancel:
    """Ends a blocked :meth:`OpenedIndex.changes` call without closing the root.

    Pass one as ``changes(..., cancel=handle)`` and call :meth:`cancel` from any thread:
    the poll stops waiting and returns ``ChangeOutcomeKind.IDLE`` with its cursor
    unmoved, as a timeout would, while the root, its other waiters, and later polls are
    unaffected. An async bridge cancels the poll of a cancelled task this way instead of
    waiting out the timeout or closing the root for every alias::

        cancel = opened.ChangeCancel()
        waiting = loop.run_in_executor(
            None, lambda: index.changes(cursor, timeout=30.0, cancel=cancel)
        )
        try:
            poll = await waiting
        except asyncio.CancelledError:
            cancel.cancel()
            raise

    A cancel ends waiting, never an answer: a poll still returns commits that are already
    retained. A handle stays cancelled, so a cancel issued before the poll starts is not
    lost and every later poll given the handle returns without waiting; use one per poll.
    """

    __slots__ = ("_native",)

    def __init__(self) -> None:
        self._native = _native.ChangeCancel()

    def cancel(self) -> None:
        """Stop every poll waiting with this handle, and every later one, from waiting."""

        self._native.cancel()

    @property
    def is_cancelled(self) -> bool:
        """Whether :meth:`cancel` has been called.

        A property, as the Rust ``is_cancelled`` and :attr:`ControlObservation.is_complete`
        are named, not ``asyncio.Future.cancelled()``'s method.
        """

        return self._native.is_cancelled

    def __repr__(self) -> str:
        return f"ChangeCancel(is_cancelled={self.is_cancelled})"


class OpenedIndex:
    """Synchronous, long-lived inventory over one filesystem root.

    Native open, read/state, change polling, refresh, prioritization, and close release
    the GIL. Report serialization and Python result conversion run with it held. These
    methods remain synchronous: async applications should adapt them with their own
    executor policy so the application owns task lifetime and shutdown.

    Every failure of an accepted call raises ``OpenedIndexError`` or one of its
    subclasses, a panic inside the native engine on the calling thread included: it raises
    :class:`OpenedIndexPanicError` with the panic's message, chained from PyO3's
    ``PanicException``. A panic while the engine held its index write lock also poisons
    the root: every later operation on it raises ``OpenedIndexError``, and so does
    ``close()``, which still cancels and joins the root's work before reporting the poison.
    """

    __slots__ = ("_native",)

    def __init__(self, native: _native.OpenedIndex) -> None:
        self._native = native

    @classmethod
    def open(
        cls,
        root: str | Path,
        options: OpenedOptions | None = None,
    ) -> OpenedIndex:
        """Open ``root`` and begin progressive discovery."""

        selected = options if options is not None else OpenedOptions()
        native = _opened_call(
            _native.OpenedIndex.open,
            root,
            batch_size=selected.batch_size,
            follow_symlinks=selected.follow_symlinks,
            one_filesystem=selected.one_filesystem,
            prune_hidden=selected.prune_hidden,
            hidden_allow=list(selected.hidden_allow),
            exclude_special=selected.exclude_special,
            max_files=selected.max_files,
            observe=selected.observe,
            journal_capacity_bytes=selected.journal_capacity_bytes,
            type_rules=selected.type_rules,
            control_budget=_bound(selected.control_budget),
            control_line_limit=_bound(selected.control_line_limit),
        )
        return cls(cast(_native.OpenedIndex, native))

    def read(
        self,
        *projections: Projection,
        expected: EngineVersion | None = None,
    ) -> ReadResponse:
        """Return all requested projections from one coherent committed boundary.

        The call raises only for an invalid request, a closed root, or an ``expected``
        version the root no longer holds. A projection that cannot answer at that version
        -- a ``Tree`` or ``DirectoryRollUp`` of a path that is not a directory, a page
        whose continuation is too large to keep, or a ``Continue`` whose continuation was
        consumed or evicted -- returns a :class:`RefusedResult` in its own position, and
        every other projection still answers.
        """

        if len(projections) > MAX_READ_PROJECTIONS:
            raise OpenedIndexLimitError(
                f"read request contains {len(projections)} projections; limit is {MAX_READ_PROJECTIONS}"
            )
        raw = _opened_call(
            self._native.read,
            [_projection_wire(projection) for projection in projections],
            expected=_version_wire(expected) if expected is not None else None,
        )
        return _read_response(raw)

    def state(self) -> ReadResponse:
        """Return the current version and state without a variable-size projection."""

        return _read_response(_opened_call(self._native.state))

    def changes(
        self,
        after: EngineVersion,
        *,
        timeout: float = 0.0,
        cancel: ChangeCancel | None = None,
        max_commits: int | None = None,
        detail: ChangeDetail = ChangeDetail.COMMITS,
    ) -> ChangePoll:
        """Wait up to ``timeout`` seconds for commits or folded impact after ``after``.

        With ``max_commits``, at most that many retained commits are included per call and
        ``cursor``, ``version``, and ``state`` reflect the exact last included commit while
        ``head_version`` reports the live index head. With ``detail=ChangeDetail.IMPACT``,
        impacts are folded in place without cloning commit bodies.

        With ``cancel``, the wait also ends, idle and with its cursor unmoved, when that
        :class:`ChangeCancel` is cancelled from another thread; see that class.
        """

        if not math.isfinite(timeout) or timeout < 0:
            raise ValueError("timeout must be finite and non-negative")
        timeout_ms = math.ceil(timeout * 1_000)
        if timeout_ms > 2**64 - 1:
            raise ValueError("timeout is too large")
        if max_commits is not None:
            raw_max = cast(object, max_commits)
            if isinstance(raw_max, bool) or not isinstance(raw_max, int):
                raise TypeError("max_commits must be a positive int or None")
            if raw_max <= 0 or raw_max > 2**32 - 1:
                raise ValueError("max_commits must be between 1 and 2**32 - 1")
        if not isinstance(cast(object, detail), ChangeDetail):
            raise TypeError("detail must be a ChangeDetail")
        return _change_poll(
            _opened_call(
                self._native.changes,
                _version_wire(after),
                timeout_ms=timeout_ms,
                cancel=cancel._native if cancel is not None else None,
                max_commits=max_commits,
                detail=detail.value,
            )
        )

    def refresh(self, paths: Sequence[PortablePath | str | os.PathLike[str]]) -> RefreshReceipt:
        """Verify a bounded path set and return one coherent interval receipt."""

        if isinstance(paths, (str, Path, os.PathLike)):
            raise TypeError("refresh takes a sequence of paths; wrap one path in a tuple")
        if len(paths) > MAX_REFRESH_PATHS:
            raise OpenedIndexLimitError(
                f"refresh request contains {len(paths)} paths; limit is {MAX_REFRESH_PATHS}"
            )
        return _refresh_receipt(
            _opened_call(self._native.refresh, [_entry_path_wire(path) for path in paths])
        )

    def prioritize(self, paths: Sequence[PortablePath | str | os.PathLike[str]]) -> None:
        """Move pending progressive discovery toward a bounded path set.

        Each call replaces the whole priority set rather than adding to it: the paths an
        earlier call named stop being prioritized, and an empty sequence clears the set.
        One call takes at most :data:`MAX_PRIORITY_PATHS` (64) paths, and more raises
        :class:`OpenedIndexLimitError` rather than being truncated, so a longer list cannot
        be chunked across calls: only the last chunk would count. A prioritized path pulls
        its ancestors and its whole pending subtree ahead of other work.
        """

        if isinstance(paths, (str, Path, os.PathLike)):
            raise TypeError("prioritize takes a sequence of paths; wrap one path in a tuple")
        if len(paths) > MAX_PRIORITY_PATHS:
            raise OpenedIndexLimitError(
                f"priority request contains {len(paths)} paths; limit is {MAX_PRIORITY_PATHS}"
            )
        _opened_call(self._native.prioritize, [_entry_path_wire(path) for path in paths])

    def close(self) -> None:
        """Cancel and join all work owned by this shared opened root."""

        _opened_call(self._native.close)

    def __enter__(self) -> OpenedIndex:
        return self

    def __exit__(
        self,
        _exception_type: type[BaseException] | None,
        _exception: BaseException | None,
        _traceback: TracebackType | None,
    ) -> bool:
        self.close()
        return False
