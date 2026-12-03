"""Detailed root clears retain the engine's unreadable-sidecar outcome."""

from __future__ import annotations

import importlib.util
import os
from dataclasses import FrozenInstanceError
from pathlib import Path
from types import ModuleType, SimpleNamespace

import fdu
import pytest
from fdu import _native


def test_detailed_clear_converts_native_paths_without_changing_the_boolean_api(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    root = tmp_path / "root"
    cache = tmp_path / "cache"
    left = cache / os.fsdecode(b"unreadable-\xff.code.bin")

    def clear(native_root: Path, *, cache_dir: Path) -> dict[str, object]:
        assert (native_root, cache_dir) == (root, cache)
        return {"removed": True, "left": [os.fspath(left)]}

    monkeypatch.setattr(_native, "clear_snapshot", clear, raising=False)
    cleared = fdu.clear_snapshot(root, cache_dir=cache)
    assert cleared == fdu.SnapshotClear(removed=True, left=(left,))
    with pytest.raises(FrozenInstanceError):
        cleared.removed = False  # type: ignore[misc]
    monkeypatch.setattr(_native, "clear_cache", lambda *_args, **_kwargs: False)
    assert fdu.clear_cache(root, cache_dir=cache) is False


def _parity_cli() -> ModuleType:
    path = Path(__file__).resolve().parents[3] / "tests/parity/py/parity_cli.py"
    spec = importlib.util.spec_from_file_location("parity_cli_cache_clear", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_parity_clear_names_every_unreadable_sidecar(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    parity = _parity_cli()
    args = parity.Args()
    args.root = str(tmp_path / "root")
    args.cache_clear = "root"
    args.cache_dir = str(tmp_path / "cache")
    path = tmp_path / "cache" / "snapshot.metadata.bin"
    left = (
        path.with_name("snapshot.code.analysis.bin"),
        path.with_name("snapshot.words.analysis.bin"),
    )
    monkeypatch.setattr(fdu, "cache_path", lambda *_args, **_kwargs: path)
    monkeypatch.setattr(
        fdu,
        "clear_snapshot",
        lambda *_args, **_kwargs: SimpleNamespace(removed=True, left=left),
        raising=False,
    )
    monkeypatch.setattr(fdu, "clear_cache", lambda *_args, **_kwargs: True)
    monkeypatch.setattr(fdu, "cache_status", lambda *_args, **_kwargs: None)
    assert parity.run_cache_lifecycle(args) == 0
    assert capsys.readouterr().out.splitlines() == [
        f"Cache file: {path}",
        "Cache cleared.",
        *(
            f"Left in place: {sidecar}, which fdu may not read to tell it is its own."
            for sidecar in left
        ),
    ]


def test_detailed_clear_preserves_unreadable_sidecars(tmp_path: Path) -> None:
    if os.name != "posix":
        pytest.skip("requires Unix permission bits")
    root = tmp_path / "root"
    root.mkdir()
    (root / "main.rs").write_text("fn main() {}\n")
    cache = tmp_path / "cache"
    fdu.open(root, cache_dir=cache, analysis=fdu.AnalysisOptions(analyze=fdu.Analysis.ALL))
    status = fdu.cache_status(root, cache_dir=cache)
    assert status is not None
    [denied] = cache.glob("*.code.analysis.bin")
    assert denied.is_file()
    denied.chmod(0)
    try:
        try:
            denied.read_bytes()
        except PermissionError:
            pass
        else:
            if os.environ.get("FDU_TEST_ALLOW_NO_PERMISSION_BITS") == "1":
                pytest.skip("host explicitly opted out of permission-bit fixtures")
            pytest.fail(
                "host can read mode-000 files; use a host that enforces permission bits "
                "or declare FDU_TEST_ALLOW_NO_PERMISSION_BITS=1"
            )
        cleared = fdu.clear_snapshot(root, cache_dir=cache)
        assert cleared == fdu.SnapshotClear(removed=True, left=(denied,))
        assert not status.path.exists()
        assert denied.exists()
        assert fdu.clear_snapshot(root, cache_dir=cache) == fdu.SnapshotClear(False, ())
        assert fdu.clear_cache(root, cache_dir=cache) is False
    finally:
        denied.chmod(0o600)
