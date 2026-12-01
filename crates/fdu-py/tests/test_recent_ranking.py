"""``recent`` ranks gitignored files last through the Python surface, unless sorted.

With no sort chosen, ``recent`` ranks as it does through the CLI. The engine's tests pin
the ranking; this checks the public model carries the count of gitignored files the
ranking passed over, that reading no rules ranks by time alone, and that an explicit
``SortKey.TIME``, which is strict, gives time order alone on every route.
"""

from __future__ import annotations

import os
from pathlib import Path

import fdu
from fdu import opened

FILES = (
    (".gitignore", "deps/\n", 2001),
    ("src/main.rs", "fn main() {}\n", 2003),
    ("notes.md", "# Notes\n", 2004),
    ("deps/a.js", "a()\n", 2005),
    ("deps/b.js", "b()\n", 2006),
)


QUERY = fdu.Query(
    views=(fdu.View.RECENT,),
    selection=fdu.Selection(limit=1, time=fdu.TimeBasis.MODIFIED),
)

#: The same request with the sort chosen, which is strict: time order alone.
SORTED = fdu.Query(
    views=(fdu.View.RECENT,),
    selection=fdu.Selection(limit=1, time=fdu.TimeBasis.MODIFIED, sort=fdu.SortKey.TIME),
)

NOTE = "gitignored files rank last"


def fixture(root: Path) -> None:
    for name, contents, year in FILES:
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(contents)
        seconds = (year - 1970) * 365 * 86_400
        os.utime(path, (seconds, seconds))


def recent(root: Path, **scan: object) -> fdu.FilesSection:
    query = QUERY
    options = fdu.ScanOptions(**scan)  # pyright: ignore[reportArgumentType]
    section = fdu.report(root, query, scan=options).sections[0]
    assert isinstance(section, fdu.FilesSection)
    return section


def test_recent_ranks_gitignored_files_last_and_counts_them(tmp_path: Path) -> None:
    fixture(tmp_path)

    ranked = recent(tmp_path)
    assert [row.path for row in ranked.files] == [Path("notes.md")]
    assert ranked.ignored_demoted == 2

    by_time = recent(tmp_path, read_controls=False)
    assert [row.path for row in by_time.files] == [Path("deps/b.js")]
    assert by_time.ignored_demoted == 0


def opened_report(root: Path, query: fdu.Query) -> fdu.Report:
    with opened.OpenedIndex.open(root) as index:
        state = index.state()
        for _ in range(40):
            if state.state.coverage.kind is opened.CoverageKind.COMPLETE:
                break
            index.changes(state.change_cursor, timeout=0.25)
            state = index.state()
        result = index.read(opened.ReportProjection(query=query)).results[0]
    assert isinstance(result, opened.ReportResult)
    return result.value


def test_an_opened_root_ranks_recent_files_the_same_way(tmp_path: Path) -> None:
    fixture(tmp_path)
    report = opened_report(tmp_path, QUERY)

    section = report.sections[0]
    assert isinstance(section, fdu.FilesSection)
    assert [row.path for row in section.files] == [Path("notes.md")]
    assert section.ignored_demoted == 2
    assert any(NOTE in note for note in report.notes), report.notes


def test_an_explicit_time_sort_is_time_order_alone_on_every_route(tmp_path: Path) -> None:
    fixture(tmp_path)
    reports = {
        "fdu.report": fdu.report(tmp_path, SORTED),
        "Index.report": fdu.scan(tmp_path).report(SORTED),
        "opened.ReportProjection": opened_report(tmp_path, SORTED),
    }

    for route, report in reports.items():
        section = report.sections[0]
        assert isinstance(section, fdu.FilesSection), route
        assert [row.path for row in section.files] == [Path("deps/b.js")], route
        assert section.ignored_demoted == 0, route
        assert not any(NOTE in note for note in report.notes), (route, report.notes)
