"""``recent`` ranks gitignored files last, through the Python surface as through the CLI.

The engine's tests pin the ranking; this checks the public model carries the count of
gitignored files the ranking passed over, and that reading no rules ranks by time alone.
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


def test_an_opened_root_ranks_recent_files_the_same_way(tmp_path: Path) -> None:
    fixture(tmp_path)
    with opened.OpenedIndex.open(tmp_path) as index:
        state = index.state()
        for _ in range(40):
            if state.state.coverage.kind is opened.CoverageKind.COMPLETE:
                break
            index.changes(state.change_cursor, timeout=0.25)
            state = index.state()
        result = index.read(opened.ReportProjection(query=QUERY)).results[0]

    assert isinstance(result, opened.ReportResult)
    section = result.value.sections[0]
    assert isinstance(section, fdu.FilesSection)
    assert [row.path for row in section.files] == [Path("notes.md")]
    assert section.ignored_demoted == 2
