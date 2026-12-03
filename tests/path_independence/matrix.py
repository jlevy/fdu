"""What the path-independence harness asks, and in which tier.

A request is a surface-neutral spec: scope, selection, views, and analyzers. The command
line renders it as flags (`cli_args`) and the Python route rebuilds it from the same
dict (`pyrun.py`), so both surfaces ask the identical question.

A warmer is an earlier request whose run leaves stored state behind. A mutation changes
the tree after warming. A route is how the measured answer is obtained.
"""

from __future__ import annotations

import os
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

Spec = dict[str, Any]

SCOPE_KEYS = frozenset({"no_gitignore", "budget", "line_limit", "scan_depth", "one_fs"})

# The deliveries a reader asks under. `stale-ok` is not a cache policy but the delivery
# that answers from the snapshot alone; `cache_args` spells each on the command line.
STALE_OK = "stale-ok"
POLICIES = ("auto", "on", STALE_OK)


def cache_args(policy: str) -> list[str]:
    """The command-line arguments that ask for `policy`."""
    return ["--stale-ok"] if policy == STALE_OK else ["--cache", policy]


def spec(views: list[str] | None = None, analyze: str | None = None, **fields: Any) -> Spec:
    """Build a request spec, sorting each field into scope or selection."""
    built: Spec = {"scope": {}, "sel": {}}
    for key, value in fields.items():
        built["scope" if key in SCOPE_KEYS else "sel"][key] = value
    if views:
        built["views"] = views
    if analyze:
        built["analyze"] = analyze
    return built


def cli_args(request: Spec) -> list[str]:
    """The command-line flags that ask `request`."""
    args: list[str] = []
    scope, selection = request.get("scope", {}), request.get("sel", {})
    if scope.get("no_gitignore"):
        args.append("--no-gitignore")
    if "budget" in scope:
        args += ["--gitignore-budget", str(scope["budget"])]
    if "line_limit" in scope:
        args += ["--gitignore-line-limit", str(scope["line_limit"])]
    if "scan_depth" in scope:
        args += ["--scan-depth", str(scope["scan_depth"])]
    if scope.get("one_fs"):
        args.append("--one-filesystem")
    for glob in selection.get("include", []):
        args += ["--include", glob]
    for glob in selection.get("exclude", []):
        args += ["--exclude", glob]
    if "min_size" in selection:
        args += ["--min-size", str(selection["min_size"])]
    if "since" in selection:
        args += ["--since", selection["since"]]
    if "before" in selection:
        args += ["--before", selection["before"]]
    if "time" in selection:
        args += ["--time", selection["time"]]
    if "kind" in selection:
        args += ["--kind", ",".join(selection["kind"])]
    if selection.get("ignored") == "exclude":
        args.append("--ignored=exclude")
    if selection.get("ignored") == "only":
        args.append("--ignored=only")
    if "depth" in selection:
        args += ["--depth", str(selection["depth"])]
    if "min_share" in selection:
        args += ["--min-share", selection["min_share"]]
    if "breadth" in selection:
        args += ["--breadth", str(selection["breadth"])]
    if "limit" in selection:
        args += ["--limit", str(selection["limit"])]
    if "sort" in selection:
        args += ["--sort", selection["sort"]]
    if selection.get("reverse"):
        args.append("--reverse")
    if "size" in selection:
        args += ["--size", selection["size"]]
    if request.get("views"):
        args += ["--view", ",".join(request["views"])]
    if request.get("analyze"):
        args += ["--analyze", request["analyze"]]
    return args


# Where the change-clock windows are bounded: after every modification time the fixture
# sets (the newest is 2023-10) and before any copy of it is written, which is when each
# copy's change times are taken.
CHANGE_WINDOW_BOUND = "2024-01-01T00:00:00Z"

REQUESTS: dict[str, Spec] = {
    # scope
    "default": spec(),
    "nogi": spec(no_gitignore=True),
    "budget1k": spec(budget="1KiB"),
    "budgetall": spec(budget="all"),
    "linelim20": spec(line_limit="20"),
    "scandepth1": spec(scan_depth=1),
    "scandepth2": spec(scan_depth=2),
    "onefs": spec(one_fs=True),
    # selection
    "exclign": spec(ignored="exclude"),
    "onlyign": spec(ignored="only"),
    "incl_rs": spec(include=["*.rs"]),
    "excl_src": spec(exclude=["src/**"]),
    "minsize100": spec(min_size="100"),
    # The fixture's modification times are its own, which every copy keeps, so these
    # compare exactly; a change time is each copy's, so they read modification time.
    "modsince": spec(since="2023-03-15T00:00:00Z", time="modified", views=["files"]),
    "time_mod": spec(time="modified"),
    # A copy cannot carry a change time, so these bound it where every copy agrees. On
    # the change clock `--since` selects every file and `--before` none; on the
    # modification clock each does the reverse for every file no mutation stamped, so a
    # route that reads the wrong clock answers differently, and so does one that drops
    # the window under `--before`.
    "chgsince": spec(since=CHANGE_WINDOW_BOUND, views=["files"]),
    "chgbefore": spec(before=CHANGE_WINDOW_BOUND, views=["files"]),
    "kind_file": spec(kind=["file"]),
    "kind_dirsym": spec(kind=["dir", "symlink"], views=["files"]),
    "limit2": spec(limit=2),
    "sort_name": spec(sort="name"),
    # Change times follow each copy's write order, so a time sort compares on the clock
    # every copy keeps.
    "sort_mtime_rev": spec(sort="time", time="modified", reverse=True, views=["files"]),
    "depth1": spec(views=["tree"], depth=1),
    "depthall": spec(views=["tree"], depth="all"),
    "sizeapp": spec(size="apparent"),
    # views, metadata only
    "v_summary": spec(views=["summary"]),
    "v_tree": spec(views=["tree"]),
    "v_families": spec(views=["families"]),
    "v_types": spec(views=["types"]),
    "v_extensions": spec(views=["extensions"]),
    "v_languages": spec(views=["languages"]),
    "v_largest": spec(views=["largest"]),
    "v_recent": spec(views=["recent"]),
    "v_files": spec(views=["files"]),
    "v_full": spec(views=["full"]),
    "v_summary_types": spec(views=["summary", "types"]),
    "v_ages": spec(views=["ages"]),
    "v_ages_mod": spec(views=["ages"], time="modified"),
    "v_volumes": spec(views=["volumes"]),
    # content views, which imply the analysis they show
    "v_code": spec(views=["code"]),
    "v_documents": spec(views=["documents"]),
    "v_code_documents": spec(views=["code", "documents"]),
    # analysis with implied views
    "a_none": spec(analyze="none"),
    "a_lines": spec(analyze="lines"),
    "a_code": spec(analyze="code"),
    "a_words": spec(analyze="words"),
    "a_all": spec(analyze="all"),
    "a_codewords": spec(analyze="code,words"),
    # analysis with explicit views
    "a_lines_v_languages": spec(analyze="lines", views=["languages"]),
    "a_lines_v_documents": spec(analyze="lines", views=["documents"]),
    "a_lines_v_files": spec(analyze="lines", views=["files"]),
    "a_code_v_documents": spec(analyze="code", views=["documents"]),
    "a_code_v_summary": spec(analyze="code", views=["summary"]),
    "a_code_v_full": spec(analyze="code", views=["full"]),
    "a_words_v_tree": spec(analyze="words", views=["tree"]),
    "a_all_v_full": spec(analyze="all", views=["full"]),
    "a_all_v_files": spec(analyze="all", views=["files"]),
    # analysis with scope and selection
    "a_code_exclign": spec(analyze="code", ignored="exclude"),
    "a_all_nogi": spec(analyze="all", no_gitignore=True),
    "a_lines_budget1k": spec(analyze="lines", budget="1KiB"),
    "a_words_onlyign": spec(analyze="words", ignored="only"),
    "a_code_scandepth1": spec(analyze="code", scan_depth=1),
    "a_lines_incl_rs": spec(analyze="lines", include=["*.rs"]),
    "a_all_sizeapp": spec(analyze="all", size="apparent"),
    "a_code_langs_name_lim1": spec(analyze="code", views=["languages"], sort="name", limit=1),
    "a_code_metric_rev": spec(
        analyze="code", views=["code"], sort="code_lines", reverse=True, min_share="7%"
    ),
    "v_tree_bounds": spec(views=["tree"], depth=2, min_share="0%", breadth=1),
    # the summary tier
    "v_summary_exclign": spec(views=["summary"], ignored="exclude"),
    "v_summary_nogi": spec(views=["summary"], no_gitignore=True),
    "v_summary_scandepth1": spec(views=["summary"], scan_depth=1),
    "v_summary_minsize": spec(views=["summary"], min_size="100"),
    "v_summary_a_all": spec(views=["summary"], analyze="all"),
    "v_summary_a_lines": spec(views=["summary"], analyze="lines"),
}

# Several roots reported as one: disjoint subtrees of the fixture, named in this order. A
# report over them must be the sum of the reports over each, so the roots phase holds the
# several-root answer to a merge of the single-root ones, then to itself through a
# snapshot served per root and through the Python surface. The root `.gitignore` is read
# by neither, as it is not when either subtree is scanned alone: that is the sum rule.
ROOT_SETS: dict[str, tuple[str, ...]] = {"pair": ("src", "docs")}

# What the roots phase asks of each root set, by how its answer merges: the summary sums,
# an unbounded flat listing is the union of each root's rows, an unbounded tree has the
# sum as its total and each root's own tree, extension buckets sum, the default tree is
# the folded tier's answer over several roots, and language rows with line counts sum
# their files, sizes, and lines.
ROOT_REQUESTS: dict[str, Spec] = {
    "r_summary": spec(views=["summary"]),
    "r_files": spec(views=["files"], limit="all"),
    "r_full_tree": spec(views=["tree"], depth="all", min_share="0%", limit="all"),
    "r_extensions": spec(views=["extensions"], min_share="0%", limit="all"),
    "r_default": spec(views=["tree"]),
    "r_languages": spec(views=["languages"], analyze="lines", min_share="0%", limit="all"),
}

# The root requests that analyze content, which `auto` caches, so one root answered from
# its sidecar and another analyzed cold can sit in one report: the roots phase warms only
# the first root under `auto` and holds the several-root answer to the cold one.
ROOT_CONTENT_REQUESTS = frozenset({"r_languages"})

# The views with no metadata meaning. Naming one requests the analyzer it shows, so a
# request that names one is a content request on every delivery: a watch refuses it as it
# refuses `--analyze`. The engine's table is `ViewSpec::implies`.
CONTENT_VIEWS = frozenset({"code", "documents"})

# A request built from content views alone, and the analyzer request it implies. The two
# are one basis -- one content sidecar and one answer -- whichever axis named the
# analyzer, so each must equal the other cold and serve the other from the cache.
IMPLIED: tuple[tuple[str, str], ...] = (
    ("v_code", "a_code"),
    ("v_documents", "a_words"),
    ("v_code_documents", "a_all"),
)

# Histories of analyzer-unit runs, each under `auto`, oldest first, named by their steps.
# Each analyzer unit keeps its own content sidecar (fdu-mla0), so a run of one unit
# neither evicts nor replaces another's records, and a request is answered from the sets
# of the units it names whichever runs wrote them. After a history, a reader whose every
# unit some step enabled must serve under `--stale-ok` and reuse every record under
# `auto`; every reader must equal its cold answer whatever the history.
UNIT_HISTORIES: dict[str, tuple[str, ...]] = {
    "a_code+a_words": ("a_code", "a_words"),
    "a_words+a_code": ("a_words", "a_code"),
    "a_code+a_words+a_code": ("a_code", "a_words", "a_code"),
    "a_lines+a_code+a_words": ("a_lines", "a_code", "a_words"),
    "a_all+a_lines": ("a_all", "a_lines"),
    "v_code+v_documents": ("v_code", "v_documents"),
    "a_lines+a_code": ("a_lines", "a_code"),
}

# What each unit history is asked: every unit alone, all of them at once, and requests
# whose units are named on one axis and implied on the other.
UNIT_READERS: tuple[str, ...] = (
    "a_lines",
    "a_code",
    "a_words",
    "a_all",
    "v_code_documents",
    "a_lines_v_documents",
)

# A warmer's spec and the cache policy its own run uses. A metadata warmer exists to
# leave a snapshot of its scope, which a one-shot report does only under `on`; analysis
# warmers leave theirs under `auto`, which is the path they cover. `W_auto` is the default
# command's own history, which leaves nothing. The view warmers write the content sidecar
# through the analyzer a content view implies, with no `--analyze` at all, so a history can
# start from a sidecar a view wrote as well as from one an analyzer named.
WARMERS: dict[str, tuple[Spec, str]] = {
    "W_default": (spec(), "on"),
    "W_nogi": (spec(no_gitignore=True), "on"),
    "W_all": (spec(analyze="all"), "auto"),
    "W_code": (spec(analyze="code"), "auto"),
    "W_lines": (spec(analyze="lines"), "auto"),
    "W_words": (spec(analyze="words"), "auto"),
    "W_view_code": (spec(views=["code"]), "auto"),
    "W_view_documents": (spec(views=["documents"]), "auto"),
    "W_budget1k": (spec(budget="1KiB"), "on"),
    "W_summary": (spec(views=["summary"]), "on"),
    "W_scandepth1": (spec(scan_depth=1), "on"),
    "W_auto": (spec(), "auto"),
}


# Every mutation stamps what it changes with this instant, including the parent directory
# of an added or removed entry, so two copies mutated at different moments stay identical.
MUTATION_NS = 1_704_070_860_000_000_000  # 2024-01-01T01:01:00Z


def _stamp(*paths: Path) -> None:
    for path in paths:
        os.utime(path, ns=(MUTATION_NS, MUTATION_NS), follow_symlinks=not path.is_symlink())


def _rewrite_same_size(path: Path, unit: bytes, *, keep_mtime: bool) -> None:
    """Replace a file's bytes with different content of the same length."""
    before = path.stat()
    old = path.read_bytes()
    new = unit * (len(old) // len(unit)) + unit[:1] * (len(old) % len(unit))
    assert len(new) == len(old) and new != old
    path.write_bytes(new)
    if keep_mtime:
        os.utime(path, ns=(before.st_atime_ns, before.st_mtime_ns))
    else:
        _stamp(path)


def _same_size(tree: Path, *, keep_mtime: bool) -> None:
    _rewrite_same_size(tree / "docs/notes.txt", b"x\n", keep_mtime=keep_mtime)
    _rewrite_same_size(tree / "src/main.rs", b"// c\n", keep_mtime=keep_mtime)


def _touch(tree: Path) -> None:
    _stamp(tree / "src/lib.py")


def _add(tree: Path) -> None:
    (tree / "src/new_module.py").write_bytes(b"# new\nprint(1)\n")
    _stamp(tree / "src/new_module.py", tree / "src")


def _delete(tree: Path) -> None:
    (tree / "docs/notes.txt").unlink()
    _stamp(tree / "docs")


def _write(path: Path, content: bytes) -> None:
    path.write_bytes(content)
    _stamp(path)


def _retarget_symlink(tree: Path) -> None:
    link = tree / "link_to_main"
    link.unlink()
    os.symlink("src/lib.py", link)
    if os.utime in os.supports_follow_symlinks:
        _stamp(link)
    _stamp(tree)


UNREADABLE = "src/nested"


def _make_unreadable(tree: Path) -> None:
    os.chmod(tree / UNREADABLE, 0)


def _restore_readable(tree: Path) -> None:
    os.chmod(tree / UNREADABLE, 0o755)


@dataclass(frozen=True)
class Mutation:
    """A change to the tree after warming.

    `restore` undoes what would stop the tree from being copied or deleted afterwards.
    """

    apply: Callable[[Path], None]
    needs_symlinks: bool = False
    needs_permissions: bool = False
    restore: Callable[[Path], None] | None = None


MUTATIONS: dict[str, Mutation] = {
    "samesize": Mutation(lambda tree: _same_size(tree, keep_mtime=False)),
    # Only content and ctime change; no timestamp a caller can set distinguishes it.
    "samesize_keepmtime": Mutation(lambda tree: _same_size(tree, keep_mtime=True)),
    "touch": Mutation(_touch),
    "add": Mutation(_add),
    "delete": Mutation(_delete),
    "gitignore_root": Mutation(
        lambda tree: _write(tree / ".gitignore", (tree / ".gitignore").read_bytes() + b"*.txt\n")
    ),
    # Same length as the original `*.tmp\n`, so only content distinguishes the rule.
    "gitignore_samesize": Mutation(lambda tree: _write(tree / "src/.gitignore", b"*.py*\n")),
    "gitignore_big_samesize": Mutation(
        lambda tree: _write(
            tree / "big/.gitignore",
            (tree / "big/.gitignore").read_bytes().replace(b"*.bak\n", b"*.txt\n"),
        )
    ),
    "symlink": Mutation(_retarget_symlink, needs_symlinks=True),
    # A directory the walk cannot list: a cold run is partial, and a warm run must not
    # serve the facts it retained from before.
    "unreadable": Mutation(_make_unreadable, needs_permissions=True, restore=_restore_readable),
}

# Routes that obtain the measured answer. The command line routes are one-shot reporting
# and the initial report from a real watch. The others are the Python package:
# `fdu.report`, `fdu.open(...).report`, and `fdu.scan(...).report`.
CLI_ROUTE = "cli-report"
CLI_WATCH_ROUTE = "cli-watch-initial"
PY_ROUTES = ("py-report", "py-open", "py-scan")
ROUTES = (CLI_ROUTE, CLI_WATCH_ROUTE, *PY_ROUTES)


@dataclass(frozen=True)
class Tier:
    """Which requests, histories, mutations, and routes one run covers."""

    name: str
    requests: tuple[str, ...]
    warmers: tuple[str, ...]
    selfwarm: bool
    mutations: tuple[str, ...]
    mutation_warmers: tuple[str, ...]
    cross_warmers: tuple[str, ...]
    unit_histories: tuple[str, ...]


FULL = Tier(
    name="full",
    requests=tuple(REQUESTS),
    warmers=tuple(WARMERS),
    selfwarm=True,
    mutations=tuple(MUTATIONS),
    mutation_warmers=(
        "W_default",
        "W_all",
        "W_code",
        "W_nogi",
        "W_budget1k",
        "W_view_code",
        "W_view_documents",
    ),
    # No view warmer here: a cross history also warms through `fdu.open`, whose index a
    # content view never widens, so on that route a view warmer is refused and warms
    # nothing.
    cross_warmers=("W_default", "W_all", "W_lines", "W_summary"),
    unit_histories=tuple(UNIT_HISTORIES),
)

SUBSET = Tier(
    name="subset",
    requests=(
        "default",
        "nogi",
        "budget1k",
        "scandepth1",
        "exclign",
        "onlyign",
        "v_summary",
        "v_summary_nogi",
        "v_types",
        "a_lines",
        "a_code",
        "a_words",
        "a_all",
        "a_lines_v_documents",
        "v_code",
        "v_documents",
        "v_code_documents",
        "a_code_langs_name_lim1",
        "a_code_metric_rev",
        "v_tree_bounds",
        "a_all_nogi",
        "onefs",
        "chgsince",
        "chgbefore",
        "time_mod",
        "v_ages_mod",
        "v_ages",
        "v_volumes",
    ),
    warmers=("W_default", "W_nogi", "W_all", "W_code", "W_words", "W_view_code"),
    selfwarm=False,
    # One mutation per way a change can be detected: a visible mtime, content alone,
    # entries added and removed, a rule change, a link retarget, and an unlistable tree.
    mutations=(
        "samesize",
        "samesize_keepmtime",
        "add",
        "delete",
        "gitignore_root",
        "symlink",
        "unreadable",
    ),
    # `W_view_documents` writes the words sidecar through the view alone, so each mutation
    # is also detected from a sidecar no `--analyze` named.
    mutation_warmers=("W_default", "W_all", "W_code", "W_view_documents"),
    cross_warmers=("W_default", "W_all"),
    # Alternation, which the format before per-unit sets answered by reading every file
    # again each time; a wider run then a narrower one; units a view implied; and a
    # history with no words run, whose words readers read each file for words alone.
    unit_histories=(
        "a_code+a_words+a_code",
        "a_all+a_lines",
        "v_code+v_documents",
        "a_lines+a_code",
    ),
)

TIERS = {tier.name: tier for tier in (SUBSET, FULL)}
