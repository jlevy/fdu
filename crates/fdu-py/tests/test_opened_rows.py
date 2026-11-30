"""Opened-root rows reach Python as the public dataclasses, every field in its place.

The native module hands rows over positionally, so a field written out of order would
still decode into a well-typed ``Entry`` with a wrong value. Each field below is checked
against a fact the fixture fixed independently, and the fixture keeps those facts
distinct, so no two fields can be exchanged without a failure here.
"""

from __future__ import annotations

import dataclasses
import os
from pathlib import Path

import pytest
from fdu import EntryKind, opened

SOURCE_MTIME_NS = 1_700_000_000_123_456_789
LOG_MTIME_NS = 1_600_000_000_000_000_000


@pytest.fixture
def tree(tmp_path: Path) -> Path:
    root = tmp_path / "root"
    (root / "src").mkdir(parents=True)
    (root / "src" / "lib.rs").write_bytes(b"x" * 5)
    os.utime(root / "src" / "lib.rs", ns=(SOURCE_MTIME_NS, SOURCE_MTIME_NS))
    (root / "app.log").write_bytes(b"y" * 11)
    os.utime(root / "app.log", ns=(LOG_MTIME_NS, LOG_MTIME_NS))
    (root / ".gitignore").write_text("*.log\n")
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


def test_every_row_field_is_the_fact_it_names(tree: Path) -> None:
    with opened.OpenedIndex.open(tree) as index:
        settled(index)
        rows = rows_by_path(index)
        lookup = index.read(opened.Lookup("src/lib.rs")).results[0]

    source = rows["src/lib.rs"]
    assert source.path == Path("src/lib.rs")
    assert source.kind is EntryKind.FILE
    stat = (tree / "src" / "lib.rs").stat()
    assert (source.attrs.size, source.attrs.mtime_ns) == (5, SOURCE_MTIME_NS)
    if os.name == "posix":
        assert source.attrs == opened.Attributes(
            size=5,
            allocated=stat.st_blocks * 512,
            mtime_ns=SOURCE_MTIME_NS,
            ctime_ns=stat.st_ctime_ns,
            inode=stat.st_ino,
            dev=stat.st_dev,
        )
    assert source.ignored is False
    assert source.classification == opened.NameClassification(
        logical_extension=".rs",
        canonical_extension=".rs",
        kind_id="rust",
        family_id=None,
        group_id=None,
        content_family="code",
    )
    assert source.rollup is None
    assert source.children_complete is None
    # A lookup returns the same row through the same decoding.
    assert isinstance(lookup, opened.LookupResult)
    assert lookup.value.value == source

    log = rows["app.log"]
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
    assert directory.children_complete is True
    assert directory.rollup is not None
    for partition in (directory.rollup.all, directory.rollup.unignored):
        assert (partition.files, partition.dirs, partition.bytes) == (1, 0, 5)
        assert partition.allocated == source.attrs.allocated
        assert partition.newest_mtime_ns == SOURCE_MTIME_NS
        assert partition.newest_changed_ns == max(SOURCE_MTIME_NS, source.attrs.ctime_ns)


def test_rows_are_still_the_public_frozen_dataclasses(tree: Path) -> None:
    with opened.OpenedIndex.open(tree) as index:
        settled(index)
        source = rows_by_path(index)["src/lib.rs"]

    assert type(source) is opened.Entry
    assert dataclasses.is_dataclass(source)
    assert type(source.attrs) is opened.Attributes
    assert type(source.classification) is opened.NameClassification
    with pytest.raises(dataclasses.FrozenInstanceError):
        source.ignored = True  # pyright: ignore[reportAttributeAccessIssue]
    assert dataclasses.replace(source, ignored=True).ignored is True
    assert dataclasses.asdict(source)["attrs"]["size"] == 5
    assert hash(source) == hash(dataclasses.replace(source))
