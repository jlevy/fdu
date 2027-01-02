"""Unit tests for the dependency-free public Python value model."""

from __future__ import annotations

import json
import os
import re
import sys
from dataclasses import FrozenInstanceError
from datetime import UTC, datetime
from pathlib import Path
from typing import cast

import fdu
import pytest
from fdu import (
    Analysis,
    AnalysisOptions,
    Bound,
    CachePolicy,
    DirectoryMetricBasis,
    EntryKind,
    ExtensionLevel,
    ExtensionsSection,
    ExtensionTally,
    FilesSection,
    Filter,
    IgnoredEntries,
    IgnoredFrom,
    IgnoredFromState,
    IgnoredTally,
    NamePredicate,
    PortablePath,
    Query,
    ScanOptions,
    Selection,
    SizeMetric,
    SubtreeScope,
    SummarySection,
    TreeSection,
    View,
    WatchOptions,
    _native,
    opened,
    validate_report_schema,
)
from fdu._api import (
    FduError,
    FilesystemError,
    InvalidArgumentError,
    _call,
    _change,
    _loads_json,
    _loads_object,
    _query_kwargs,
)
from fdu._models import _wire_path, cache_status_from_dict, report_from_dict, status_from_dict
from fdu.opened import _opened_call, _projection_wire


def test_public_options_are_typed_immutable_values() -> None:
    scan = ScanOptions(max_depth=2, one_filesystem=True)
    assert scan.max_depth == 2
    assert scan.one_filesystem is True
    with pytest.raises(FrozenInstanceError):
        scan.max_depth = 3  # type: ignore[misc]

    query = Query(
        views=(View.SUMMARY, View.TYPES),
        selection=Selection(limit=10, size=SizeMetric.APPARENT),
    )
    assert query.views == (View.SUMMARY, View.TYPES)
    assert query.selection.limit == 10


def test_report_validates_the_request_before_resolving_a_missing_root(tmp_path: Path) -> None:
    with pytest.raises(InvalidArgumentError, match="hierarchical"):
        fdu.report(
            tmp_path / "missing",
            Query(views=(View.FILES,), selection=Selection(depth=1), format=fdu.Format.JSON),
        )


def test_public_defaults_match_cli_semantics() -> None:
    assert CachePolicy.AUTO.value == "auto"
    assert ScanOptions() == ScanOptions(max_depth=None, one_filesystem=False)
    # Every surface observes `.gitignore` by default, as the command line does unless
    # `--no-gitignore`, and selects every entry whatever its classification.
    assert ScanOptions().read_controls is True
    assert Selection().ignored is None  # Inherit held population; new reports default to include.
    assert _query_kwargs(Query())["selection"]["ignored"] is None
    only = Query(selection=Selection(ignored=IgnoredEntries.ONLY))
    assert _query_kwargs(only)["selection"]["ignored"] == "only"
    assert AnalysisOptions().analyze == Analysis.NONE
    # Empty means "let the analyzers choose", which is the CLI semantics this test is
    # named for: `--analyze code` with no `--view` reports languages, not tree.
    assert Query().views == ()
    # A watch answers the same request a report of the same index answers, so it brings no
    # view of its own: this named `files`, and `--watch` never has.
    assert WatchOptions().query == Query()
    # The page denominator and the size metric come from the request model's defaults
    # table, so this package states neither on its own.
    assert Query().words_per_page == _native.DEFAULT_WORDS_PER_PAGE
    assert Selection().size.value == _native.DEFAULT_SIZE


def test_invalid_option_values_fail_before_crossing_native_boundary() -> None:
    with pytest.raises(ValueError, match="max_depth"):
        ScanOptions(max_depth=-1)
    with pytest.raises(ValueError, match="control_budget"):
        ScanOptions(control_budget=-1)
    with pytest.raises(ValueError, match="control_budget"):
        opened.OpenedOptions(control_budget=-1)
    with pytest.raises(ValueError, match="control_line_limit"):
        ScanOptions(control_line_limit=-1)
    with pytest.raises(ValueError, match="control_line_limit"):
        opened.OpenedOptions(control_line_limit=-1)
    with pytest.raises(ValueError, match="workers"):
        AnalysisOptions(workers=-1)
    with pytest.raises(ValueError, match="max_size"):
        Filter(max_size=-1)
    with pytest.raises(ValueError, match="min_size"):
        Filter(min_size=-1)
    with pytest.raises(ValueError, match="bool"):
        Filter(since=True)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="bool"):
        Selection(before=False)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="signed 64-bit"):
        Filter(since=2**63)
    with pytest.raises(ValueError, match="signed 64-bit"):
        Selection(before=-(2**63) - 1)
    for interval in (float("nan"), float("inf"), float("-inf"), 0.0, -1.0, 1e-300, 0.1e-9):
        with pytest.raises(ValueError, match="interval"):
            WatchOptions(interval=interval)


def test_unified_filter_composes_predicates_for_flat_aggregate_and_selection() -> None:
    filt = Filter(
        kinds=(EntryKind.FILE,),
        max_size=100,
        ignored=IgnoredEntries.EXCLUDE,
        names=(
            NamePredicate.logical_extension(".js.map"),
            NamePredicate.exact_name("makefile"),
            NamePredicate.terminal_suffix(".rs"),
        ),
        ancestor_names=("src",),
        subtree=SubtreeScope.portable("src", include_self=False),
        directory_metrics=DirectoryMetricBasis.OWN,
        since=-1_000,
        before=1_000,
    )
    projection = opened.Flat(filter=filt)
    assert projection.filter.kinds == (EntryKind.FILE,)
    assert projection.filter.max_size == 100
    assert projection.filter.names[1] == NamePredicate.exact_name("makefile")
    sel = Selection(filter=filt)
    assert sel.effective_filter() == filt
    with pytest.raises(ValueError, match="not both"):
        Selection(filter=filt, min_size=200)


@pytest.mark.parametrize(
    ("bad", "message"),
    [
        (
            Filter(
                names=(
                    NamePredicate.terminal_suffix(".rs"),
                    NamePredicate.terminal_suffix(".rs"),
                )
            ),
            "terminal_extensions entries must be unique",
        ),
        (Filter(names=(NamePredicate.terminal_suffix("rs"),)), "must start with a dot"),
        (Filter(names=(NamePredicate.terminal_suffix(".RS"),)), "must be lowercase"),
        (Filter(names=(NamePredicate.terminal_suffix(".\u00c9e"),)), "must be lowercase"),
        (Filter(names=(NamePredicate.terminal_suffix("."),)), "canonical terminal suffixes"),
        (Filter(names=(NamePredicate.terminal_suffix(".tar.gz"),)), "canonical terminal suffixes"),
        (Filter(names=(NamePredicate.terminal_suffix(".a/b"),)), "canonical terminal suffixes"),
        (Filter(names=(NamePredicate.terminal_suffix(".a\\b"),)), "canonical terminal suffixes"),
        (Filter(names=(NamePredicate.logical_extension(".rs."),)), "canonical logical extensions"),
        (Filter(names=(NamePredicate.logical_extension("..rs"),)), "canonical logical extensions"),
        (Filter(names=(NamePredicate.logical_extension(".c++"),)), "canonical logical extensions"),
        (
            Filter(names=(NamePredicate.logical_extension(".a.b.c"),)),
            "canonical logical extensions",
        ),
        (Filter(names=(NamePredicate.exact_name("."),)), "exact basename components"),
        (Filter(names=(NamePredicate.exact_name(".."),)), "exact basename components"),
        (Filter(ancestor_names=("src", "src")), "ancestor_names entries must be unique"),
        (Filter(ancestor_names=("..", "..")), "exact path-component names"),
        (Filter(ancestor_names=("",)), "exact path-component names"),
        (Filter(ancestor_names=(".",)), "exact path-component names"),
        (Filter(ancestor_names=("..",)), "exact path-component names"),
        (Filter(ancestor_names=("a/b",)), "exact path-component names"),
        (Filter(ancestor_names=("a\\b",)), "exact path-component names"),
    ],
)
def test_unified_filter_refuses_what_could_never_match(
    tmp_path: Path, bad: Filter, message: str
) -> None:
    with pytest.raises(ValueError, match=re.escape(message)):
        fdu.report(
            tmp_path,
            Query(selection=Selection(filter=bad)),
            cache=CachePolicy.OFF,
        )


def test_unified_filter_admits_canonical_suffixes_and_escaped_components() -> None:
    filt = Filter(
        names=(NamePredicate.terminal_suffix(".rs"), NamePredicate.terminal_suffix(".c++")),
        ancestor_names=("x%FF", "..foo"),
    )
    assert filt.ancestor_names == ("x%FF", "..foo")
    with pytest.raises(TypeError, match="tuple of values"):
        Filter(ancestor_names="src")  # pyright: ignore[reportArgumentType]


def test_opened_rejects_unsupported_projections_before_native_dispatch(tmp_path: Path) -> None:
    with opened.OpenedIndex.open(tmp_path) as actual:
        calls: list[list[dict[str, object]]] = []

        class NativeRead:
            def read(
                self,
                projections: list[dict[str, object]],
                *,
                expected: dict[str, object] | None = None,
            ) -> dict[str, object]:
                calls.append(projections)
                return actual._native.read(projections, expected=expected)

        index = opened.OpenedIndex(cast(_native.OpenedIndex, NativeRead()))
        for invalid in (object(), Query()):
            for projections in ((invalid,), (opened.Diagnostics(), invalid)):
                with pytest.raises(TypeError, match="unsupported projection type"):
                    index.read(*projections)  # type: ignore[arg-type]
                assert calls == []

        answer = index.read(opened.Diagnostics())
        assert calls == [[{"kind": "diagnostics"}]]
        assert len(answer.results) == 1
        assert isinstance(answer.results[0], opened.DiagnosticsResult)


def test_opened_tree_defaults_to_one_visible_level_and_encodes_its_shape() -> None:
    # The binding's defaults when a field is absent, so a caller who says nothing gets
    # the same page with or without these fields.
    default = opened.Tree()
    assert (default.depth, default.include_ignored, default.include_ignored_from) == (
        1,
        True,
        False,
    )
    assert _projection_wire(default) == {
        "kind": "tree",
        "path": {"native": ""},
        "depth": 1,
        "include_ignored": True,
        "include_ignored_from": False,
        "page": {"limit": 256, "max_work": 100_000},
    }
    assert _projection_wire(opened.Tree.portable("src%251"))["path"] == {"portable": "src%251"}

    deep = _projection_wire(opened.Tree("src", depth=Bound.ALL, include_ignored=False))
    # The native grammar spells an unbounded depth the way `--depth all` does.
    assert (deep["depth"], deep["include_ignored"]) == ("all", False)
    assert _projection_wire(opened.Tree(depth=3))["depth"] == 3


@pytest.mark.parametrize(
    ("depth", "error"),
    [
        (0, ValueError),
        (-1, ValueError),
        # `bool` is an `int`, so without the guard `True` would silently mean one level.
        (True, TypeError),
        ("all", TypeError),
        (1.5, TypeError),
    ],
)
def test_opened_tree_depth_fails_before_crossing_native_boundary(
    depth: object,
    error: type[Exception],
) -> None:
    with pytest.raises(error, match="depth"):
        opened.Tree(depth=depth)  # type: ignore[arg-type]


def test_opened_tree_include_ignored_must_be_a_bool() -> None:
    with pytest.raises(TypeError, match="include_ignored"):
        opened.Tree(include_ignored="no")  # type: ignore[arg-type]


def test_opened_options_take_the_registry_document_not_its_path() -> None:
    assert opened.OpenedOptions().type_rules is None
    document = '[[kind]]\nid = "notes"\nfamily = "prose"\nextensions = ["rs"]\n'
    assert opened.OpenedOptions(type_rules=document).type_rules == document
    with pytest.raises(TypeError, match="type_rules"):
        opened.OpenedOptions(type_rules=Path("registry.toml"))  # type: ignore[arg-type]


def test_bare_strings_are_rejected_for_sequence_fields() -> None:
    # A str is iterable, so without the guard include="*.rs" would silently run as the
    # per-character patterns "*", ".", "r", "s" and match nearly everything.
    with pytest.raises(TypeError, match="include"):
        Selection(include="*.rs")  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="kinds"):
        Selection(kinds="file")  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="views"):
        Query(views=View.TREE)  # type: ignore[arg-type]


def test_naive_datetimes_gain_an_explicit_local_offset() -> None:
    naive = datetime(2026, 8, 1, 12, 30)
    aware = datetime(2026, 8, 1, 12, 30, tzinfo=UTC)
    kwargs = _query_kwargs(Query(selection=Selection(since=naive, before=aware)))
    sel = cast(dict[str, object], kwargs["selection"])
    since = datetime.fromisoformat(str(sel["since"]))
    assert since.tzinfo is not None
    assert since == naive.astimezone()
    assert sel["before"] == "2026-08-01T12:30:00+00:00"
    assert sel["time"] is None, "the library's default clock unless one is named"
    modified = cast(
        dict[str, object],
        _query_kwargs(Query(selection=Selection(time=fdu.TimeBasis.MODIFIED)))["selection"],
    )
    assert modified["time"] == "modified"


def test_malformed_wire_reports_fail_loudly() -> None:
    # Wire validation must be real raises, not asserts, so it survives python -O.
    with pytest.raises(ValueError, match="unsupported report schema"):
        report_from_dict({"reports": "nope"})
    with pytest.raises(TypeError, match="sections"):
        report_from_dict(
            {
                "schema": "fdu.report/15",
                "section_versions": {"envelope": 15},
                "reports": "nope",
            }
        )


@pytest.mark.skipif(os.name != "posix", reason="Unix byte paths require a POSIX filesystem")
def test_wire_paths_prefer_lossless_raw_identity() -> None:
    raw = {"path": "n�", "path_raw": {"encoding": "unix-bytes", "hex": "6e80"}}
    assert os.fsencode(_wire_path(raw)) == b"n\x80"

    wire = _envelope(
        [
            {
                "view": "files",
                "bound": None,
                "files": [
                    {
                        **raw,
                        "kind": "file",
                        "bytes": 1,
                        "allocated": 1,
                        "time_ns": 0,
                        "mtime_ns": 0,
                        "sort_value": None,
                        "changed_ns": None,
                        "classification": None,
                        "ignored": None,
                    }
                ],
            }
        ]
    )
    wire.update({"root": "/�", "root_raw": {"encoding": "unix-bytes", "hex": "2f80"}})
    report = report_from_dict(wire)
    assert os.fsencode(report.root) == b"/\x80"
    section = report.sections[0]
    assert isinstance(section, FilesSection)
    assert os.fsencode(section.files[0].path) == b"n\x80"

    class NativeIndex:
        def since(self, _clock: int) -> dict[str, object]:
            return {
                "truncated": False,
                "omissions": [],
                "clock": 1,
                "ops": [
                    {
                        "op": "upsert",
                        "clock": 1,
                        "path": "n�",
                        "path_raw": {"encoding": "unix-bytes", "hex": "6e80"},
                        "kind": "file",
                        "bytes": 1,
                        "allocated": 1,
                        "time_ns": 0,
                        "mtime_ns": 0,
                        "sort_value": None,
                        "changed_ns": None,
                        "classification": None,
                        "ignored": False,
                    }
                ],
            }

    changed = fdu.Index(NativeIndex()).since(0)  # type: ignore[arg-type]
    assert os.fsencode(changed.changes[0].path) == b"n\x80"

    status = status_from_dict(
        {
            "complete": False,
            "coverage": {"kind": "partial", "reason": "inaccessible"},
            "errors": [
                {
                    "path": "n�",
                    "path_raw": {"encoding": "unix-bytes", "hex": "6e80"},
                    "kind": "permission",
                    "message": "denied",
                }
            ],
            "errors_omitted": 0,
            "ignore_rules": None,
        }
    )
    assert status.errors[0].path is not None
    assert os.fsencode(status.errors[0].path) == b"n\x80"

    cache = cache_status_from_dict(
        {
            **raw,
            "bytes": 1,
            "state": "unrecognized",
            "stale_reason": None,
            "format_version": None,
            "leftover_kind": None,
            "root": None,
            "entries": None,
            "identity": None,
            "content": [],
        }
    )
    assert os.fsencode(cache.path) == b"n\x80"


def test_tree_remainder_keeps_recursive_files_and_nullable_totals() -> None:
    section_wire = _tree_section(None)
    section_wire["omissions"] = [
        {"reason": "rows", "entries": 2, "files": None, "bytes": None, "allocated": 4096}
    ]
    section_wire["remainder"] = {
        "files": None,
        "bytes": None,
        "allocated": 4096,
        "reasons": ["depth", "rows"],
    }
    section = report_from_dict(_envelope([section_wire])).sections[0]
    assert isinstance(section, TreeSection)
    assert section.omissions[0].entries == 2
    assert section.omissions[0].files is None
    assert section.remainder is not None
    assert section.remainder.files is None and section.remainder.bytes is None
    assert section.remainder.allocated == 4096
    assert section.remainder.reasons == (fdu.TreeOmissionReason.DEPTH, fdu.TreeOmissionReason.ROWS)
    assert report_from_dict(_envelope([_tree_section(None)])).sections[0].remainder is None


def test_a_report_over_several_roots_decodes_its_roots_total_and_trees() -> None:
    node: dict[str, object] = {
        "name": "src",
        "path": "",
        "kind": "dir",
        "entry_ignored": False,
        "bytes": 30,
        "allocated": 4096,
        "files": 2,
        "dirs": 0,
        "ignored": None,
        "newest_file_time_ns": 5,
        "time_ns": 7,
        "complete": True,
        "age_ns": 3,
        "time_at": None,
        "classification": None,
        "truncated": False,
        "omissions": [],
        "children": [],
    }
    tree = _tree_section(None)
    tree["total"] = {
        "bytes": 40,
        "allocated": 8192,
        "files": 3,
        "dirs": 0,
        "ignored": None,
        "newest_file_time_ns": 5,
        "time_ns": 7,
        "complete": True,
        "age_ns": 3,
        "time_at": "1970-01-01T00:00:00.000000007Z",
    }
    tree["trees"] = [{"root": 1, "tree": node, "remainder": None}]
    files = {
        "view": "files",
        "bound": None,
        "files": [
            {
                "root": 1,
                "path": "a.rs",
                "kind": "file",
                "bytes": 30,
                "allocated": 4096,
                "time_ns": 7,
                "mtime_ns": 7,
                "files": None,
                "dirs": None,
                "complete": None,
                "age_ns": 3,
                "time_at": None,
                "ignored": False,
                "sort_value": None,
                "changed_ns": None,
                "classification": None,
            }
        ],
    }
    wire = _envelope([tree, files])
    wire["root"] = None
    wire["roots"] = [
        {"label": "docs", "path": "/abs/docs"},
        {"label": "src", "path": "/abs/src"},
    ]
    wire["status"] = {
        "complete": False,
        "coverage": {"kind": "partial", "reason": "inaccessible"},
        "errors": [{"root": 1, "path": "x", "kind": "provider_failure", "message": "denied"}],
        "errors_omitted": 0,
    }
    report = report_from_dict(wire)
    assert report.root is None
    assert report.roots == (
        fdu.ReportRoot(label=Path("docs"), path=Path("/abs/docs")),
        fdu.ReportRoot(label=Path("src"), path=Path("/abs/src")),
    )
    section = report.sections[0]
    assert isinstance(section, TreeSection)
    assert section.tree is None
    assert section.total is not None and section.total.files == 3 and section.total.complete
    assert section.total.time_at == datetime(1970, 1, 1, tzinfo=UTC)
    assert [(tree.root, tree.tree.name) for tree in section.trees] == [(1, "src")]
    files = report.sections[1]
    assert isinstance(files, fdu.FilesSection)
    row = files.files[0]
    assert row.root == 1
    assert report.roots[row.root].path / row.path == Path("/abs/src/a.rs")
    assert report.status.errors[0].root == 1
    one = report_from_dict(_envelope([_tree_section(None)]))
    assert one.root == Path("/root") and one.roots is None
    assert isinstance(one.sections[0], TreeSection) and one.sections[0].trees == ()


def test_tree_parser_is_iterative_at_filesystem_depth() -> None:
    depth = 4_000
    node: dict[str, object] = {
        "name": "leaf",
        "path": "leaf",
        "kind": "dir",
        "entry_ignored": None,
        "bytes": 0,
        "allocated": 0,
        "files": 0,
        "dirs": 0,
        "ignored": None,
        "newest_file_time_ns": None,
        "time_ns": None,
        "complete": True,
        "age_ns": None,
        "time_at": None,
        "classification": None,
        "truncated": False,
        "omissions": [],
        "children": [],
    }
    for level in range(depth):
        node = {**node, "name": str(level), "path": str(level), "children": [node]}

    wire = _envelope([_tree_section(node)])
    report = report_from_dict(wire)
    section = report.sections[0]
    assert isinstance(section, TreeSection)
    parsed = section.tree
    assert parsed is not None
    visited = 0
    while parsed.children:
        parsed = parsed.children[0]
        visited += 1
    assert visited == depth
    copied = report.as_dict()
    assert copied is not wire
    assert copied["reports"] is not wire["reports"]


def test_native_json_fallback_parses_a_deep_rendered_report_end_to_end() -> None:
    depth = 4_000
    leaf = {
        "name": "leaf",
        "path": "leaf",
        "kind": "dir",
        "entry_ignored": None,
        "bytes": 0,
        "allocated": 0,
        "files": 0,
        "dirs": 0,
        "ignored": None,
        "newest_file_time_ns": None,
        "time_ns": None,
        "complete": True,
        "age_ns": None,
        "time_at": None,
        "classification": None,
        "truncated": False,
        "omissions": [],
        "children": [],
    }
    node = json.dumps(leaf, separators=(",", ":"))
    for level in range(depth):
        parent = {key: value for key, value in leaf.items() if key != "children"}
        parent.update(name=str(level), path=str(level))
        fields = json.dumps(parent, separators=(",", ":"))
        node = f'{fields[:-1]},"children":[{node}]}}'
    marker = "__DEEP_TREE__"
    rendered = json.dumps(_envelope([_tree_section(marker)])).replace(f'"{marker}"', node)

    report = report_from_dict(_loads_object(rendered))
    copied = report.as_dict()
    parsed: object = copied["reports"]
    assert isinstance(parsed, list)
    tree = parsed[0]["tree"]
    visited = 0
    while tree["children"]:
        tree = tree["children"][0]
        visited += 1
    assert visited == depth


@pytest.mark.parametrize(
    "document",
    ["[1,]", '{"a":1,}', '{"a" 1}', "{} trailing", "[", '{"a":}'],
)
def test_iterative_json_fallback_rejects_malformed_framing(
    monkeypatch: pytest.MonkeyPatch, document: str
) -> None:
    def recurse(_document: str) -> object:
        raise RecursionError

    monkeypatch.setattr(json, "loads", recurse)
    with pytest.raises(json.JSONDecodeError):
        _loads_json(document)


def test_iterative_json_fallback_preserves_exact_integers(monkeypatch: pytest.MonkeyPatch) -> None:
    def recurse(_document: str) -> object:
        raise RecursionError

    monkeypatch.setattr(json, "loads", recurse)
    value = _loads_json('{"n":18446744073709551615,"nested":[true,null,"x"]}')
    assert value == {"n": 18_446_744_073_709_551_615, "nested": [True, None, "x"]}


def test_deep_malformed_map_key_reports_json_error_without_recursing() -> None:
    depth = 4_000
    nested_key = "[" * depth + "0" + "]" * depth
    document = "[" * depth + "{" + nested_key + ":1}" + "]" * depth
    with pytest.raises(json.JSONDecodeError):
        _loads_json(document)


def _tree_section(tree: object) -> dict[str, object]:
    return {
        "view": "tree",
        "tree": tree,
        "omissions": [],
        "limits": {"depth": None, "min_share": "0%", "breadth": None, "rows": None},
    }


def _envelope(sections: list[dict[str, object]]) -> dict[str, object]:
    section_versions: dict[str, int] = {"envelope": 15}
    for section in sections:
        view = str(section["view"])
        section_versions[view] = (
            15
            if view in {"list", "tree", "extensions", "files", "largest", "recent", "summary"}
            else 14
        )
    return {
        "schema": "fdu.report/15",
        "section_versions": section_versions,
        "generator": "fdu 0.1.0",
        "root": "/root",
        "request": {
            "sort_metric": None,
            "scope": {
                "max_depth": None,
                "follow_symlinks": False,
                "one_filesystem": False,
                "exclude_special": False,
                "read_controls": True,
                "population": "include",
            },
            "analyze": [],
            "size": "allocated",
            "time": "changed",
            "views": [str(section["view"]) for section in sections],
            "omitted_views": [],
        },
        "status": {
            "complete": True,
            "coverage": {"kind": "complete"},
            "errors": [],
            "errors_omitted": 0,
        },
        "provenance": {
            "source": "cold_scan",
            "freshness": "fresh",
            "scan_started_at": None,
            "generated_at": "2026-09-15T00:00:00.000000000Z",
            "tiers": {
                "entries": {
                    "source": "scanned",
                    "freshness": "fresh",
                    "observed_at_ns": 0,
                },
                "content": None,
            },
        },
        "ignore_rules": None,
        "analysis": None,
        "selected": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
        "scanned": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
        "reports": sections,
    }


def test_time_at_is_a_utc_datetime_derived_from_the_exact_time() -> None:
    """``time_at`` comes from ``time_ns``, floored to the microsecond toward the past,
    and is absent wherever the time is only a lower bound or the row counts nothing."""

    def node(name: str, mtime_ns: int | None, complete: bool | None) -> dict[str, object]:
        return {
            "name": name,
            "path": name,
            "kind": "dir" if complete is not None else "file",
            "entry_ignored": None,
            "bytes": 0,
            "allocated": 0,
            "files": 0,
            "dirs": 0,
            "ignored": None,
            "newest_file_time_ns": None,
            "time_ns": mtime_ns,
            "complete": complete,
            "age_ns": None,
            # Deliberately not what the value is derived from.
            "time_at": "not consulted",
            "classification": None,
            "truncated": False,
            "omissions": [],
            "children": [],
        }

    before_epoch = node("before", -1, True)
    incomplete = node("partial", 5_000, False)
    empty = node("empty", None, True)
    after = node("after", 1_786_386_151_123_456_789, None)
    root = {**node(".", 1_786_386_151_123_456_789, True), "path": ""}
    root["children"] = [before_epoch, incomplete, empty, after]
    wire = _envelope([_tree_section(root)])
    wire["age_reference_ns"] = -1_500
    report = report_from_dict(wire)
    assert report.age_reference_at == datetime(1969, 12, 31, 23, 59, 59, 999998, tzinfo=UTC)
    section = report.sections[0]
    assert isinstance(section, TreeSection) and section.tree is not None
    rows = {child.name: child for child in section.tree.children}
    assert rows["before"].time_at == datetime(1969, 12, 31, 23, 59, 59, 999999, tzinfo=UTC)
    assert rows["partial"].time_at is None and rows["partial"].time_ns == 5_000
    assert rows["empty"].time_at is None and rows["empty"].complete is True
    stamp = rows["after"].time_at
    assert stamp == datetime(2026, 8, 10, 18, 22, 31, 123456, tzinfo=UTC)
    assert stamp is not None and stamp.utcoffset() is not None
    assert rows["after"].complete is None

    files = report_from_dict(
        _envelope(
            [
                {
                    "view": "list",
                    "bound": None,
                    "files": [
                        {
                            "path": "a",
                            "kind": "dir",
                            "bytes": 0,
                            "allocated": 0,
                            "time_ns": 4_000,
                            "mtime_ns": 1_000,
                            "files": 0,
                            "dirs": 0,
                            "complete": False,
                            "age_ns": None,
                            "time_at": None,
                            "changed_ns": 4_000,
                            "ignored": None,
                            "sort_value": None,
                            "classification": None,
                        },
                        {
                            "path": "b",
                            "kind": "file",
                            "bytes": 0,
                            "allocated": 0,
                            "time_ns": 7_999,
                            "mtime_ns": 2_999,
                            "files": None,
                            "dirs": None,
                            "complete": None,
                            "age_ns": 1,
                            "time_at": "not consulted",
                            "changed_ns": 7_999,
                            "ignored": None,
                            "sort_value": None,
                            "classification": None,
                        },
                    ],
                }
            ]
        )
    ).sections[0]
    assert isinstance(files, FilesSection)
    assert files.files[0].time_at is None
    assert files.files[1].time_at == datetime(1970, 1, 1, 0, 0, 0, 7, tzinfo=UTC)
    # Both raw clocks ride on every row whatever the report's, exact even where the row's
    # time is only a lower bound.
    assert (files.files[0].mtime_ns, files.files[0].changed_ns) == (1_000, 4_000)
    assert (files.files[1].mtime_ns, files.files[1].changed_ns) == (2_999, 7_999)


@pytest.mark.parametrize("positive", [True, False])
def test_directory_age_extremes_preserve_exact_signed_integers(positive: bool) -> None:
    reference = (2**63 - 1) if positive else -(2**63)
    modified = -(2**63) if positive else (2**63 - 1)
    age = reference - modified
    wire = _envelope(
        [
            {
                "view": "list",
                "bound": None,
                "files": [
                    {
                        "path": "extreme.txt",
                        "kind": "file",
                        "bytes": 0,
                        "allocated": 0,
                        "time_ns": modified,
                        "mtime_ns": modified,
                        "sort_value": None,
                        "changed_ns": None,
                        "classification": None,
                        "age_ns": age,
                        "ignored": None,
                    }
                ],
            }
        ]
    )
    wire["age_reference_ns"] = reference
    report = report_from_dict(wire)
    section = report.sections[0]
    assert isinstance(section, FilesSection)
    assert report.age_reference_ns == reference
    assert section.files[0].mtime_ns == modified
    assert section.files[0].age_ns == age
    assert report.as_dict()["reports"][0]["files"][0]["age_ns"] == age


def test_every_row_parses_its_ignored_share_and_keeps_null_distinct_from_zero() -> None:
    share = {"files": 1, "dirs": 1, "bytes": 128, "allocated": 4096}
    leaf = {
        "name": "dist",
        "path": "dist",
        "kind": "dir",
        "entry_ignored": True,
        "bytes": 128,
        "allocated": 4096,
        "files": 1,
        "dirs": 0,
        "ignored": {**share, "dirs": 0},
        "newest_file_time_ns": 1,
        "time_ns": 1,
        "complete": True,
        "age_ns": 9,
        "time_at": "1970-01-01T00:00:00.000000001Z",
        "classification": None,
        "truncated": False,
        "omissions": [],
        "children": [],
    }
    root = {
        **leaf,
        "name": ".",
        "path": "",
        "dirs": 1,
        "entry_ignored": False,
        "ignored": share,
        "children": [leaf],
    }
    summary = {"files": 2, "dirs": 1, "bytes": 164, "allocated": 8192, "ignored": share}
    report = report_from_dict(
        _envelope(
            [
                {"view": "summary", "summary": {**summary, "newest_file_time_ns": 2}},
                _tree_section(root),
                {
                    "view": "extensions",
                    "bound": None,
                    "share_omitted": 3,
                    "extensions": [
                        {
                            "extension": ".gz",
                            "files": 1,
                            "bytes": 128,
                            "allocated": 4096,
                            "ignored": {"files": 1, "bytes": 128, "allocated": 4096},
                        },
                        {
                            "extension": ".rs",
                            "files": 1,
                            "bytes": 36,
                            "allocated": 4096,
                            "ignored": {"files": 0, "bytes": 0, "allocated": 0},
                        },
                    ],
                },
                {
                    "view": "files",
                    "bound": None,
                    "files": [
                        {
                            "path": "dist",
                            "kind": "dir",
                            "bytes": 0,
                            "allocated": 0,
                            "time_ns": 0,
                            "mtime_ns": 0,
                            "sort_value": None,
                            "changed_ns": None,
                            "classification": None,
                            "ignored": True,
                        },
                        {
                            "path": "src",
                            "kind": "dir",
                            "bytes": 0,
                            "allocated": 0,
                            "time_ns": 0,
                            "mtime_ns": 0,
                            "sort_value": None,
                            "changed_ns": None,
                            "classification": None,
                            "ignored": None,
                        },
                    ],
                },
            ]
        )
    )
    summary_section, tree_section, extensions_section, files_section = report.sections
    assert isinstance(summary_section, SummarySection)
    assert summary_section.summary.ignored == IgnoredTally(1, 1, 128, 4096)
    assert isinstance(tree_section, TreeSection)
    assert tree_section.tree is not None
    assert tree_section.tree.ignored == IgnoredTally(1, 1, 128, 4096)
    assert tree_section.tree.entry_ignored is False
    assert tree_section.tree.children[0].ignored == IgnoredTally(1, 0, 128, 4096)
    assert tree_section.tree.children[0].entry_ignored is True
    assert isinstance(extensions_section, ExtensionsSection)
    assert extensions_section.share_omitted == 3
    gz, rs = extensions_section.extensions
    assert gz.ignored == ExtensionTally(1, 128, 4096)
    assert rs.ignored == ExtensionTally(0, 0, 0), "a zero share is not null"
    assert isinstance(files_section, FilesSection)
    assert [row.ignored for row in files_section.files] == [True, None]

    malformed = {**summary, "newest_file_time_ns": 2, "ignored": 1}
    with pytest.raises(TypeError, match="ignored"):
        report_from_dict(_envelope([{"view": "summary", "summary": malformed}]))


def test_metadata_only_metric_rows_keep_unrequested_units_absent() -> None:
    row = {
        "id": "total",
        "family": "unknown",
        "files": 1,
        "bytes": 1,
        "allocated": 1,
        "share": {"numerator": 1, "denominator": 1},
        "metrics": {},
        "coverage": {},
        "detection": {
            "sources": {"unknown": 1},
            "confidence": {"unknown": 1},
            "flags": {"generated": 0, "vendored": 0, "documentation": 0},
        },
    }
    report = report_from_dict(
        _envelope(
            [
                {
                    "view": "types",
                    "metrics": {
                        "group": "type",
                        "share_metric": "allocated_bytes",
                        "bound": None,
                        "share_omitted": 2,
                        "total": row,
                        "rows": [],
                    },
                }
            ]
        )
    )
    section = report.sections[0]
    assert isinstance(section, fdu.MetricsSection)
    assert section.share_omitted == 2
    assert section.total.metrics == fdu.MetricValues()
    assert section.total.lines_coverage is None
    assert section.total.code_coverage is None
    assert section.total.words_coverage is None
    assert section.total.pages is None


@pytest.mark.parametrize(
    ("native_error", "public_error"),
    [
        (ValueError("bad option"), InvalidArgumentError),
        (OSError(2, "missing", "root"), FilesystemError),
        (RuntimeError("native failure"), FduError),
    ],
)
def test_native_failures_use_the_public_exception_hierarchy(
    native_error: Exception,
    public_error: type[Exception],
) -> None:
    def fail() -> None:
        raise native_error

    with pytest.raises(public_error):
        _call(fail)


@pytest.mark.parametrize(
    ("native_error", "public_error"),
    [
        (ValueError("bad option"), InvalidArgumentError),
        (OverflowError("can't convert negative int to unsigned"), InvalidArgumentError),
        (OSError(2, "missing", "root"), FilesystemError),
        # A poisoned index, or any other operational failure the binding does not type,
        # is still an opened-root failure a caller can catch as one.
        (RuntimeError("index lock poisoned"), opened.OpenedIndexError),
    ],
)
def test_opened_failures_use_the_opened_exception_hierarchy(
    native_error: Exception,
    public_error: type[Exception],
) -> None:
    def fail() -> None:
        raise native_error

    with pytest.raises(public_error):
        _opened_call(fail)


def test_a_scope_this_build_cannot_honour_is_a_refused_request(tmp_path: Path) -> None:
    """An unsupported scan scope is an argument error, not the engine failing.

    The kind is what this pins. The same refusal exits 2 on the command line, and a caller
    here catches it as ``InvalidArgumentError``, which is a ``ValueError``; reporting it as
    an engine error on one surface and a refused request on the other made one request
    have two kinds of outcome, which is what the path-independence matrix measured for
    ``--one-filesystem`` on Windows.

    ``follow_symlinks`` is refused on every platform and ``one_filesystem`` only where the
    platform has no device identity, so the first case is how this is checked anywhere.
    """
    (tmp_path / "file.txt").write_text("contents", encoding="utf-8")

    with pytest.raises(InvalidArgumentError, match="follow_symlinks"):
        opened.OpenedIndex.open(tmp_path, opened.OpenedOptions(follow_symlinks=True))

    if sys.platform != "win32":
        return
    scope = ScanOptions(one_filesystem=True)
    for route in (fdu.report, fdu.open, fdu.scan):
        with pytest.raises(InvalidArgumentError, match="one_filesystem"):
            route(tmp_path, scan=scope)


def test_cache_models_read_wire_presence_without_native_padding() -> None:
    absent = cache_status_from_dict(
        {"path": "missing", "bytes": 0, "state": "absent", "content": []}
    )
    assert absent.root is None and absent.entries is None and absent.identity is None
    assert absent.stale_reason is None and absent.leftover_kind is None
    assert absent.content == ()
    stale = cache_status_from_dict(
        {
            "path": "stale",
            "bytes": 9,
            "state": "stale",
            "stale_reason": "other_engine",
            "format_version": None,
            "content": [
                {
                    "unit": "code",
                    "bytes": 4,
                    "state": "stale",
                    "stale_reason": "older_format",
                    "format_version": 1,
                },
                {
                    "unit": "structure",
                    "bytes": 5,
                    "state": "stale",
                    "stale_reason": "other_engine",
                    "format_version": None,
                },
                {
                    "unit": None,
                    "bytes": 6,
                    "state": "stale",
                    "stale_reason": "older_format",
                    "format_version": 8,
                },
            ],
        }
    )
    assert stale.stale_reason is fdu.StaleReason.OTHER_ENGINE
    code, later, legacy = stale.content
    assert code.unit is fdu.ContentUnit.CODE
    assert code.format_version == 1 and code.identity is None
    # A unit a later build added is named by its label, which no `ContentUnit` holds.
    assert later.unit == "structure" and not isinstance(later.unit, fdu.ContentUnit)
    assert later.stale_reason is fdu.StaleReason.OTHER_ENGINE
    # The single sidecar an earlier format wrote for every unit names none.
    assert legacy.unit is None and legacy.format_version == 8


def test_directory_listing_withdrawal_transition_is_typed() -> None:
    transition = opened._transition({"kind": "directory_incomplete", "path": "dir"})
    assert transition.kind is opened.StateTransitionKind.DIRECTORY_INCOMPLETE
    assert transition.path == Path("dir")
    assert transition.previous_freshness is None
    assert transition.current_freshness is None
    assert transition.previous_state is None
    assert transition.current_state is None


def test_a_report_carries_what_its_selection_admitted_beside_what_was_scanned() -> None:
    wire = _envelope([])
    wire["selected"] = {"files": 3, "dirs": 1, "bytes": 350, "allocated": 1536}
    wire["scanned"] = {"files": 5, "dirs": 3, "bytes": 657, "allocated": 2560}
    report = report_from_dict(wire)
    assert report.selected == fdu.EntryTotals(files=3, dirs=1, bytes=350, allocated=1536)
    assert report.scanned == fdu.EntryTotals(files=5, dirs=3, bytes=657, allocated=2560)
    with pytest.raises(TypeError, match="selected and scanned"):
        report_from_dict({**wire, "selected": [3]})


def test_an_ages_section_decodes_every_band_with_its_window_and_cumulative_tally() -> None:
    def band(name: str, since: int | None, before: int | None, files: int) -> dict[str, object]:
        tally = {"files": files, "bytes": 10 * files, "allocated": 512 * files, "ignored": None}
        return {
            "band": name,
            "since_age_ns": since,
            "before_age_ns": before,
            "since_ns": None if since is None else 1_000_000 - since,
            "before_ns": None if before is None else 1_000_000 - before,
            "since_at": "not consulted",
            "before_at": "not consulted",
            **tally,
            "cumulative": tally,
        }

    section = {
        "view": "ages",
        "bands": [band("future", 0, None, 1), band("over 3y", None, 94_672_800_000_000_000, 2)],
        "total": {"files": 3, "bytes": 30, "allocated": 1536, "ignored": None},
    }
    wire = _envelope([section])
    report = report_from_dict(wire)
    ages = report.sections[0]
    assert isinstance(ages, fdu.AgesSection)
    assert (ages.view, ages.total.files) == (fdu.View.AGES, 3)
    # The clock is the request's, named once for the whole report.
    assert report.request.time is fdu.TimeBasis.CHANGED
    future, oldest = ages.bands
    assert (future.band, future.since_age_ns, future.before_age_ns) == ("future", 0, None)
    assert future.since_at == datetime(1970, 1, 1, 0, 0, 0, 1000, tzinfo=UTC)
    assert future.cumulative == future.tally
    assert (oldest.since_age_ns, oldest.since_at) == (None, None)
    modified = {**wire, "request": {**wire["request"], "time": "modified"}}  # type: ignore[dict-item]
    assert report_from_dict(modified).request.time is fdu.TimeBasis.MODIFIED


def test_a_volumes_section_decodes_capacity_and_what_the_report_counted() -> None:
    row = {
        "device": 2049,
        "path": "",
        "also_entered": [],
        "filesystem": "apfs",
        "capacity_bytes": 1000,
        "available_bytes": 250,
        "shares_pool": True,
        "unknown_reason": None,
        "counted": {"files": 3, "bytes": 30, "allocated": 4096},
    }
    unknown = {
        **row,
        "path": "mnt",
        "also_entered": [
            {"path": "mnt2"},
            {"path": "caf\ufffd", "path_raw": {"encoding": "unix-bytes", "hex": "636166ff"}},
        ],
        "filesystem": None,
        "capacity_bytes": None,
        "available_bytes": None,
        "shares_pool": None,
        "unknown_reason": "capacity was not observed",
    }
    section = {
        "view": "volumes",
        "observed_at_ns": 1_000,
        "observed_at": "not consulted",
        "volumes": [row, unknown],
    }
    volumes = report_from_dict(_envelope([section])).sections[0]
    assert isinstance(volumes, fdu.VolumesSection)
    assert volumes.observed_at == datetime(1970, 1, 1, 0, 0, 0, 1, tzinfo=UTC)
    known, missing = volumes.volumes
    assert (known.capacity_bytes, known.available_bytes, known.shares_pool) == (1000, 250, True)
    assert known.counted.files == 3 and known.root is None
    assert (missing.capacity_bytes, missing.unknown_reason) == (None, "capacity was not observed")
    # Every other path a filesystem was entered at is named, as a row's path is, so a
    # consumer can say where the rest of what it counted is.
    assert known.also_entered == ()
    if os.name == "posix":
        assert missing.also_entered == (
            fdu.VolumeEntered(Path("mnt2")),
            fdu.VolumeEntered(Path(os.fsdecode(b"caf\xff"))),
        )
    # Over several roots, each names its root's position, as the row does.
    several = {
        **row,
        "root": 0,
        "also_entered": [{"root": 1, "path": ""}, {"root": 0, "path": "b"}],
    }
    decoded = report_from_dict(_envelope([{**section, "volumes": [several]}])).sections[0]
    assert isinstance(decoded, fdu.VolumesSection)
    assert decoded.volumes[0].also_entered == (
        fdu.VolumeEntered(Path(""), root=1),
        fdu.VolumeEntered(Path("b"), root=0),
    )
    # What a report counted is always known, even where capacity is not.
    with pytest.raises(TypeError, match="counted tally"):
        report_from_dict(_envelope([{**section, "volumes": [{**row, "counted": None}]}]))
    with pytest.raises(TypeError, match="also_entered"):
        report_from_dict(_envelope([{**section, "volumes": [{**row, "also_entered": 0}]}]))


def test_fields_every_report_carries_are_required_rather_than_defaulted() -> None:
    # A missing field is a wire from another schema, not an unknown value: decoding it as
    # `None` would read an old report's rows as change times never observed.
    wire = _envelope([])
    for field in ("selected", "scanned"):
        with pytest.raises(KeyError, match=field):
            report_from_dict({key: value for key, value in wire.items() if key != field})
    row = {
        "path": "a",
        "kind": "file",
        "bytes": 1,
        "allocated": 1,
        "time_ns": 0,
        "mtime_ns": 0,
        "files": None,
        "dirs": None,
        "complete": None,
        "age_ns": 0,
        "ignored": None,
        "sort_value": None,
        "classification": None,
    }
    section = {"view": "files", "files": [row]}
    with pytest.raises(KeyError, match="changed_ns"):
        report_from_dict(_envelope([section]))
    files = report_from_dict(_envelope([{**section, "files": [{**row, "changed_ns": None}]}]))
    listed = files.sections[0]
    assert isinstance(listed, fdu.FilesSection)
    assert listed.files[0].changed_ns is None


def test_a_stream_upsert_carries_both_raw_clocks_and_renders_them() -> None:
    """A watch upsert gives the change time that admitted it beside its modification time,
    absent where the status change was not observed, and renders as the stream does."""
    upsert = {"op": "upsert", "path": "a.txt", "clock": 3, "kind": "file", "mtime_ns": 10}
    blind = _change(upsert)
    assert (blind.mtime_ns, blind.changed_ns) == (10, None)
    timed = _change({**upsert, "changed_ns": 20})
    assert (timed.mtime_ns, timed.changed_ns) == (10, 20)
    line = timed.render(fdu.Format.JSONL)
    assert '"mtime_ns": 10, "changed_ns": 20' in line, line
    assert "changed_ns" not in blind.render(fdu.Format.JSONL)


def test_type_mix_on_non_directory_view_names_requested_bound(tmp_path: Path) -> None:
    (tmp_path / "a.txt").write_text("hello", encoding="utf-8")
    for bound, expected in [(2, '"2"'), (fdu.Bound.ALL, '"all"')]:
        with pytest.raises(
            fdu.InvalidArgumentError,
            match=f"invalid type_mix {expected}: requires a view with directory rows: list, files, or tree",
        ):
            fdu.report(
                tmp_path,
                fdu.Query(
                    views=(fdu.View.SUMMARY,),
                    selection=fdu.Selection(type_mix=bound),
                ),
                cache=fdu.CachePolicy.OFF,
            )


def test_validate_report_schema_supports_dual_v14_and_v15_section_versions() -> None:
    summary_section: dict[str, object] = {
        "view": "summary",
        "summary": {
            "files": 2,
            "dirs": 1,
            "bytes": 100,
            "allocated": 4096,
            "newest_file_time_ns": 10,
            "ignored": None,
            "symlinks": 3,
            "others": 1,
            "incomplete_dirs": 2,
            "children_complete": False,
        },
    }
    v15 = _envelope([summary_section])
    version, versions = validate_report_schema(v15)
    assert version == 15
    assert versions == {"envelope": 15, "summary": 15}
    parsed_v15 = report_from_dict(v15)
    assert parsed_v15.section_versions == {"envelope": 15, "summary": 15}
    summary = parsed_v15.sections[0]
    assert isinstance(summary, SummarySection)
    assert (
        summary.summary.symlinks,
        summary.summary.others,
        summary.summary.incomplete_dirs,
        summary.summary.children_complete,
    ) == (3, 1, 2, False)

    # Legacy fdu.report/14 without section_versions still decodes cleanly.
    v14 = {key: val for key, val in v15.items() if key != "section_versions"}
    v14["schema"] = "fdu.report/14"
    version14, versions14 = validate_report_schema(v14)
    assert (version14, versions14) == (14, {})
    assert report_from_dict(v14).schema == "fdu.report/14"

    # Simulated future fdu.report/16 where only an unconsumed section bumped:
    # readers checking only consumed sections accept it.
    v16 = {
        **v15,
        "schema": "fdu.report/16",
        "section_versions": {"envelope": 15, "summary": 15, "volumes": 16, "future_view": 16},
    }
    version16, versions16 = validate_report_schema(v16, consumed_sections=("summary",))
    assert version16 == 16 and versions16["volumes"] == 16
    with pytest.raises(ValueError, match="unsupported report section 'volumes' version 16"):
        validate_report_schema(v16, consumed_sections=("summary", "volumes"))
    with pytest.raises(ValueError, match="unsupported report section 'future_view'"):
        validate_report_schema(v16, consumed_sections=("future_view",))

    # Envelope bump or missing section_versions on /15+ must be rejected.
    with pytest.raises(ValueError, match="unsupported report envelope version 16"):
        validate_report_schema(
            {**v15, "schema": "fdu.report/16", "section_versions": {"envelope": 16, "summary": 15}}
        )
    with pytest.raises(ValueError, match="requires a section_versions mapping"):
        validate_report_schema({key: val for key, val in v15.items() if key != "section_versions"})


def test_ignored_from_and_extension_level_decode_on_report_sections() -> None:
    wire = _envelope(
        [
            {
                "view": "extensions",
                "level": "logical",
                "bound": None,
                "share_omitted": 0,
                "extensions": [
                    {
                        "extension": ".d.ts",
                        "files": 1,
                        "bytes": 12,
                        "allocated": 4096,
                        "ignored": None,
                    }
                ],
            },
            {
                "view": "files",
                "bound": None,
                "files": [
                    {
                        "path": "a/b.txt",
                        "portable_path": "a/b.txt",
                        "kind": "file",
                        "bytes": 1,
                        "allocated": 1,
                        "time_ns": 0,
                        "mtime_ns": 0,
                        "changed_ns": 0,
                        "ignored": True,
                        "ignored_from": 0,
                        "sort_value": None,
                        "classification": None,
                    },
                    {
                        "path": "c.txt",
                        "portable_path": "c.txt",
                        "kind": "file",
                        "bytes": 1,
                        "allocated": 1,
                        "time_ns": 0,
                        "mtime_ns": 0,
                        "changed_ns": 0,
                        "ignored": False,
                        "ignored_from": "not_ignored",
                        "sort_value": None,
                        "classification": None,
                    },
                    {
                        "path": "d.txt",
                        "portable_path": "d.txt",
                        "kind": "file",
                        "bytes": 1,
                        "allocated": 1,
                        "time_ns": 0,
                        "mtime_ns": 0,
                        "changed_ns": 0,
                        "ignored": None,
                        "ignored_from": "unknown",
                        "sort_value": None,
                        "classification": None,
                    },
                ],
            },
        ]
    )
    report = report_from_dict(wire)
    ext_section, files_section = report.sections
    assert isinstance(ext_section, ExtensionsSection)
    assert ext_section.level is ExtensionLevel.LOGICAL
    assert isinstance(files_section, FilesSection)
    assert [row.ignored_from for row in files_section.files] == [
        IgnoredFrom.at_depth(0),
        IgnoredFrom.not_ignored(),
        IgnoredFrom.unknown(),
    ]
    assert [row.portable_path for row in files_section.files] == [
        PortablePath.parse("a/b.txt"),
        PortablePath.parse("c.txt"),
        PortablePath.parse("d.txt"),
    ]
    assert IgnoredFromState.DEPTH.value == "depth"
