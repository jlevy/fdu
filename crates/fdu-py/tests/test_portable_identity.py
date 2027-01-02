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
    (root / "d\\sub").mkdir()
    (root / "d\\sub" / "in_bs.txt").write_bytes(b"11")
    (root / "d%5Csub").mkdir()
    (root / "d%5Csub" / "in_lit.txt").write_bytes(b"2222")

    with opened.OpenedIndex.open(root) as index:
        _wait_ready(index)
        page_res = index.read(opened.Flat()).results[0]
        assert isinstance(page_res, opened.FlatResult)
        by_native = {row.path: row for row in page_res.value.rows}

        row_bs = by_native[Path("a\\b.py")]
        row_lit = by_native[Path("a%5Cb.py")]
        dir_bs = by_native[Path("d\\sub")]
        dir_lit = by_native[Path("d%5Csub")]
        assert row_bs.portable_path == "a%5Cb.py"
        assert row_lit.portable_path == "a%255Cb.py"
        assert row_bs.portable_path.to_native_path() == Path("a\\b.py")
        assert row_lit.portable_path.to_native_path() == Path("a%5Cb.py")

        resp = index.read(
            opened.Lookup(row_bs.portable_path),
            opened.Lookup(row_lit.portable_path),
            opened.Lookup("a\\b.py"),
            opened.Lookup("a%5Cb.py"),
            opened.DirectoryRollUp.portable(dir_bs.portable_path),
            opened.DirectoryRollUp.native("d%5Csub"),
            opened.Tree.portable(dir_bs.portable_path),
            opened.Tree.native("d%5Csub"),
        )
        r = resp.results
        paths = [
            res.value.value.path
            for res in r[:4]
            if isinstance(res, opened.LookupResult) and res.value.value is not None
        ]
        assert paths == [
            Path("a\\b.py"),
            Path("a%5Cb.py"),
            Path("a\\b.py"),
            Path("a%5Cb.py"),
        ]
        assert isinstance(r[4], opened.RollUpResult) and r[4].value.value is not None
        assert r[4].value.value.all.bytes == 2
        assert isinstance(r[5], opened.RollUpResult) and r[5].value.value is not None
        assert r[5].value.value.all.bytes == 4
        assert isinstance(r[6], opened.TreeResult) and r[6].value.value is not None
        assert [row.path for row in r[6].value.value.rows] == [Path("d\\sub/in_bs.txt")]
        assert isinstance(r[7], opened.TreeResult) and r[7].value.value is not None
        assert [row.path for row in r[7].value.value.rows] == [Path("d%5Csub/in_lit.txt")]

        receipt = index.refresh([row_bs.portable_path, dir_bs.portable_path])
        assert set(receipt.accepted) == {Path("a\\b.py"), Path("d\\sub")}
        index.prioritize([dir_bs.portable_path, dir_lit.portable_path])


def test_python_portable_path_parity_mode_equality_and_safety(tmp_path: Path) -> None:
    from pathlib import PurePosixPath

    # Subclass preservation (B4) and to_native_path() (A2).
    class SubPortable(PortablePath):
        pass

    base = PortablePath.parse("dir/a%25b.py")
    sub = SubPortable(base)
    assert type(sub) is SubPortable
    assert base.to_native_path() == Path("dir/a%b.py")
    assert PortablePath("").to_native_path() == Path("")

    # Mode-aware equality and hashing on Lookup, DirectoryRollUp, and Tree (B1).
    lp = opened.Lookup.portable("a%25b.py")
    ln = opened.Lookup("a%25b.py")
    ln2 = opened.Lookup.native("a%25b.py")
    assert lp != ln
    assert ln == ln2
    assert hash(ln) == hash(ln2)
    assert len({lp, ln, ln2}) == 2

    rp = opened.DirectoryRollUp.portable("dir%25one")
    rn = opened.DirectoryRollUp("dir%25one")
    rn2 = opened.DirectoryRollUp.native("dir%25one")
    assert rp != rn and rn == rn2 and len({rp, rn, rn2}) == 2

    tp = opened.Tree.portable("dir%25one")
    tn = opened.Tree("dir%25one")
    tn2 = opened.Tree.native("dir%25one")
    assert tp != tn and tn == tn2 and len({tp, tn, tn2}) == 2

    # .native() rejects PortablePath and preserves "" (A3).
    for cls in (opened.Lookup, opened.DirectoryRollUp, opened.Tree):
        with pytest.raises(TypeError, match="PortablePath"):
            cls.native(base)  # type: ignore[arg-type]
    assert opened.DirectoryRollUp() == opened.DirectoryRollUp.native()
    assert opened.DirectoryRollUp.native("").path == ""
    assert opened.Tree() == opened.Tree.native()
    assert opened.Tree.native("").path == ""
    assert opened.Lookup.native("").path == ""

    # FileRow.portable_path and TreeNode.portable_path parity (A2).
    root = tmp_path / "report_root"
    root.mkdir()
    (root / "a%b.py").write_bytes(b"111")
    report = fdu.report(root, query=fdu.Query(views=(fdu.View.FILES, fdu.View.TREE)))
    files_sec, tree_sec = report.sections
    assert isinstance(files_sec, fdu.FilesSection) and len(files_sec.files) == 1
    assert isinstance(files_sec.files[0].portable_path, PortablePath)
    assert files_sec.files[0].portable_path == "a%25b.py"
    assert isinstance(tree_sec, fdu.TreeSection) and tree_sec.tree is not None
    assert tree_sec.tree.portable_path == ""
    assert len(tree_sec.tree.children) == 1
    assert tree_sec.tree.children[0].portable_path == "a%25b.py"

    # PathLike accepted (B4), extra wire-dict keys rejected (A8), NUL rejected (B2),
    # and oversized invalid portable diagnostic bounded (C4).
    with opened.OpenedIndex.open(root) as index:
        _wait_ready(index)
        res = index.read(opened.Lookup(PurePosixPath("a%b.py"))).results[0]
        assert isinstance(res, opened.LookupResult) and res.value.value is not None
        assert res.value.value.path == Path("a%b.py")

        with pytest.raises(ValueError, match="exactly one"):
            index._native.read([{"kind": "lookup", "path": {"portable": "a%25b.py", "extra": 1}}])

        receipt = index.refresh(["a\0b"])
        assert receipt.accepted == ()
        assert len(receipt.rejected) == 1
        assert receipt.rejected[0].reason is opened.RefreshRejection.OUTSIDE_ROOT
        assert receipt.state.coverage.kind is opened.CoverageKind.COMPLETE
        assert receipt.state.freshness is opened.Freshness.FRESH

    with pytest.raises(InvalidArgumentError) as caught:
        PortablePath.parse("\x01" * 100_000 + "\0")
    assert len(str(caught.value)) < 2_048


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
