"""Opened-root rows reach Python as the public dataclasses, every field in its place.

The native module hands rows over positionally, so a field written out of order would
still decode into a well-typed ``Entry`` with a wrong value. Each field below is checked
against a fact the fixture fixed independently. Within every tuple the binding writes, no
two fields expect the same value (``distinct`` checks the ones the host supplies, such as
an inode or a change time), so no two fields can be exchanged without a failure here.
"""

from __future__ import annotations

import dataclasses
import os
from pathlib import Path

import fdu
import pytest
from fdu import EntryKind, IgnoredFrom, opened

ARCHIVE_MTIME_NS = 1_700_000_000_123_456_789
NESTED_MTIME_NS = 1_650_000_000_000_000_000
LOG_MTIME_NS = 1_600_000_000_000_000_000

# A portable path escapes `%`, so this file's two spellings differ.
ARCHIVE_NATIVE = Path("src", "release%.v2.zip")
ARCHIVE_PORTABLE = "src/release%25.v2.zip"

# A File Rollup registry whose kind, family, group, and content family all differ, and
# whose one declared extension is the last component of a longer logical extension, so
# each field of the archive's classification has its own value.
REGISTRY = """\
schema_version = 3
registry_revision = 1
max_extension_components = 2

[[group]]
id = "archives"
label = "Archives"
order = 10

[[group]]
id = "other"
label = "Other"
order = 20

[[family]]
id = "compressed"
label = "Compressed"
group = "archives"
order = 100
hue = 30.0

[[kind]]
id = "zip-archive"
family = "compressed"
content_family = "binary"
extensions = ["zip"]
filenames = []
shebangs = []
priority = 100
"""


def distinct(*values: object) -> None:
    """Fail unless no two expected values are equal, so an exchange of two would show."""
    assert len({repr(value) for value in values}) == len(values), values


@pytest.fixture
def tree(tmp_path: Path) -> Path:
    """`src` holds an unignored file, an ignored one, and a directory with a file in it.

    The ignored file makes the two roll-up partitions differ. The directory gives `dirs`
    a count unlike either file count, and unlike an allocated size of 0, which a file
    system that stores small files inline reports.
    """
    root = tmp_path / "root"
    (root / "src" / "nested").mkdir(parents=True)
    (root / ".gitignore").write_text("*.log\n")
    for relative, size, mtime_ns in (
        (ARCHIVE_NATIVE, 5, ARCHIVE_MTIME_NS),
        (Path("src", "nested", "lib.rs"), 3, NESTED_MTIME_NS),
        (Path("src", "debug.log"), 11, LOG_MTIME_NS),
    ):
        (root / relative).write_bytes(b"x" * size)
        os.utime(root / relative, ns=(mtime_ns, mtime_ns))
    return root


def settled(index: opened.OpenedIndex) -> None:
    state = index.state()
    for _ in range(40):
        if state.state.coverage.kind is opened.CoverageKind.COMPLETE:
            return
        index.changes(state.change_cursor, timeout=0.25)
        state = index.state()
    raise AssertionError("discovery did not complete")


def rows_by_path(index: opened.OpenedIndex) -> dict[str, opened.Entry]:
    page = opened.Page(limit=64, max_work=1_000)
    result = index.read(opened.Flat(shape=opened.RowShape.FULL, page=page)).results[0]
    assert isinstance(result, opened.FlatResult)
    assert result.value.next is None
    return {row.portable_path: row for row in result.value.rows}


def rollup_of(*files: opened.Entry) -> opened.RollUpSummary:
    """The roll-up of `src` over these files, beside its one subdirectory."""
    return opened.RollUpSummary(
        files=len(files),
        dirs=1,
        bytes=sum(file.attrs.size for file in files),
        allocated=sum(file.attrs.allocated for file in files),
        newest_mtime_ns=max(file.attrs.mtime_ns for file in files),
        newest_changed_ns=max(max(file.attrs.mtime_ns, file.attrs.ctime_ns) for file in files),
        symlinks=0,
        others=0,
        incomplete_dirs=0,
    )


def test_every_row_field_is_the_fact_it_names(tree: Path) -> None:
    options = opened.OpenedOptions(type_rules=REGISTRY)
    with opened.OpenedIndex.open(tree, options) as index:
        settled(index)
        rows = rows_by_path(index)
        lookup = index.read(opened.Lookup(ARCHIVE_NATIVE)).results[0]

    archive = rows[ARCHIVE_PORTABLE]
    distinct(ARCHIVE_NATIVE.as_posix(), ARCHIVE_PORTABLE)
    assert archive.path == ARCHIVE_NATIVE
    assert archive.portable_path == ARCHIVE_PORTABLE
    assert archive.kind is EntryKind.FILE
    stat = (tree / ARCHIVE_NATIVE).stat()
    assert (archive.attrs.size, archive.attrs.mtime_ns) == (5, ARCHIVE_MTIME_NS)
    if os.name == "posix":
        attrs = opened.Attributes(
            size=5,
            allocated=stat.st_blocks * 512,
            mtime_ns=ARCHIVE_MTIME_NS,
            ctime_ns=stat.st_ctime_ns,
            inode=stat.st_ino,
            dev=stat.st_dev,
        )
        distinct(*dataclasses.astuple(attrs))
        assert archive.attrs == attrs
    assert (archive.ignored, archive.children_complete) == (False, None)
    classification = opened.NameClassification(
        logical_extension=".v2.zip",
        canonical_extension=".zip",
        kind_id="zip-archive",
        family_id="compressed",
        group_id="archives",
        content_family="binary",
    )
    distinct(*dataclasses.astuple(classification))
    assert archive.classification == classification
    assert archive.rollup is None
    assert archive.ignored_from is None
    # A lookup returns the same row through the same decoding.
    assert isinstance(lookup, opened.LookupResult)
    assert lookup.value.value == archive

    log = rows["src/debug.log"]
    assert (log.kind, log.attrs.size, log.attrs.mtime_ns, log.ignored) == (
        EntryKind.FILE,
        11,
        LOG_MTIME_NS,
        True,
    )
    assert log.classification is not None
    assert log.classification.logical_extension == ".log"

    directory = rows["src"]
    assert directory.kind is EntryKind.DIR
    assert directory.classification is None
    assert (directory.ignored, directory.children_complete) == (False, True)
    nested = rows["src/nested/lib.rs"]
    rollup = opened.PartitionRollUpSummary(
        all=rollup_of(archive, nested, log),
        unignored=rollup_of(archive, nested),
    )
    distinct(rollup.all, rollup.unignored)
    for summary in (rollup.all, rollup.unignored):
        distinct(
            summary.files,
            summary.dirs,
            summary.bytes,
            summary.allocated,
            summary.newest_mtime_ns,
            summary.newest_changed_ns,
        )
        assert (summary.symlinks, summary.others, summary.incomplete_dirs) == (0, 0, 0)
    assert directory.rollup == rollup


def test_ignored_from_row_shape_reports_zero_based_depth(tree: Path) -> None:
    page = opened.Page(limit=64, max_work=1_000)
    with opened.OpenedIndex.open(tree) as index:
        settled(index)
        result = index.read(
            opened.Flat(shape=opened.RowShape.FULL_WITH_IGNORED_FROM, page=page),
            opened.Lookup("src/debug.log", include_ignored_from=True),
            opened.Lookup(ARCHIVE_NATIVE, include_ignored_from=True),
        ).results
    flat_res, lookup_log, lookup_archive = result
    assert isinstance(flat_res, opened.FlatResult)
    by_path = {row.portable_path: row for row in flat_res.value.rows}
    assert by_path[ARCHIVE_PORTABLE].ignored_from == IgnoredFrom.not_ignored()
    assert by_path["src/debug.log"].ignored_from == IgnoredFrom.at_depth(1)
    assert isinstance(lookup_log, opened.LookupResult) and lookup_log.value.value is not None
    assert lookup_log.value.value.ignored_from == IgnoredFrom.at_depth(1)
    assert (
        isinstance(lookup_archive, opened.LookupResult) and lookup_archive.value.value is not None
    )
    assert lookup_archive.value.value.ignored_from == IgnoredFrom.not_ignored()
    assert isinstance(fdu.Filter(), fdu.Filter)


def test_rows_are_still_the_public_frozen_dataclasses(tree: Path) -> None:
    with opened.OpenedIndex.open(tree) as index:
        settled(index)
        archive = rows_by_path(index)[ARCHIVE_PORTABLE]

    assert type(archive) is opened.Entry
    assert dataclasses.is_dataclass(archive)
    assert type(archive.attrs) is opened.Attributes
    assert type(archive.classification) is opened.NameClassification
    with pytest.raises(dataclasses.FrozenInstanceError):
        archive.ignored = True  # pyright: ignore[reportAttributeAccessIssue]
    assert dataclasses.replace(archive, ignored=True).ignored is True
    assert dataclasses.asdict(archive)["attrs"]["size"] == 5
    assert hash(archive) == hash(dataclasses.replace(archive))
