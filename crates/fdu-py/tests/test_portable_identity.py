"""Round-trip and collision tests for PortablePath and explicit EntryPath inputs."""

from __future__ import annotations

import os
import sys
import time
from pathlib import Path

import fdu
import pytest
from fdu import InvalidArgumentError, PortablePath, opened


def _wait_ready(index: opened.OpenedIndex) -> opened.ReadResponse:
    deadline = time.monotonic() + 30.0
    while time.monotonic() < deadline:
        response = index.state()
        if response.state.coverage.kind is opened.CoverageKind.COMPLETE:
            return response
        time.sleep(0.002)
    raise AssertionError("opened root did not complete discovery in time")


def test_portable_path_validation_and_reexport() -> None:
    assert PortablePath is fdu.PortablePath
    assert PortablePath is opened.PortablePath

    assert PortablePath("") == ""
    assert PortablePath.parse("dir/a%25b.py") == "dir/a%25b.py"
    assert PortablePath("caf\u00e9/na\u00efve.txt") == "caf\u00e9/na\u00efve.txt"
    assert isinstance(PortablePath("a"), PortablePath)
    assert isinstance(PortablePath("a"), str)

    with pytest.raises(TypeError):
        PortablePath(123)  # type: ignore[arg-type]

    for bad in (
        "/",
        "/a",
        "a/",
        "a//b",
        ".",
        "..",
        "./a",
        "a/../b",
        "a\\b.py",
        "a\0b.py",
        "a%b.py",
        "a%2",
        "a%41.py",
        "a%2f.py",
        "a%2F.py",
        "a%00.py",
        "a%5c.py",
        "caf%C3%A9.txt",
    ):
        with pytest.raises(InvalidArgumentError, match="portable path"):
            PortablePath.parse(bad)


def test_percent_collision_round_trips_without_aliasing(tmp_path: Path) -> None:
    root = tmp_path / "root"
    root.mkdir()
    (root / "a%b.py").write_bytes(b"111")
    (root / "a%25b.py").write_bytes(b"22222")
    (root / "dir%one").mkdir()
    (root / "dir%one" / "child.txt").write_bytes(b"cc")
    (root / "dir%25one").mkdir()
    (root / "dir%25one" / "other.txt").write_bytes(b"oooo")

    with opened.OpenedIndex.open(root) as index:
        _wait_ready(index)
        page_res = index.read(opened.Flat()).results[0]
        assert isinstance(page_res, opened.FlatResult)
        by_native = {row.path: row for row in page_res.value.rows}

        row_pct = by_native[Path("a%b.py")]
        row_lit = by_native[Path("a%25b.py")]
        assert isinstance(row_pct.portable_path, PortablePath)
        assert row_pct.portable_path == "a%25b.py"
        assert row_lit.portable_path == "a%2525b.py"

        # Passing returned PortablePath selects the exact original file without aliasing,
        # whereas passing a plain str or Path is strictly literal native.
        resp = index.read(
            opened.Lookup(row_pct.portable_path),
            opened.Lookup(row_lit.portable_path),
            opened.Lookup("a%25b.py"),
            opened.Lookup(Path("a%b.py")),
            opened.Lookup.portable("a%25b.py"),
            opened.Lookup.native("a%25b.py"),
            opened.DirectoryRollUp(by_native[Path("dir%one")].portable_path),
            opened.DirectoryRollUp("dir%25one"),
            opened.Tree(by_native[Path("dir%one")].portable_path),
            opened.Tree("dir%25one"),
        )
        r = resp.results
        assert isinstance(r[0], opened.LookupResult) and r[0].value.value is not None
        assert r[0].value.value.path == Path("a%b.py") and r[0].value.value.attrs.size == 3
        assert isinstance(r[1], opened.LookupResult) and r[1].value.value is not None
        assert r[1].value.value.path == Path("a%25b.py") and r[1].value.value.attrs.size == 5
        assert isinstance(r[2], opened.LookupResult) and r[2].value.value is not None
        assert r[2].value.value.path == Path("a%25b.py") and r[2].value.value.attrs.size == 5
        assert isinstance(r[3], opened.LookupResult) and r[3].value.value is not None
        assert r[3].value.value.path == Path("a%b.py") and r[3].value.value.attrs.size == 3
        assert isinstance(r[4], opened.LookupResult) and r[4].value.value is not None
        assert r[4].value.value.path == Path("a%b.py")
        assert isinstance(r[5], opened.LookupResult) and r[5].value.value is not None
        assert r[5].value.value.path == Path("a%25b.py")

        assert isinstance(r[6], opened.RollUpResult) and r[6].value.value is not None
        assert r[6].value.value.all.bytes == 2
        assert isinstance(r[7], opened.RollUpResult) and r[7].value.value is not None
        assert r[7].value.value.all.bytes == 4

        assert isinstance(r[8], opened.TreeResult) and r[8].value.value is not None
        assert [row.path for row in r[8].value.value.rows] == [Path("dir%one/child.txt")]
        assert isinstance(r[9], opened.TreeResult) and r[9].value.value is not None
        assert [row.path for row in r[9].value.value.rows] == [Path("dir%25one/other.txt")]

        # Refresh and prioritize also distinguish PortablePath from literal native str/Path.
        (root / "a%b.py").write_bytes(b"1111111")
        receipt = index.refresh([row_pct.portable_path])
        assert receipt.accepted == (Path("a%b.py"),)
        index.prioritize([by_native[Path("dir%one")].portable_path, "dir%25one"])


@pytest.mark.skipif(sys.platform == "win32", reason="POSIX filenames can contain backslashes")
def test_unix_backslash_round_trip_without_aliasing(tmp_path: Path) -> None:
    root = tmp_path / "root"
    root.mkdir()
    (root / "a\\b.py").write_bytes(b"bs")
    (root / "a%5Cb.py").write_bytes(b"lit5c")

    with opened.OpenedIndex.open(root) as index:
        _wait_ready(index)
        page_res = index.read(opened.Flat()).results[0]
        assert isinstance(page_res, opened.FlatResult)
        by_native = {row.path: row for row in page_res.value.rows}

        row_bs = by_native[Path("a\\b.py")]
        row_lit = by_native[Path("a%5Cb.py")]
        assert row_bs.portable_path == "a%5Cb.py"
        assert row_lit.portable_path == "a%255Cb.py"

        resp = index.read(
            opened.Lookup(row_bs.portable_path),
            opened.Lookup(row_lit.portable_path),
            opened.Lookup("a\\b.py"),
            opened.Lookup("a%5Cb.py"),
        )
        paths = [
            res.value.value.path
            for res in resp.results
            if isinstance(res, opened.LookupResult) and res.value.value is not None
        ]
        assert paths == [
            Path("a\\b.py"),
            Path("a%5Cb.py"),
            Path("a\\b.py"),
            Path("a%5Cb.py"),
        ]


@pytest.mark.skipif(sys.platform == "win32", reason="Unix raw non-UTF-8 byte filenames")
def test_unix_non_utf8_round_trip_without_aliasing(tmp_path: Path) -> None:
    raw_name = os.fsdecode(b"caf\xff.txt")
    raw_root = tmp_path / "raw_root"
    raw_root.mkdir()
    try:
        (raw_root / raw_name).write_bytes(b"raw")
    except OSError:
        pytest.skip("filesystem refuses non-UTF-8 filenames (e.g. macOS APFS)")
    (raw_root / "caf%FF.txt").write_bytes(b"literal")

    with opened.OpenedIndex.open(raw_root) as index:
        _wait_ready(index)
        resp = index.read(
            opened.Lookup.portable("caf%FF.txt"),
            opened.Lookup.portable("caf%25FF.txt"),
            opened.Lookup.native("caf%FF.txt"),
        )
        sizes = [
            res.value.value.attrs.size
            for res in resp.results
            if isinstance(res, opened.LookupResult) and res.value.value is not None
        ]
        assert sizes == [3, 7, 7]
