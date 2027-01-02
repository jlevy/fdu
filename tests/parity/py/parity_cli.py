"""fdu's command line, served entirely by the public Python package.

This is the instrument *and* the measurement. It exists so the golden corpus can be
replayed against the Python API rather than the Rust binary, and every session that
still produces fdu's bytes is a claim the binding holds. It is deliberately not a
wrapper around the binary, which would test nothing.

Two properties it inherits from the name it stands in for. Its diagnostics say ``fdu:``
rather than ``fdu-py:``, because the corpus pins those strings and it is impersonating
fdu rather than announcing itself. And it reimplements nothing the library owns: view
resolution, default derivation, ``full`` expansion, and every value grammar live behind
the API, and are called rather than copied. If any of those had to be reimplemented
here, that would be exactly the drift this harness exists to catch.

The one place it does announce itself is ``--version``, which names the surface. That
keeps the committed deviation file non-empty by construction: an empty parity diff means
the shim never ran, which is the failure mode a naive harness reports as success.

Mirrors ``crates/fdu/src/cli.rs`` function for function so a reader can check the
mapping by name.
"""

from __future__ import annotations

import sys
from datetime import UTC, datetime
from pathlib import Path
from typing import Literal, NoReturn

import fdu

PROGRAM = "fdu"

# Discovery surfaces the package does not carry: clap's own help rendering, two static
# documents that live in the binary, and the installer that writes one of them.
# Declining them is a decision, not an oversight, and any growth in this list is a
# regression worth arguing about.
DECLINED = frozenset({"--help", "-h", "--docs", "--skill", "--install-skill", "--agent-base"})


class UsageError(Exception):
    """A value the CLI grammar rejects; exit 2, like the binary."""


def fail(message: str, code: int = 2) -> NoReturn:
    print(f"{PROGRAM}: {message}", file=sys.stderr)
    raise SystemExit(code)


def parse_format(value: str) -> fdu.Format:
    try:
        return fdu.Format(value)
    except ValueError:
        known = ", ".join(f.value for f in fdu.Format)
        raise UsageError(f'invalid --format "{value}": expected one of {known}') from None


def parse_analysis(value: str) -> str:
    # The library owns this grammar, and AnalysisOptions takes the same comma list the
    # CLI does, so the value is passed through untouched: a new analyzer needs no change
    # here, and an invalid one is rejected by the library with the library's wording.
    return value


# The values earlier releases accepted, each refused with its replacement as the command
# line refuses it.
RETIRED_CACHE_POLICIES = {
    "only": "answering from the snapshot alone is now --stale-ok",
    "refresh": "removed; use on, which also writes after a one-shot report",
    "read-only": (
        "removed; auto no longer writes after a one-shot metadata report, and off reads nothing"
    ),
}


# The flags 0.6.0 renamed, each refused with its replacement as the command line refuses
# it. The package has no flags, so this vocabulary is the command line's alone.
RENAMED_FLAGS = {"--modified-since": "--since", "--modified-before": "--before"}


def parse_cache(value: str) -> fdu.CachePolicy:
    try:
        return fdu.CachePolicy(value)
    except ValueError:
        retired = RETIRED_CACHE_POLICIES.get(value.strip().lower())
        if retired is not None:
            raise UsageError(f'invalid --cache "{value}": {retired}') from None
        known = ", ".join(p.value for p in fdu.CachePolicy)
        raise UsageError(f'invalid --cache "{value}": expected one of {known}') from None


def parse_views(value: str) -> str:
    """Hand the spec over untouched.

    This used to split and filter empty tokens here, which quietly accepted
    ``--view tree,,types`` that the CLI rejects -- the shim disagreeing with the surface
    it stands in for. The library owns the list grammar, `full` expansion, and the
    default; the only correct move is to pass the string it was given.
    """

    return value


def parse_scope(value: str, flag: str) -> str:
    """Validate a cache scope against the vocabulary both surfaces share."""

    try:
        return str(fdu.CacheScope(value))
    except ValueError:
        known = " or ".join(scope.value for scope in fdu.CacheScope)
        raise UsageError(f'invalid {flag} "{value}": expected {known}') from None


def parse_size(value: str) -> fdu.SizeMetric:
    try:
        return fdu.SizeMetric(value)
    except ValueError:
        known = ", ".join(m.value for m in fdu.SizeMetric)
        raise UsageError(f'invalid --size "{value}": expected one of {known}') from None


def parse_time(value: str) -> fdu.TimeBasis:
    try:
        return fdu.TimeBasis(value)
    except ValueError:
        raise UsageError(f'invalid --time "{value}": expected one of changed, modified') from None


def parse_extension_level(value: str) -> fdu.ExtensionLevel:
    try:
        return fdu.ExtensionLevel(value)
    except ValueError:
        raise UsageError(
            f'invalid --extension-level "{value}": expected one of raw, logical, canonical'
        ) from None


def parse_sort(value: str) -> fdu.SortKey:
    """Hand the token to the library's sort grammar and print what it says.

    `SortKey` reads any value through the request model's grammar, so an unknown key, or
    one an earlier release spelled differently, is refused in the library's own sentence.
    That sentence names the package's parameters where the command line names its flags,
    which the parity artifact records as a difference of labels. This used to print a
    copy of the command line's sentence kept here, which recorded agreement the package
    had not produced.
    """

    try:
        return fdu.SortKey(value)
    except ValueError as error:
        raise UsageError(str(error)) from None


def parse_bound(value: str) -> fdu.Bound | int | str:
    """Pass the token through; the library owns the grammar and the wording.

    This used to validate here and say "expected a number or all", which is neither what
    the library says nor what the CLI says -- a third opinion invented by the shim. The
    only correct move is to hand the token over and let the one grammar reject it.
    """

    if value == "all":
        return fdu.Bound.ALL
    return value


class Args:
    """argv, decomposed along fdu's six axes."""

    def __init__(self) -> None:
        self.root: str | None = None
        #: Every PATH, in order; several report as one.
        self.roots: list[str] = []
        self.scan_depth: int | None = None
        self.one_filesystem = False
        self.gitignore_budget: str | None = None
        self.gitignore_line_limit: str | None = None
        self.no_gitignore = False
        self.ignored = fdu.IgnoredEntries.INCLUDE
        self.ignored_explicit = False
        self.include: list[str] = []
        self.exclude: list[str] = []
        self.min_size: str | None = None
        self.max_size: str | None = None
        self.since: str | None = None
        self.before: str | None = None
        self.time: fdu.TimeBasis | None = None
        self.kinds: list[fdu.EntryKind] = []
        self.subtree: str | None = None
        self.extension_level = fdu.ExtensionLevel.RAW
        self.depth: fdu.Bound | int | None = None
        self.limit: fdu.Bound | int | None = None
        self.breadth: fdu.Bound | int | None = None
        self.type_mix: fdu.Bound | int | str | None = None
        self.min_share: str | None = None
        self.full = False
        self.sort: fdu.SortKey | None = None
        self.reverse = False
        self.size = fdu.SizeMetric.ALLOCATED
        self.views: tuple[fdu.View, ...] | str = ()
        self.words_per_page = 250
        self.analyze = "none"
        self.analyze_explicit = False
        self.analysis_workers = 0
        self.analysis_workers_explicit = False
        self.format = fdu.Format.TEXT
        self.format_explicit = False
        self.extract: str | None = None
        self.graph_lang: str | None = None
        self.graph_metrics = False
        self.graph_max_file_bytes: int | None = None
        self.graph_max_files: int | None = None
        self.color = "auto"
        # Accepted for grammar parity only: the shim never draws, and neither does the
        # binary anywhere the parity harness runs it.
        self.progress = "auto"
        self.bar_size = 10
        self.quiet = False
        self.cache = fdu.CachePolicy.AUTO
        self.stale_ok = False
        self.cache_dir: str | None = None
        self.allow_partial = False
        self.watch = False
        self.interval = 2.0
        self.cache_status: str | None = None
        self.cache_clear: str | None = None
        self.version = False


# Flags taking a value, mapped to the Args attribute and the parser that validates it.
def parse_args(argv: list[str]) -> Args:
    args = Args()
    rest = list(argv)
    positional: list[str] = []

    def value_for(flag: str) -> str:
        if not rest:
            raise UsageError(f"a value is required for '{flag}' but none was supplied")
        return rest.pop(0)

    while rest:
        token = rest.pop(0)
        if token in DECLINED:
            raise SystemExit(_decline(token))
        # `--flag=value` and `--flag value` are both accepted, as clap accepts both.
        flag, separator, inline = token.partition("=")

        # Bound as defaults rather than captured: a closure over the loop variables
        # would read whatever the last iteration left behind, which happens to work
        # only because every call site runs inside the same iteration.
        def take(name: str = flag, value: str = inline, inlined: str = separator) -> str:
            return value if inlined else value_for(name)

        if token == "--":
            positional.extend(rest)
            break
        if not token.startswith("-"):
            positional.append(token)
        elif flag in ("--version", "-V"):
            args.version = True
        elif flag == "--scan-depth":
            args.scan_depth = int(take())
        elif flag == "--one-filesystem":
            args.one_filesystem = True
        elif flag == "--gitignore-budget":
            args.gitignore_budget = take()
        elif flag == "--gitignore-line-limit":
            args.gitignore_line_limit = take()
        elif flag == "--no-gitignore":
            args.no_gitignore = True
        elif flag == "--ignored":
            args.ignored = fdu.IgnoredEntries(take())
            args.ignored_explicit = True
        elif flag == "--include":
            args.include.append(take())
        elif flag == "--exclude":
            args.exclude.append(take())
        elif flag == "--min-size":
            args.min_size = take()
        elif flag == "--max-size":
            args.max_size = take()
        elif flag == "--subtree":
            args.subtree = take()
        elif flag == "--extension-level":
            args.extension_level = parse_extension_level(take())
        elif flag == "--since":
            args.since = take()
        elif flag == "--before":
            args.before = take()
        elif flag == "--time":
            args.time = parse_time(take())
        elif flag == "--kind":
            args.kinds = [fdu.EntryKind(k.strip()) for k in take().split(",") if k.strip()]
        elif flag in ("--depth", "-d"):
            args.depth = parse_bound(take())
        elif flag in ("--limit", "-n"):
            args.limit = parse_bound(take())
        elif flag == "--sort":
            args.sort = parse_sort(take())
        elif flag == "--reverse":
            args.reverse = True
        elif flag == "--size":
            args.size = parse_size(take())
        elif flag == "--view":
            args.views = parse_views(take())
        elif flag == "--words-per-page":
            args.words_per_page = int(take())
        elif flag == "--analyze":
            args.analyze = parse_analysis(take())
            args.analyze_explicit = True
        elif flag == "--workers":
            args.analysis_workers = int(take())
            args.analysis_workers_explicit = True
        elif flag == "--format":
            args.format = parse_format(take())
            args.format_explicit = True
        elif flag == "--tree":
            args.format = fdu.Format.TREE
            args.format_explicit = True
        elif flag == "--long":
            args.format = fdu.Format.LONG
            args.format_explicit = True
        elif flag == "--extract":
            value = take()
            if value not in ("graph", "metadata-graph"):
                raise UsageError(
                    f"invalid value '{value}' for '--extract <KIND>': expected graph or metadata-graph"
                )
            args.extract = value
        elif flag == "--graph-lang":
            args.graph_lang = take()
        elif flag == "--graph-metrics":
            args.graph_metrics = True
        elif flag == "--graph-max-file-bytes":
            args.graph_max_file_bytes = int(take())
        elif flag == "--graph-max-files":
            args.graph_max_files = int(take())
        elif flag == "--color":
            args.color = take()
        elif flag == "--progress":
            args.progress = take()
        elif flag == "--bar-size":
            args.bar_size = max(0, int(take()))
        elif flag in ("--quiet", "-q"):
            args.quiet = True
        elif flag == "--breadth":
            args.breadth = parse_bound(take())
        elif flag == "--type-mix":
            args.type_mix = parse_bound(take())
        elif flag == "--min-share":
            args.min_share = take()
        elif flag == "--full":
            args.full = True
        elif flag == "--cache-dir":
            args.cache_dir = take()
        elif flag == "--cache":
            args.cache = parse_cache(take())
        elif flag == "--stale-ok":
            args.stale_ok = True
        elif flag == "--allow-partial":
            args.allow_partial = True
        elif flag == "--watch":
            args.watch = True
        elif flag == "--interval":
            args.interval = _duration(take())
        elif flag == "--cache-status":
            args.cache_status = parse_scope(inline if separator else "root", flag)
        elif flag == "--cache-clear":
            args.cache_clear = parse_scope(inline if separator else "root", flag)
        elif flag in RENAMED_FLAGS:
            raise UsageError(
                f"{flag} was renamed {RENAMED_FLAGS[flag]} in 0.6.0, and the window reads "
                "change time unless --time=modified is given"
            )
        else:
            raise UsageError(f"unexpected argument '{token}' found")

    args.roots = positional
    args.root = positional[0] if positional else None
    return args


def one_path_for(args: Args, flag: str) -> None:
    """Refuse a second PATH for a flag that acts on one root, as the command line does."""

    if len(args.roots) > 1:
        raise UsageError(f"{flag} takes one PATH; {len(args.roots)} were given")


def _duration(value: str) -> float:
    units = {"ms": 0.001, "s": 1.0, "m": 60.0, "h": 3600.0}
    for suffix, scale in sorted(units.items(), key=lambda kv: -len(kv[0])):
        if value.endswith(suffix):
            return float(value[: -len(suffix)]) * scale
    return float(value)


def _decline(flag: str) -> int:
    # A declined surface says so on stderr and in one line. It must never look like
    # success, and it must never look like fdu's own output either.
    print(
        f"{PROGRAM}: {flag} is a discovery surface the Python package does not carry",
        file=sys.stderr,
    )
    return 2


def scan_options(args: Args) -> fdu.ScanOptions:
    return fdu.ScanOptions(
        max_depth=args.scan_depth,
        one_filesystem=args.one_filesystem,
        read_controls=not args.no_gitignore,
        control_budget=args.gitignore_budget,
        control_line_limit=args.gitignore_line_limit,
    )


def build_query(args: Args) -> fdu.Query:
    filt = fdu.Filter(
        include=tuple(args.include),
        exclude=tuple(args.exclude),
        min_size=args.min_size,
        max_size=args.max_size,
        size=args.size,
        since=args.since,
        before=args.before,
        time=args.time,
        kinds=tuple(args.kinds),
        ignored=args.ignored,
        subtree=(fdu.SubtreeScope.native(args.subtree) if args.subtree is not None else None),
        directory_metrics=fdu.DirectoryMetricBasis.SUBTREE,
    )
    selection = fdu.Selection(
        filter=filt,
        extension_level=args.extension_level,
        depth=args.depth if args.depth is not None else (fdu.Bound.ALL if args.full else None),
        limit=args.limit if args.limit is not None else (fdu.Bound.ALL if args.full else None),
        breadth=args.breadth
        if args.breadth is not None
        else (fdu.Bound.ALL if args.full else None),
        type_mix=args.type_mix,
        min_share=args.min_share if args.min_share is not None else ("0%" if args.full else None),
        sort=args.sort,
        reverse=args.reverse,
    )
    # An empty view tuple means "let the requested analyzers choose", which is the
    # library's own default derivation rather than a default spelled out here.
    return fdu.Query(
        views=args.views,
        selection=selection,
        words_per_page=args.words_per_page,
        format=args.format,
    )


def run_cache_lifecycle(args: Args) -> int:
    root = Path(args.root) if args.root else Path(".")

    if args.cache_clear is not None:
        if args.cache_clear == "all":
            directory = fdu.cache_directory(cache_dir=args.cache_dir)
            if directory is None:
                print("Cache already empty.")
            else:
                # Echoed before acting, so a destructive flag always says where it points.
                print(f"Cache directory: {directory}")
                removed = fdu.clear_all_caches(cache_dir=directory)
                if removed.snapshots == 0 and removed.leftovers == 0:
                    print("Cache already empty.")
                if removed.snapshots > 0:
                    noun = "snapshot" if removed.snapshots == 1 else "snapshots"
                    print(f"Cache cleared: {removed.snapshots} {noun}.")
                if removed.leftovers > 0:
                    noun = "file" if removed.leftovers == 1 else "files"
                    print(f"Also reclaimed: {removed.leftovers} {noun} fdu left behind.")
                remaining = fdu.list_caches(cache_dir=directory)
                left = sum(status.state is fdu.CacheState.UNRECOGNIZED for status in remaining)
                if left == 1:
                    print(
                        "Left in place: 1 file that is not an fdu snapshot; "
                        "fdu --cache-status=all lists it."
                    )
                elif left > 1:
                    print(
                        f"Left in place: {left} files that are not fdu snapshots; "
                        "fdu --cache-status=all lists them."
                    )
                staging = sum(status.state is fdu.CacheState.LEFTOVER for status in remaining)
                if staging > 0:
                    noun = "file" if staging == 1 else "files"
                    print(
                        f"Left in place: {staging} staging {noun} another fdu may still be writing."
                    )
        else:
            path = fdu.cache_path(root, cache_dir=args.cache_dir)
            cleared = fdu.clear_snapshot(root, cache_dir=args.cache_dir)
            if path is not None:
                print(f"Cache file: {path}")
            print("Cache cleared." if cleared.removed else "Cache already empty.")
            status = fdu.cache_status(root, cache_dir=args.cache_dir)
            if status is not None and status.state is fdu.CacheState.UNRECOGNIZED:
                print("Left in place: the file is not an fdu snapshot.")
            for sidecar in cleared.left:
                print(f"Left in place: {sidecar}, which fdu may not read to tell it is its own.")

    if args.cache_status is not None:
        statuses = _statuses(root, args.cache_status, args.cache_dir)
        # The one renderer, in every format. A shim formatting these itself would be
        # testing its own layout rather than the API's.
        print(
            fdu.render_cache_status(statuses, args.format, scope=fdu.CacheScope(args.cache_status))
        )

    return 0


def _statuses(root: Path, scope: str, cache_dir: str | None = None) -> tuple[fdu.CacheStatus, ...]:
    if scope == "all":
        directory = fdu.cache_directory(cache_dir=cache_dir)
        return fdu.list_caches(cache_dir=directory) if directory is not None else ()
    status = fdu.cache_status(root, cache_dir=cache_dir)
    return (status,) if status is not None else ()


def run_watch(args: Args) -> int:
    index = _open(args)
    query = build_query(args)

    options = fdu.WatchOptions(interval=args.interval, query=query)
    # The session opens first, so a scope it cannot watch is refused before anything is
    # written. Printing the initial answer first meant a rejected request still emitted a
    # report, which is the opposite of what refusing means.
    with index.watch(options) as watch:
        # Then the initial answer, identical to a run without --watch. A stream that opens
        # with its changes tells a reader nothing about what it is watching.
        emit(args, watch.report())
        # Views that stream per entry are emitted as records; anything aggregate has to be
        # repainted, because a total cannot be expressed as a change. Both come from the
        # one query, so nothing here is a second grammar.
        streams_changes = fdu.View.FILES in query.views and args.format not in (
            fdu.Format.TREE,
            fdu.Format.PATHS,
            fdu.Format.LONG,
        )
        has_aggregates = not streams_changes or any(view != fdu.View.FILES for view in query.views)
        dirty = False

        for batch in watch:
            if not batch:
                # The idle tick: repaint only if something moved since the last one.
                if has_aggregates and dirty:
                    _repaint(args, watch)
                    dirty = False
                continue
            for change in batch:
                if change.kind is fdu.ChangeKind.INVALIDATE and args.format in (
                    fdu.Format.PATHS,
                    fdu.Format.LONG,
                ):
                    print(change.render(args.format), file=sys.stderr, flush=True)
                elif streams_changes or change.kind is fdu.ChangeKind.INVALIDATE:
                    # The one renderer, so the stream is fdu's bytes and not the shim's
                    # idea of them. This printed repr() until Change.render (fdu-m66a).
                    print(change.render(args.format), flush=True)
            dirty = True
    return 0


def _repaint(args: Args, watch: fdu.Watch) -> None:
    """Redraw the aggregate views, separated from the repaint before them.

    From the watch's own index, not the one it was opened from: the aggregates stopped
    being true at the first event, and repainting the opened index shows numbers that
    never change while claiming to be live.
    """

    if args.format in (fdu.Format.TEXT, fdu.Format.TREE):
        print(f"\n{fdu.watch_rule(datetime.now(tz=UTC))}", flush=True)
    emit(args, watch.report())


def _open(args: Args) -> fdu.Index:
    analysis = fdu.AnalysisOptions(analyze=args.analyze, workers=args.analysis_workers)
    return fdu.open(
        args.root or ".",
        cache=args.cache,
        stale_ok=args.stale_ok,
        cache_dir=args.cache_dir,
        scan=scan_options(args),
        analysis=analysis,
    )


def emit(args: Args, report: fdu.Report) -> None:
    """Write the result to stdout, then its diagnostics to stderr, as the binary does.

    The one renderer, reached through the API rather than reimplemented. A shim that drew
    its own bars and padding would be testing the reimplementation.

    `write_report_diagnostics` flushes the result before the first note, and the order is
    observable wherever the two streams share a destination. Writing the notes first, as
    this shim did, put a machine report's note above its document once notes moved out
    of the rendered result.
    """
    color = args.color == "always"
    sys.stdout.write(report.render(args.format, color=color, bar_size=args.bar_size))
    sys.stdout.flush()
    # write_report_diagnostics' order: notes, warnings, tips. --quiet drops notes and tips
    # but never a warning, which is what keeps a stale answer marked as one.
    if not args.quiet:
        for note in report.notes:
            print(note, file=sys.stderr)
    for warning in report.warnings:
        print(warning, file=sys.stderr)
    if not args.quiet:
        for tip in report.tips:
            print(tip, file=sys.stderr)
    sys.stderr.flush()


def exit_code(args: Args, status: fdu.Status) -> int:
    if status.complete or args.allow_partial:
        return 0
    return 1


def run_graph_extraction(args: Args) -> int:
    include_structure = args.extract == "graph"
    if args.format_explicit and args.format not in (fdu.Format.JSON, fdu.Format.JSONL):
        raise UsageError(f"--extract={args.extract} requires --format=json or --format=jsonl")
    if not args.graph_metrics:
        if args.analyze_explicit:
            raise UsageError(f"--analyze with --extract={args.extract} requires --graph-metrics")
        if args.analysis_workers_explicit:
            raise UsageError(f"--workers with --extract={args.extract} requires --graph-metrics")
    elif args.analyze_explicit and args.analyze.strip().lower() == "none":
        raise UsageError(
            "--graph-metrics cannot be combined with --analyze=none; choose lines, code, words, all, or metrics"
        )
    if args.extract == "metadata-graph" and (
        args.graph_lang is not None
        or args.graph_max_file_bytes is not None
        or args.graph_max_files is not None
    ):
        raise UsageError(
            "--extract=metadata-graph does not accept --graph-lang or --graph-max-* limit flags"
        )

    fmt: Literal["json", "jsonl"] = "json" if args.format is fdu.Format.JSON else "jsonl"
    languages: list[str] | None = None
    if args.graph_lang is not None:
        languages = [token.strip() for token in args.graph_lang.split(",") if token.strip()]
        if not languages:
            raise UsageError("--graph-lang requires at least one language name")
    limits: fdu.ExtractionLimits | None = None
    if include_structure and (
        args.graph_max_file_bytes is not None or args.graph_max_files is not None
    ):
        defaults = fdu.ExtractionLimits()
        limits = fdu.ExtractionLimits(
            max_file_bytes=(
                args.graph_max_file_bytes
                if args.graph_max_file_bytes is not None
                else defaults.max_file_bytes
            ),
            max_total_files=(
                args.graph_max_files
                if args.graph_max_files is not None
                else defaults.max_total_files
            ),
        )
    filt = fdu.Filter(
        include=tuple(args.include),
        exclude=tuple(args.exclude),
        min_size=args.min_size,
        max_size=args.max_size,
        size=args.size,
        since=args.since,
        before=args.before,
        time=args.time,
        kinds=tuple(args.kinds),
        ignored=(args.ignored if args.ignored_explicit else None),
        subtree=(fdu.SubtreeScope.native(args.subtree) if args.subtree is not None else None),
        directory_metrics=fdu.DirectoryMetricBasis.SUBTREE,
    )
    analyze = (
        ("metrics" if args.analyze.strip().lower() == "none" else args.analyze)
        if args.graph_metrics
        else "none"
    )
    assert args.root is not None
    target: str | list[str] = args.roots if len(args.roots) > 1 else args.root
    prepared = fdu.prepare_graph(
        target,
        filter=filt,
        cache=args.cache,
        stale_ok=args.stale_ok,
        cache_dir=args.cache_dir,
        scan=scan_options(args),
        analysis=fdu.AnalysisOptions(
            analyze=analyze,
            workers=args.analysis_workers if args.graph_metrics else 0,
        ),
    )
    report = prepared.write_graph_to(
        sys.stdout.buffer,
        format=fmt,
        include_structure=include_structure,
        include_metrics=args.graph_metrics,
        languages=languages,
        limits=limits,
    )
    sys.stdout.buffer.flush()
    return 0 if (report.complete or args.allow_partial) else 2


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    try:
        args = parse_args(argv)
    except UsageError as error:
        fail(str(error))

    if args.version:
        # The one place the shim announces itself. This keeps the committed deviation
        # file non-empty by construction: an empty parity diff means the shim never ran,
        # which is the failure a naive harness reports as success.
        print(f"{PROGRAM} {fdu.__version__} (python parity surface)")
        return 0

    if args.cache_status is not None or args.cache_clear is not None:
        one_path_for(args, "--cache-clear" if args.cache_clear is not None else "--cache-status")
        return run_cache_lifecycle(args)

    if args.root is None:
        # The binary prints help here. The shim has no help to print, and must not
        # silently succeed, so it declines the same way it declines --help.
        return _decline("a bare invocation")

    if args.watch:
        one_path_for(args, "--watch")
        return run_watch(args)

    if args.extract is not None:
        return run_graph_extraction(args)

    # fdu.report, not fdu.open().report(): the command line runs one-shot, retaining the
    # least state the request needs, and a session would retain an index and write a
    # snapshot the command would not have left behind (fdu-4msv). Several PATHs are one
    # report, as on the command line.
    report = fdu.report(
        args.roots if len(args.roots) > 1 else args.root,
        build_query(args),
        cache=args.cache,
        stale_ok=args.stale_ok,
        cache_dir=args.cache_dir,
        scan=scan_options(args),
        analysis=fdu.AnalysisOptions(analyze=args.analyze, workers=args.analysis_workers),
    )
    emit(args, report)
    return exit_code(args, report.status)


def run() -> int:
    try:
        return main()
    except UsageError as error:
        fail(str(error))
    except fdu.InvalidArgumentError as error:
        fail(str(error))
    except fdu.FilesystemError as error:
        fail(str(error), code=1)
    except fdu.FduError as error:
        fail(str(error), code=1)
    except BrokenPipeError:
        return 0


if __name__ == "__main__":
    raise SystemExit(run())
