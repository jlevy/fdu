"""``recent`` ranks gitignored files last through the Python surface, unless sorted.

With no sort chosen, ``recent`` ranks as it does through the CLI. The engine's tests pin
the ranking; this checks the public model carries the count of gitignored files the
ranking passed over, that reading no rules ranks by time alone, and that every explicit
``SortKey``, which is strict, gives that key's order alone on every route that serves it.
"""

from __future__ import annotations

import os
from pathlib import Path

import fdu
from fdu import opened

FILES = (
    # Gitignored, and the largest, the oldest, and the longest: under every key, in each
    # direction, a gitignored file orders ahead of one no rule ignores.
    ("deps/big.js", "x();\n" * 1_000, 2000),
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

NOTE = "gitignored files rank last"

#: The keys that need no analyzer, which an opened root, holding none, can serve.
METADATA_KEYS = (fdu.SortKey.SIZE, fdu.SortKey.COUNT, fdu.SortKey.TIME, fdu.SortKey.NAME)

#: Every analyzer, so that every content metric is a key.
ANALYSIS = fdu.AnalysisOptions(analyze=fdu.Analysis.ALL)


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


def opened_reports(root: Path, *queries: fdu.Query) -> list[fdu.Report]:
    reports: list[fdu.Report] = []
    with opened.OpenedIndex.open(root) as index:
        state = index.state()
        for _ in range(40):
            if state.state.coverage.kind is opened.CoverageKind.COMPLETE:
                break
            index.changes(state.change_cursor, timeout=0.25)
            state = index.state()
        # One read takes at most `MAX_READ_PROJECTIONS`, so the reports come in batches.
        for start in range(0, len(queries), opened.MAX_READ_PROJECTIONS):
            batch = queries[start : start + opened.MAX_READ_PROJECTIONS]
            read = index.read(*(opened.ReportProjection(query=query) for query in batch))
            for result in read.results:
                assert isinstance(result, opened.ReportResult)
                reports.append(result.value)
    return reports


def test_an_opened_root_ranks_recent_files_the_same_way(tmp_path: Path) -> None:
    fixture(tmp_path)
    [report] = opened_reports(tmp_path, QUERY)

    section = report.sections[0]
    assert isinstance(section, fdu.FilesSection)
    assert [row.path for row in section.files] == [Path("notes.md")]
    assert section.ignored_demoted == 2
    assert any(NOTE in note for note in report.notes), report.notes


def sorted_by(view: fdu.View, key: fdu.SortKey, *, reverse: bool, limit: int | str) -> fdu.Query:
    """``view`` over regular files, ordered by ``key``."""

    return fdu.Query(
        views=(view,),
        selection=fdu.Selection(
            limit=limit,
            time=fdu.TimeBasis.MODIFIED,
            size=fdu.SizeMetric.APPARENT,
            sort=key,
            reverse=reverse,
            kinds=(fdu.EntryKind.FILE,),
        ),
    )


def test_every_explicit_sort_is_that_order_alone_on_every_route(tmp_path: Path) -> None:
    """An explicit key gives ``recent`` exactly the order ``files`` lists its files in.

    At every bound, in either direction: no file is passed over and no note says one was.
    """

    fixture(tmp_path)
    index = fdu.scan(tmp_path, analysis=ANALYSIS)
    cases = [
        (key, reverse, limit)
        for key in METADATA_KEYS
        for reverse in (False, True)
        for limit in range(1, len(FILES) + 1)
    ]
    served_opened = dict(
        zip(
            cases,
            opened_reports(
                tmp_path,
                *(
                    sorted_by(fdu.View.RECENT, key, reverse=reverse, limit=limit)
                    for key, reverse, limit in cases
                ),
            ),
            strict=True,
        )
    )

    for key in fdu.SortKey:
        for reverse in (False, True):
            # `files` is a listing, which never ranks: the order an explicit key means.
            listing = index.report(sorted_by(fdu.View.FILES, key, reverse=reverse, limit="all"))
            listed = listing.sections[0]
            assert isinstance(listed, fdu.FilesSection)
            order = [row.path for row in listed.files]
            if key is fdu.SortKey.TIME:
                by_year = sorted(FILES, key=lambda file: file[2], reverse=True)
                newest_first = [Path(name) for name, _, _ in by_year]
                assert order == (newest_first[::-1] if reverse else newest_first)
            # The fixture bites: a gitignored file orders ahead of one no rule ignores, so
            # ranking gitignored files last would change some page.
            ignored = [row.ignored for row in listed.files]
            assert True in ignored and False in ignored, (key, reverse, ignored)
            last_unignored = len(ignored) - 1 - ignored[::-1].index(False)
            assert ignored.index(True) < last_unignored, (key, reverse, order)

            for limit in range(1, len(order) + 1):
                query = sorted_by(fdu.View.RECENT, key, reverse=reverse, limit=limit)
                reports = {
                    "fdu.report": fdu.report(tmp_path, query, analysis=ANALYSIS),
                    "Index.report": index.report(query),
                }
                if key in METADATA_KEYS:
                    reports["opened.ReportProjection"] = served_opened[key, reverse, limit]
                for route, report in reports.items():
                    case = (route, key, reverse, limit)
                    section = report.sections[0]
                    assert isinstance(section, fdu.FilesSection), case
                    assert [row.path for row in section.files] == order[:limit], case
                    assert section.ignored_demoted == 0, case
                    assert not any(NOTE in note for note in report.notes), (case, report.notes)
