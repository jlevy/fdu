"""Typed facade over the private native extension."""

from __future__ import annotations

import json
import os
from collections.abc import Iterator, Sequence
from dataclasses import replace
from datetime import UTC, datetime
from pathlib import Path
from types import TracebackType
from typing import Any, Literal, cast

from . import _native
from ._models import (
    AnalysisOptions,
    Bound,
    CachePolicy,
    CacheScope,
    CacheStatus,
    Change,
    ChangeKind,
    ChangeSet,
    Child,
    ClearSummary,
    DirectoryMetricBasis,
    EntryKind,
    ExtensionLevel,
    ExtractionLimits,
    Filter,
    Format,
    Freshness,
    GraphExportReport,
    IgnoredEntries,
    NamePredicateKind,
    Provenance,
    Query,
    RefreshResult,
    Report,
    RollUp,
    ScanOptions,
    SnapshotClear,
    SortKey,
    Status,
    TimeBasis,
    WatchOptions,
    _wire_path,
    cache_status_from_dict,
    provenance_from_dict,
    report_from_dict,
    rollup_from_dict,
    status_from_dict,
)

#: Named so the arithmetic in `_epoch_nanos` reads as units rather than as digits.
_SECONDS_PER_DAY = 86_400
_NANOS_PER_SECOND = 1_000_000_000
_NANOS_PER_MICROSECOND = 1_000
_EPOCH = datetime(1970, 1, 1, tzinfo=UTC)
_MISSING = object()


def _json_error(message: str, document: str, position: int) -> json.JSONDecodeError:
    return json.JSONDecodeError(message, document, position)


def _loads_json(document: str) -> Any:
    """Decode native JSON, falling back to an iterative container parser for deep trees."""

    try:
        return json.loads(document)
    except RecursionError:
        pass

    decoder = json.JSONDecoder()
    length = len(document)
    position: int = 0
    root: object = _MISSING
    # Each frame is [container, state, pending map key]. Advancing the parent before
    # pushing a child keeps completion iterative: closing a child needs only a pop.
    stack: list[list[object]] = []

    def whitespace(at: int) -> int:
        while at < length and document[at] in " \t\r\n":
            at += 1
        return at

    def attach(value: object) -> None:
        nonlocal root
        if not stack:
            if root is not _MISSING:
                raise _json_error("Extra data", document, position)
            root = value
            return
        container, state, key = stack[-1]
        if isinstance(container, list):
            if state != "array-value":
                raise _json_error("Expecting ',' delimiter", document, position)
            cast(list[object], container).append(value)
            stack[-1][1] = "array-comma"
        else:
            if state != "map-value" or not isinstance(key, str):
                raise _json_error("Expecting property value", document, position)
            cast(dict[str, object], container)[key] = value
            stack[-1][1] = "map-comma"
            stack[-1][2] = None

    def value(at: int) -> int:
        if at >= length:
            raise _json_error("Expecting value", document, at)
        token = document[at]
        if token == "{":
            container: dict[str, object] = {}
            attach(container)
            stack.append([container, "map-first", None])
            return at + 1
        if token == "[":
            sequence: list[object] = []
            attach(sequence)
            stack.append([sequence, "array-first", None])
            return at + 1
        parsed, raw_end = decoder.raw_decode(document, at)
        end = int(raw_end)
        if isinstance(parsed, (dict, list)):
            raise _json_error("Unexpected container", document, at)
        attach(parsed)
        return end

    while True:
        position = whitespace(position)
        if not stack:
            if root is _MISSING:
                position = value(position)
                continue
            if position != length:
                raise _json_error("Extra data", document, position)
            return root

        container, state, _key = stack[-1]
        if isinstance(container, list):
            if state in ("array-first", "array-value"):
                if state == "array-first" and position < length and document[position] == "]":
                    stack.pop()
                    position += 1
                else:
                    stack[-1][1] = "array-value"
                    position = value(position)
            else:
                if position >= length or document[position] not in ",]":
                    raise _json_error("Expecting ',' delimiter", document, position)
                if document[position] == "]":
                    stack.pop()
                else:
                    stack[-1][1] = "array-value"
                position += 1
            continue

        if state in ("map-first", "map-key"):
            if state == "map-first" and position < length and document[position] == "}":
                stack.pop()
                position += 1
                continue
            if position >= length or document[position] != '"':
                raise _json_error(
                    "Expecting property name enclosed in double quotes", document, position
                )
            try:
                key, raw_position = decoder.raw_decode(document, position)
                position = int(raw_position)
            except json.JSONDecodeError as error:
                raise _json_error(
                    "Expecting property name enclosed in double quotes", document, position
                ) from error
            if not isinstance(key, str):
                raise _json_error(
                    "Expecting property name enclosed in double quotes", document, position
                )
            stack[-1][2] = key
            position = whitespace(position)
            if position >= length or document[position] != ":":
                raise _json_error("Expecting ':' delimiter", document, position)
            stack[-1][1] = "map-value"
            position += 1
        elif state == "map-value":
            position = value(position)
        else:
            if position >= length or document[position] not in ",}":
                raise _json_error("Expecting ',' delimiter", document, position)
            if document[position] == "}":
                stack.pop()
            else:
                stack[-1][1] = "map-key"
            position += 1


def _loads_object(document: str) -> dict[str, Any]:
    value = _loads_json(document)
    if not isinstance(value, dict):
        raise TypeError("native JSON report must be an object")
    return cast(dict[str, Any], value)


class FduError(RuntimeError):
    """Base class for public fdu API errors."""


class InvalidArgumentError(FduError, ValueError):
    """A public option or query is invalid.

    Every cause is the shape of the call itself, so the same call fails the same way every
    time. What an index holds never raises it: an ``OpenedIndex.read`` whose ``Tree`` or
    ``DirectoryRollUp`` names a path that is not a directory returns a ``RefusedResult``
    for that projection, and the rest of the read answers.
    """


class PortablePath(str):
    """Validated canonical POSIX-relative portable path.

    Distinct from a literal native ``str`` or ``Path``: percent-escapes ``%`` as ``%25``,
    backslashes as ``%5C``, and undecodable bytes as uppercase ``%XX``. Passing a
    ``PortablePath`` into opened-root projections, ``refresh``, or ``prioritize`` selects
    the exact entry that portable path names without ever aliasing a distinct file whose
    native name contains literal ``%25`` or ``%5C``.
    """

    __slots__ = ()

    def __new__(cls, value: str) -> PortablePath:
        raw = cast(object, value)
        if not isinstance(raw, str):
            raise TypeError("PortablePath requires a str")
        if isinstance(raw, PortablePath):
            return raw
        try:
            canonical = _native.parse_portable_path(raw)
        except ValueError as error:
            raise InvalidArgumentError(str(error)) from error
        return super().__new__(cls, canonical)

    @classmethod
    def parse(cls, value: str) -> PortablePath:
        """Validate and construct a canonical ``PortablePath``."""

        return cls(value)

    @classmethod
    def _from_native(cls, value: str) -> PortablePath:
        """Wrap a canonical portable path already produced by ``fdu-core``."""

        return super().__new__(cls, value)

    def __repr__(self) -> str:
        return f"PortablePath({super().__repr__()})"


class PortablePathPrefix(str):
    """Validated canonical lexical prefix over portable paths."""

    __slots__ = ()

    def __new__(cls, value: str) -> PortablePathPrefix:
        raw = cast(object, value)
        if not isinstance(raw, str):
            raise TypeError("PortablePathPrefix requires a str")
        if isinstance(raw, PortablePathPrefix):
            return raw
        try:
            canonical = _native.parse_portable_path_prefix(raw)
        except ValueError as error:
            raise InvalidArgumentError(str(error)) from error
        return super().__new__(cls, canonical)

    @classmethod
    def parse(cls, value: str) -> PortablePathPrefix:
        """Validate and construct a canonical ``PortablePathPrefix``."""

        return cls(value)

    def __repr__(self) -> str:
        return f"PortablePathPrefix({super().__repr__()})"


class FilesystemError(OSError, FduError):
    """A filesystem failure that prevented an operation from producing a result.

    Reads the way the CLI reports the same failure, because it is the same failure::

        fdu: I/O error at missing: No such file or directory (os error 2)

    OSError's own rendering leads with ``[Errno None]`` for anything raised from the
    engine, since a Rust ``io::Error`` kind does not always carry an errno. That is worse
    than uninformative -- it states an error number that does not exist -- so the path and
    the reason are put first and the errno is shown only when there is one.
    """

    @property
    def path(self) -> Path | None:
        """The path whose operation failed, when the failure named one."""

        return Path(self.filename) if self.filename else None

    def __str__(self) -> str:
        # strerror already carries the operating system's own detail, so an errno
        # suffix would repeat it -- "No such file or directory (os error 2) (errno 2)".
        reason = self.strerror or "operation failed"
        if self.filename:
            return f"I/O error at {self.filename}: {reason}"
        return reason


def _bound(value: int | Bound | str | None) -> str | None:
    if value is None:
        return None
    return value.value if isinstance(value, Bound) else str(value)


def _when_split(value: datetime | int | str | None, name: str) -> tuple[str | None, int | None]:
    if value is None:
        return None, None
    raw = cast(object, value)
    if isinstance(raw, bool):
        raise InvalidArgumentError(
            f"invalid {name}: bool is not a valid nanosecond timestamp; pass an int, datetime, or str"
        )
    if isinstance(raw, int):
        if raw < -(2**63) or raw > 2**63 - 1:
            raise InvalidArgumentError(
                f"invalid {name}: nanosecond timestamp must fit in signed 64-bit integer range"
            )
        return None, raw
    if isinstance(raw, datetime):
        # The engine's time grammar requires an explicit UTC offset because it has no
        # time-zone database of its own. Python does, and a naive datetime means local
        # time (as in `datetime.timestamp()`), so resolve it here instead of handing
        # the native layer a timestamp it must reject.
        aware = raw.astimezone() if raw.tzinfo is None else raw
        return aware.isoformat(), None
    if isinstance(raw, str):
        return raw, None
    raise TypeError(f"{name} must be a datetime, int, str, or None")


def _entry_path_dict(path: PortablePath | Path | str) -> dict[str, object]:
    raw = cast(object, path)
    if isinstance(raw, PortablePath):
        return {"portable": str(raw)}
    if isinstance(raw, (Path, str)):
        return {"native": raw}
    raise TypeError(f"path must be PortablePath, Path, or str, got {type(raw).__name__}")


def _filter_wire_fields(filt: Filter) -> dict[str, object]:
    since_str, since_ns = _when_split(filt.since, "since")
    before_str, before_ns = _when_split(filt.before, "before")
    logical = [
        pred.value for pred in filt.names if pred.kind is NamePredicateKind.LOGICAL_EXTENSION
    ]
    terminal = [pred.value for pred in filt.names if pred.kind is NamePredicateKind.TERMINAL_SUFFIX]
    exact = [pred.value for pred in filt.names if pred.kind is NamePredicateKind.EXACT_NAME]
    return {
        "include": list(filt.include),
        "exclude": list(filt.exclude),
        "min_size": str(filt.min_size) if filt.min_size is not None else None,
        "max_size": str(filt.max_size) if filt.max_size is not None else None,
        "since": since_str,
        "since_ns": since_ns,
        "before": before_str,
        "before_ns": before_ns,
        "time": TimeBasis(filt.time).value if filt.time is not None else None,
        "kind": [kind.value for kind in filt.kinds],
        "size": filt.size.value,
        "ignored": filt.ignored.value if filt.ignored is not None else None,
        "subtree": _entry_path_dict(filt.subtree.path) if filt.subtree is not None else None,
        "subtree_include_self": filt.subtree.include_self if filt.subtree is not None else False,
        "path_prefix": str(filt.path_prefix) if filt.path_prefix is not None else None,
        "directory_metrics": (
            DirectoryMetricBasis(filt.directory_metrics).value
            if filt.directory_metrics is not None
            else None
        ),
        "ancestor_names": list(filt.ancestor_names),
        "logical_extensions": logical,
        "terminal_extensions": terminal,
        "exact_names": exact,
        "kind_ids": list(filt.kind_ids),
        "family_ids": list(filt.family_ids),
        "group_ids": list(filt.group_ids),
    }


def _call(function: Any, /, *args: object, **kwargs: object) -> Any:
    try:
        return function(*args, **kwargs)
    except OSError as error:
        raise FilesystemError(error.errno, error.strerror, error.filename) from error
    except ValueError as error:
        raise InvalidArgumentError(str(error)) from error
    except RuntimeError as error:
        raise FduError(str(error)) from error


def _query_kwargs(query: Query) -> dict[str, object]:
    selection = query.selection
    filt = selection.effective_filter()
    kwargs = _filter_wire_fields(filt)
    kwargs.update(
        {
            "views": (
                [query.views]
                if isinstance(query.views, str)
                else [view.value for view in query.views] or None
            ),
            "depth": _bound(selection.depth),
            "limit": _bound(selection.limit),
            "breadth": _bound(selection.breadth),
            "type_mix": _bound(selection.type_mix),
            "min_share": selection.min_share,
            "sort": SortKey(selection.sort).value if selection.sort is not None else None,
            "reverse": selection.reverse,
            "extension_level": ExtensionLevel(selection.extension_level).value,
            "include_ignored_from": selection.include_ignored_from,
            "words_per_page": query.words_per_page,
            "format": query.format.value,
        }
    )
    return kwargs


class Watch(Iterator[tuple[Change, ...]]):
    """Closable iterator of event-driven change batches.

    Each batch verifies the paths the backend's events name and their directories. A
    hard link made or removed moves the change time of every other name of the file,
    which no event names, and a link made outside the watched tree sends none at all, so
    those names keep their old change time until they are next read: under
    ``TimeBasis.MODIFIED`` no link moves a time.
    """

    __slots__ = ("_native",)

    def __init__(self, native: _native.Watch) -> None:
        self._native = native

    def __iter__(self) -> Watch:
        return self

    def __next__(self) -> tuple[Change, ...]:
        return tuple(_change(item) for item in next(self._native))

    def report(self) -> Report:
        """Snapshot the latest state applied by this query-bound session's iterator.

        Iteration verifies and applies pending changes and drives persistence. Reporting
        does not drain events or update the originating Index. The returned report is an
        immutable answer, so rendering it again preserves the same snapshot.

        Ages use this call's instant; the query's relative-time selection windows stay
        at the absolute bounds resolved when the watch began.
        """

        handle = _call(self._native.report)
        wire = _loads_object(_call(handle.render, "json", False))
        notes = tuple(_call(handle.notes))

        def renderer(format: str, color: bool, bar_size: int) -> str:
            # A snapshot: rendering twice gives the same answer, where re-reporting the
            # session would quietly give a newer one.
            return cast(str, _call(handle.render, format, color, bar_size))

        return replace(
            report_from_dict(wire, notes),
            tips=tuple(_call(handle.tips)),
            warnings=tuple(_call(handle.warnings)),
            _renderer=renderer,
        )

    def close(self) -> None:
        self._native.close()

    def __enter__(self) -> Watch:
        return self

    def __exit__(
        self,
        _exc_type: type[BaseException] | None,
        _exc_value: BaseException | None,
        _traceback: TracebackType | None,
    ) -> bool:
        self.close()
        return False


class Index:
    """A retained in-process index serving many structured queries."""

    __slots__ = ("_native",)

    def __init__(self, native: _native.Index) -> None:
        self._native = native

    @property
    def root(self) -> Path:
        return Path(self._native.root)

    @property
    def clock(self) -> int:
        return self._native.clock

    @property
    def freshness(self) -> Freshness:
        """Read the native inventory's freshness without constructing a report."""
        return Freshness(self._native.freshness)

    @property
    def status(self) -> Status:
        return status_from_dict(_call(self._native.status))

    def __len__(self) -> int:
        return len(self._native)

    def report(self, query: Query | None = None) -> Report:
        """A report answering `query` from the retained index, as of now.

        A snapshot. The index goes on changing underneath it -- that is what an index is
        for -- but the value returned does not, so `as_dict` and `render` are two
        serializations of one answer rather than two answers taken at different times.

        A read never widens what the index was opened with: ``View.CODE`` on an index
        opened without ``code`` analysis, or ``View.DOCUMENTS`` without ``words``, raises
        :class:`InvalidArgumentError` naming the analyzer, where :func:`report` would run it.
        """

        selected = query if query is not None else Query()
        handle = _call(self._native.report_handle, **_query_kwargs(selected))
        wire = _loads_object(_call(handle.render, "json", False))
        report = report_from_dict(wire, tuple(_call(handle.notes)))

        # Bound to the finished report, not to the query: re-projecting the index per
        # format would let one `Report` answer differently each time it was rendered
        # (fdu-4gno).
        def renderer(format: str, color: bool, bar_size: int) -> str:
            return cast(str, _call(handle.render, format, color, bar_size))

        return replace(
            report,
            tips=tuple(_call(handle.tips)),
            warnings=tuple(_call(handle.warnings)),
            _renderer=renderer,
        )

    def total(self) -> RollUp:
        raw = _call(self._native.total)
        provenance = raw["provenance"]
        return rollup_from_dict(
            raw, None if provenance is None else provenance_from_dict(provenance)
        )

    def rollup(self, path: str | Path) -> RollUp | None:
        raw = _call(self._native.rollup, path)
        if raw is None:
            return None
        provenance = raw["provenance"]
        return rollup_from_dict(
            raw, None if provenance is None else provenance_from_dict(provenance)
        )

    def children(self, path: str | Path = Path()) -> tuple[Child, ...] | None:
        raw = _call(self._native.children, path)
        if raw is None:
            return None
        return tuple(
            Child(
                name=str(item["name"]),
                kind=EntryKind(item["kind"]),
                rollup=(
                    rollup_from_dict(item["rollup"], provenance_from_dict(item["provenance"]))
                    if item.get("rollup") is not None
                    else None
                ),
                bytes=int(item["bytes"]) if item.get("bytes") is not None else None,
                allocated=(int(item["allocated"]) if item.get("allocated") is not None else None),
                mtime_ns=int(item["mtime_ns"]) if item.get("mtime_ns") is not None else None,
                provenance=provenance_from_dict(item["provenance"]),
            )
            for item in raw
        )

    def provenance(self, path: str | Path = Path()) -> Provenance | None:
        value = _call(self._native.provenance, path)
        return None if value is None else provenance_from_dict(value)

    def refresh(self) -> RefreshResult:
        """Reverify metadata and content, then persist according to this index's cache policy.

        An index opened with ``stale_ok=True`` cannot refresh or start a watch; reopen
        with ``stale_ok=False`` for filesystem verification and subsequent refresh.

        Under ``auto``, a later ``stale_ok=True`` open sees the refreshed facts. Partial
        scans preserve the complete snapshot and save only verified compatible content.
        """
        value = _call(self._native.refresh)
        return RefreshResult(
            inserted=int(value["inserted"]),
            updated=int(value["updated"]),
            removed=int(value["removed"]),
            unchanged=int(value["unchanged"]),
            stale=int(value["stale"]),
            clock=int(value["clock"]),
            status=status_from_dict(value),
        )

    def since(self, clock: int) -> ChangeSet:
        value = _call(self._native.since, clock)
        return ChangeSet(
            truncated=bool(value["truncated"]),
            clock=int(value["clock"]),
            changes=tuple(_change(item) for item in value["ops"]),
        )

    def watch(self, options: WatchOptions | None = None) -> Watch:
        """Watch an independent copy of this index under one fixed query.

        Iteration verifies and applies updates to the session; ``Watch.report()``
        snapshots its latest applied answer without draining events. The original index
        remains unchanged and stays usable after the watch closes.
        The watch continues under the scan's scope, so it
        observes ``.gitignore`` control state unless the index was opened with
        ``ScanOptions(read_controls=False)``. Iterating the feed persists verified
        changes under ``auto``; cache write failures warn without ending the feed.
        """

        selected = options if options is not None else WatchOptions()
        arguments = _query_kwargs(selected.query)
        arguments["interval"] = selected.interval
        native = _call(
            self._native.watch,
            **arguments,
        )
        return Watch(native)


def _change(value: dict[str, Any]) -> Change:
    raw_kind = str(value["op"])
    return Change(
        clock=int(value["clock"]),
        path=_wire_path(value),
        kind=ChangeKind(raw_kind),
        entry_kind=EntryKind(value["kind"]) if value.get("kind") is not None else None,
        bytes=int(value["bytes"]) if value.get("bytes") is not None else None,
        allocated=int(value["allocated"]) if value.get("allocated") is not None else None,
        mtime_ns=int(value["mtime_ns"]) if value.get("mtime_ns") is not None else None,
        changed_ns=int(value["changed_ns"]) if value.get("changed_ns") is not None else None,
        ignored=bool(value["ignored"]) if value.get("ignored") is not None else None,
        reason=str(value["reason"]) if value.get("reason") is not None else None,
    )


def open(
    root: str | Path,
    *,
    ignored: IgnoredEntries = IgnoredEntries.INCLUDE,
    cache: CachePolicy = CachePolicy.AUTO,
    stale_ok: bool = False,
    cache_dir: str | Path | None = None,
    scan: ScanOptions | None = None,
    analysis: AnalysisOptions | None = None,
) -> Index:
    """Open a root using the requested cache policy, then return a retained index.

    An opened index is its own later reader, so under ``CachePolicy.AUTO`` it reads and
    revalidates a usable snapshot and writes one back. ``stale_ok=True`` answers from the
    snapshot alone without touching the tree; such an index can be neither refreshed nor
    watched.

    The index observes ``.gitignore`` control state, as the engine's ``open`` does by
    default, and so does :func:`report`, so the two share one snapshot scope and each starts
    warm from the other's snapshot. ``ScanOptions(read_controls=False)`` turns observation
    off: that ``open`` reads no control file and keeps a snapshot of another scope. A
    scanning request treats a snapshot of the other scope as a miss and scans cold, and a
    ``stale_ok`` one, which never scans, raises :class:`FduError` naming the remedy.

    The index holds exactly the analyzers ``analysis`` names, for every read it serves; a
    content view does not add to them. Open with ``AnalysisOptions(analyze="code")`` to
    report ``View.CODE``, or ``"words"`` for ``View.DOCUMENTS``.
    """

    scan_options = scan if scan is not None else ScanOptions()
    analysis_options = analysis if analysis is not None else AnalysisOptions()
    native = _call(
        _native.open,
        root,
        cache=cache.value,
        stale_ok=stale_ok,
        cache_dir=cache_dir,
        max_depth=scan_options.max_depth,
        one_filesystem=scan_options.one_filesystem,
        read_controls=scan_options.read_controls,
        control_budget=_bound(scan_options.control_budget),
        control_line_limit=_bound(scan_options.control_line_limit),
        analyze=str(analysis_options.analyze),
        ignored=str(ignored),
        analysis_workers=analysis_options.workers,
    )
    return Index(native)


def scan(
    root: str | Path,
    *,
    ignored: IgnoredEntries = IgnoredEntries.INCLUDE,
    scan: ScanOptions | None = None,
    analysis: AnalysisOptions | None = None,
) -> Index:
    """Walk a root without reading or writing a snapshot cache.

    Like :func:`open`, it observes ``.gitignore`` control state unless
    ``ScanOptions(read_controls=False)`` turns it off, and holds exactly the analyzers
    ``analysis`` names.
    """

    scan_options = scan if scan is not None else ScanOptions()
    analysis_options = analysis if analysis is not None else AnalysisOptions()
    native = _call(
        _native.scan,
        root,
        max_depth=scan_options.max_depth,
        one_filesystem=scan_options.one_filesystem,
        read_controls=scan_options.read_controls,
        control_budget=_bound(scan_options.control_budget),
        control_line_limit=_bound(scan_options.control_line_limit),
        analyze=str(analysis_options.analyze),
        ignored=str(ignored),
        analysis_workers=analysis_options.workers,
    )
    return Index(native)


def report(
    root: str | os.PathLike[str] | Sequence[str | os.PathLike[str]],
    query: Query | None = None,
    *,
    cache: CachePolicy = CachePolicy.AUTO,
    stale_ok: bool = False,
    cache_dir: str | Path | None = None,
    scan: ScanOptions | None = None,
    analysis: AnalysisOptions | None = None,
) -> Report:
    """One report, retaining the least state the request needs.

    With ``stale_ok=False``, under ``CachePolicy.AUTO`` a metadata report neither reads
    nor writes the snapshot cache, and a content-analysis report uses it.
    ``CachePolicy.ON`` requests snapshot persistence for a complete fresh one-shot report
    too; ``stale_ok=True`` reads a usable snapshot without filesystem verification.

    This is the command line's one-shot contract. The planner retains the least native
    state the request needs. An eligible sole unfiltered metadata summary keeps aggregate
    and control state without a per-file index. Filters, analysis, or snapshot requirements
    can require a retained index. :func:`open` retains an index and caches according to
    policy; repeated queries can use Index or OpenedIndex according to their lifecycle
    and capability needs.

    A report observes ``.gitignore`` control state unless ``ScanOptions(read_controls=False)``
    turns it off: every summary, tree, extension, and file row then carries its ignored
    share, and ``Selection(ignored=...)`` can select one side. Turned off, rows carry
    ``ignored=None``, and a selection by ignored state raises
    :class:`InvalidArgumentError`. See :func:`open` for sharing a snapshot with an index.

    A content view requests the analysis it shows, as on the command line:
    ``Query(views=(View.CODE,))`` runs the ``code`` analyzer and ``View.DOCUMENTS`` the
    ``words`` analyzer, in union with ``analysis``. Other views read no file contents
    unless ``analysis`` names an analyzer.

    For one answer, use this Report API. Reuse an appropriate existing index or opened
    session when available. For repeated queries, choose Index for explicitly prepared,
    caller-refreshed state and its analysis/cache capabilities, or OpenedIndex for
    progressive discovery, bounded reads, and optional background observation.

    ``root`` is one directory, or a sequence of disjoint directories reported as one, as
    ``fdu docs src`` does: sizes, counts, rows, shares, and bounds are taken over all of
    them, once. A ``str`` or path-like value is one root, never a sequence of characters.
    Over several roots :attr:`Report.root` is ``None`` and :attr:`Report.roots` names each
    with its label; every path stays relative to its root, and rows, status errors, and
    ``.gitignore`` refusals carry the position of that root in ``roots``. A tree has a
    total and one tree per root. Each root's snapshot lives in ``cache_dir`` where one
    root's would. Roots that overlap, or an empty sequence, raise
    :class:`InvalidArgumentError`. :func:`open` and :func:`scan` take one root.
    """

    scan_options = scan if scan is not None else ScanOptions()
    analysis_options = analysis if analysis is not None else AnalysisOptions()
    selected = query if query is not None else Query()
    roots = _roots(root)
    handle = _call(
        _native.report_once,
        roots,
        cache=str(cache),
        stale_ok=stale_ok,
        cache_dir=cache_dir,
        max_depth=scan_options.max_depth,
        one_filesystem=scan_options.one_filesystem,
        read_controls=scan_options.read_controls,
        control_budget=_bound(scan_options.control_budget),
        control_line_limit=_bound(scan_options.control_line_limit),
        analyze=str(analysis_options.analyze),
        analysis_workers=analysis_options.workers,
        **_query_kwargs(selected),
    )
    return _report_from_handle(handle)


def _report_from_handle(handle: _native.OneShot) -> Report:
    wire = _loads_object(_call(handle.render, "json", False))
    parsed = report_from_dict(wire, tuple(_call(handle.notes)))

    def renderer(format: str, color: bool, bar_size: int) -> str:
        # The handle owns the finished report, so a second format costs no second walk.
        # Rebuilding it from the query would mean rescanning, which is the cost a one-shot
        # exists to avoid.
        return cast(str, _call(handle.render, format, color, bar_size))

    return replace(
        parsed,
        tips=tuple(_call(handle.tips)),
        warnings=tuple(_call(handle.warnings)),
        _renderer=renderer,
    )


class PreparedGraph:
    """One native inventory with ordinary reports and explicit graph file writers."""

    __slots__ = ("_inner",)

    def __init__(self, native: _native.PreparedGraph) -> None:
        self._inner = native

    @property
    def snapshot(self) -> str:
        """Opaque identity shared by the capture and every graph it emits."""
        return self._inner.snapshot

    def report(self) -> Report:
        """Read ordinary file rows and requested metrics from the complete capture."""
        return _report_from_handle(_call(self._inner.report_handle))

    def write_metadata(
        self,
        destination: str | os.PathLike[str],
        *,
        format: Literal["json", "jsonl", Format.JSON, Format.JSONL] = "jsonl",
    ) -> None:
        """Publish a new graph file with the captured directory and regular-file rows."""
        _call(self._inner.write_metadata, destination, format=str(format))

    def write_metadata_to(
        self,
        destination: Any,
        *,
        format: Literal["json", "jsonl", Format.JSON, Format.JSONL] = "jsonl",
    ) -> None:
        """Stream captured directory and regular-file metadata to a borrowed binary writable sink.

        ``destination`` must expose a callable binary ``write(bytes) -> int`` method (text
        streams are rejected). ``fdu`` borrows ``destination`` for the duration of the call,
        releases the GIL while formatting, flushes bounded chunks (at most 64 KiB each),
        handles short writes, refuses zero-byte writes, calls ``flush()`` when present, and
        never closes ``destination``.
        """
        sink_exc = _call(self._inner.write_metadata_to, destination, format=str(format))
        if sink_exc is not None:
            raise sink_exc

    def write_graph(
        self,
        destination: str | os.PathLike[str],
        *,
        format: Literal["json", "jsonl", Format.JSON, Format.JSONL] = "jsonl",
        include_structure: bool = True,
        include_metrics: bool = False,
        use_structure_cache: bool = False,
        languages: Sequence[str] | None = None,
        filter: Filter | None = None,
        schema: str | None = None,
        limits: ExtractionLimits | None = None,
    ) -> GraphExportReport:
        """Publish a graph file (`fdu.graph/1` or negotiated `fdu.graph/2`) with metadata,
        optional code structure, and optional single-pass per-file metrics.

        When ``include_structure`` is true (default), extracts declarations and written
        relationships for every supported dialect: ``python`` (``py``), ``javascript``
        (``js``), ``jsx``, ``typescript`` (``ts``), ``tsx``, ``rust`` (``rs``), and
        ``lean`` (``lean4``). Pass ``languages`` to filter to specific dialects; note
        that ``jsx`` and ``tsx`` are distinct from ``javascript`` and ``typescript``.
        Pass ``filter`` to narrow within the capture's retained facts (negotiating
        ``fdu.graph/2``), ``include_metrics=True`` on a capture prepared with content
        analysis enabled, or ``use_structure_cache=True`` to opt in to verified-read
        ``ContentUnit.STRUCTURE`` sidecar caching when caching is enabled on the capture.
        """
        if isinstance(languages, (str, bytes, bytearray)):
            raise TypeError("languages must be a sequence of language names, not str or bytes")
        if not include_structure and (
            languages is not None or limits is not None or use_structure_cache
        ):
            raise InvalidArgumentError(
                "languages, limits, and use_structure_cache cannot be set when include_structure=False"
            )
        lang_list = list(languages) if languages is not None else None
        if lang_list is not None and not lang_list:
            raise InvalidArgumentError("languages must not be empty")
        filter_wire = _filter_wire_fields(filter) if filter is not None else None
        values = _call(
            self._inner.write_graph,
            destination,
            format=str(format),
            include_structure=include_structure,
            include_metrics=include_metrics,
            use_structure_cache=use_structure_cache,
            languages=lang_list,
            filter=filter_wire,
            schema=schema,
            max_file_bytes=limits.max_file_bytes if limits is not None else None,
            max_entities_per_file=limits.max_entities_per_file if limits is not None else None,
            max_relations_per_file=limits.max_relations_per_file if limits is not None else None,
            max_total_files=limits.max_total_files if limits is not None else None,
            max_total_entities=limits.max_total_entities if limits is not None else None,
            max_total_relations=limits.max_total_relations if limits is not None else None,
        )
        return GraphExportReport(**values)

    def write_graph_to(
        self,
        destination: Any,
        *,
        format: Literal["json", "jsonl", Format.JSON, Format.JSONL] = "jsonl",
        include_structure: bool = True,
        include_metrics: bool = False,
        use_structure_cache: bool = False,
        languages: Sequence[str] | None = None,
        filter: Filter | None = None,
        schema: str | None = None,
        limits: ExtractionLimits | None = None,
    ) -> GraphExportReport:
        """Stream a graph (`fdu.graph/1` or negotiated `fdu.graph/2`) into a borrowed binary
        writable sink, returning the same :class:`GraphExportReport` as :meth:`write_graph`.

        ``destination`` must expose a callable binary ``write(bytes) -> int`` method (text
        streams are rejected). ``fdu`` releases the GIL during Rust extraction and formatting,
        writes bounded chunks (at most 64 KiB each) outside engine locks, retries short writes,
        refuses zero-byte or non-integer writes, calls ``flush()`` when present, joins
        extraction workers cleanly before re-raising sink exceptions, and never closes
        ``destination``.
        """
        if isinstance(languages, (str, bytes, bytearray)):
            raise TypeError("languages must be a sequence of language names, not str or bytes")
        if not include_structure and (
            languages is not None or limits is not None or use_structure_cache
        ):
            raise InvalidArgumentError(
                "languages, limits, and use_structure_cache cannot be set when include_structure=False"
            )
        lang_list = list(languages) if languages is not None else None
        if lang_list is not None and not lang_list:
            raise InvalidArgumentError("languages must not be empty")
        filter_wire = _filter_wire_fields(filter) if filter is not None else None
        values, sink_exc = _call(
            self._inner.write_graph_to,
            destination,
            format=str(format),
            include_structure=include_structure,
            include_metrics=include_metrics,
            use_structure_cache=use_structure_cache,
            languages=lang_list,
            filter=filter_wire,
            schema=schema,
            max_file_bytes=limits.max_file_bytes if limits is not None else None,
            max_entities_per_file=limits.max_entities_per_file if limits is not None else None,
            max_relations_per_file=limits.max_relations_per_file if limits is not None else None,
            max_total_files=limits.max_total_files if limits is not None else None,
            max_total_entities=limits.max_total_entities if limits is not None else None,
            max_total_relations=limits.max_total_relations if limits is not None else None,
        )
        if sink_exc is not None:
            raise sink_exc
        assert values is not None
        return GraphExportReport(**values)


def prepare_graph(
    root: str | os.PathLike[str] | Sequence[str | os.PathLike[str]],
    *,
    ignored: IgnoredEntries | None = None,
    filter: Filter | None = None,
    cache: CachePolicy = CachePolicy.AUTO,
    stale_ok: bool = False,
    cache_dir: str | os.PathLike[str] | None = None,
    scan: ScanOptions | None = None,
    analysis: AnalysisOptions | None = None,
) -> PreparedGraph:
    """Prepare the retained inventory of one or several disjoint roots for graph export.

    Scope, ``ignored``, ``filter``, and metric options use the ordinary report's
    vocabulary. Eligible restrictions such as ``ignored`` push into capture scope before
    analyzers run; export-time filters on :meth:`PreparedGraph.write_graph` may only
    narrow within this capture.
    """
    scan_options = scan if scan is not None else ScanOptions()
    analysis_options = analysis if analysis is not None else AnalysisOptions()
    filter_wire = _filter_wire_fields(filter) if filter is not None else None
    native = _call(
        _native.prepare_graph,
        _roots(root),
        cache=str(cache),
        stale_ok=stale_ok,
        cache_dir=cache_dir,
        max_depth=scan_options.max_depth,
        one_filesystem=scan_options.one_filesystem,
        read_controls=scan_options.read_controls,
        control_budget=_bound(scan_options.control_budget),
        control_line_limit=_bound(scan_options.control_line_limit),
        analyze=str(analysis_options.analyze),
        analysis_workers=analysis_options.workers,
        ignored=str(ignored) if ignored is not None else None,
        filter=filter_wire,
    )
    return PreparedGraph(native)


def capabilities() -> dict[str, Any]:
    """Return the engine's machine-readable capability descriptor (``fdu.capabilities/1``).

    Generated from the exact same ``fdu-core`` declarations as ``fdu --capabilities
    --format json`` without scanning any filesystem path.
    """
    return _loads_object(_call(_native.capabilities))


def _roots(root: object) -> list[str | os.PathLike[str]]:
    """A report's roots as the native layer takes them: one path, or each of a sequence.

    ``str`` and path-like values are tested first, since a string is itself a sequence and
    would otherwise become one root per character. ``bytes`` is refused rather than read
    as either: the report names roots by text, as every path it prints is.
    """

    if isinstance(root, (str, os.PathLike)):
        return [cast("str | os.PathLike[str]", root)]
    if isinstance(root, (bytes, bytearray)) or not isinstance(root, Sequence):
        raise TypeError(
            "report root must be a str or os.PathLike, or a sequence of them, "
            f"not {type(root).__name__}"
        )
    roots: list[str | os.PathLike[str]] = []
    for item in cast("Sequence[object]", root):
        if not isinstance(item, (str, os.PathLike)):
            raise TypeError(
                f"each report root must be a str or os.PathLike, not {type(item).__name__}"
            )
        roots.append(cast("str | os.PathLike[str]", item))
    return roots


def watch_rule(at: datetime | int) -> str:
    """The rule that separates one watch repaint from the one before it.

    A watch run has no final answer and so no performance footer, which leaves consecutive
    text repaints with nothing between them. A blank line will not do -- that already
    separates two views inside one report -- so the rule carries the instant it was drawn.

    Takes nanoseconds since the epoch, which is what `Change.mtime_ns` already carries, so
    a caller repainting after a batch has the instant to hand without converting through
    anything. A `datetime` is accepted too and is exact to its own microsecond resolution.

    An aware `datetime` only: a naive one has no instant to render, and reading it as local
    time would silently move the rule by the machine's UTC offset while still printing `Z`.
    """

    return _call(_native.watch_rule, _epoch_nanos(at))


def _epoch_nanos(at: datetime | int) -> int:
    """Nanoseconds since the epoch, without a float in the path.

    `datetime.timestamp()` returns a float, and at present-day magnitudes a float64 cannot
    resolve nanoseconds -- it quantizes to a few hundred of them, so `mtime_ns` round-tripped
    through one comes back a different instant. Integer arithmetic on the timedelta is exact
    to the microsecond a `datetime` actually holds.
    """

    if isinstance(at, int):
        return at
    if at.tzinfo is None or at.tzinfo.utcoffset(at) is None:
        raise InvalidArgumentError(
            "watch_rule needs an aware datetime or nanoseconds since the epoch; a naive "
            "datetime names no instant, and reading it as local time would move the rule "
            "while still printing UTC"
        )
    since_epoch = at - _EPOCH
    return (
        since_epoch.days * _SECONDS_PER_DAY + since_epoch.seconds
    ) * _NANOS_PER_SECOND + since_epoch.microseconds * _NANOS_PER_MICROSECOND


def render_cache_status(
    caches: Sequence[CacheStatus | Path | str],
    format: Format = Format.TEXT,
    *,
    scope: CacheScope,
    color: bool = False,
) -> str:
    """Render cache files exactly as ``fdu --cache-status`` prints them.

    The same renderer the CLI uses, in every format, so a caller can print what fdu prints
    instead of inventing a layout that will drift from it.

    `scope` is the request the files answer: `ROOT` for one root's `cache_status`, `ALL`
    for `list_caches`. It is required because it decides which command the text names for
    reclaiming stale snapshots, and naming the wrong one would send a caller to clear more,
    or less, than it asked about.

    `color` applies the CLI's human cache-status styling. Machine formats ignore it.

    Named for the files rather than for the values: each entry is only a way of naming a
    cache file, and the file is **re-read at render time**. Passing a :class:`CacheStatus`
    obtained earlier therefore renders what that file says now, not the fields the value
    carries -- a status held across a `clear_cache` renders as no snapshots at all. That
    keeps one definition of what a status is, and means a caller cannot hand the renderer a
    status the engine never produced, but it is I/O rather than formatting and the name says
    so (fdu-bogi).
    """

    paths = [str(cache.path) if isinstance(cache, CacheStatus) else str(cache) for cache in caches]
    return cast(
        str,
        _call(_native.render_cache_status, paths, str(CacheScope(scope)), str(format), color),
    )


def cache_path(root: str | Path, *, cache_dir: str | Path | None = None) -> Path | None:
    value = _call(_native.cache_path, root, cache_dir=cache_dir)
    return None if value is None else Path(value)


def cache_directory(*, cache_dir: str | Path | None = None) -> Path | None:
    """Resolve the cache destination without requiring a scan root."""
    value = _call(_native.cache_directory, cache_dir=cache_dir)
    return None if value is None else Path(value)


def cache_status(root: str | Path, *, cache_dir: str | Path | None = None) -> CacheStatus | None:
    value = _call(_native.cache_status, root, cache_dir=cache_dir)
    return None if value is None else cache_status_from_dict(value)


def list_caches(*, cache_dir: str | Path | None = None) -> tuple[CacheStatus, ...]:
    return tuple(
        cache_status_from_dict(value) for value in _call(_native.list_caches, cache_dir=cache_dir)
    )


def clear_cache(root: str | Path, *, cache_dir: str | Path | None = None) -> bool:
    """Remove a root's snapshot; use :func:`clear_snapshot` to also see unreadable sidecars."""
    return bool(_call(_native.clear_cache, root, cache_dir=cache_dir))


def clear_snapshot(root: str | Path, *, cache_dir: str | Path | None = None) -> SnapshotClear:
    """Remove a root's snapshot and identify sidecars left because fdu could not read them."""
    cleared = _call(_native.clear_snapshot, root, cache_dir=cache_dir)
    return SnapshotClear(
        removed=bool(cleared["removed"]), left=tuple(Path(path) for path in cleared["left"])
    )


def clear_all_caches(*, cache_dir: str | Path | None = None) -> ClearSummary:
    """Remove every fdu snapshot, and the files fdu left behind; return what went.

    A file that is not one of fdu's stays, and `list_caches` reports it as
    `CacheState.UNRECOGNIZED`. A leftover is reclaimed only under the rules on
    `LeftoverKind`, so a staging file a running writer may still hold survives and is still
    listed as `CacheState.LEFTOVER`.
    """
    summary = _call(_native.clear_all_caches, cache_dir=cache_dir)
    return ClearSummary(snapshots=int(summary["snapshots"]), leftovers=int(summary["leftovers"]))
