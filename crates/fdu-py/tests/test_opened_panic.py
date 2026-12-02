"""A native panic in an opened-root call raises an ``OpenedIndexError``.

PyO3 raises a panic as ``PanicException``, a ``BaseException``, so a caller's per-root
``except OpenedIndexError`` missed it. The native module's own test,
``opened_binding::tests::a_native_panic_raises_the_exported_panic_type``, proves that a real
panic raises the type ``_native.PanicException`` names; this one proves the public call
path maps that type, with nothing native left to panic on demand.
"""

from __future__ import annotations

import pytest
from fdu import FduError, _native, opened


def test_a_native_panic_raises_an_opened_index_error_with_its_message() -> None:
    def panics() -> None:
        raise _native.PanicException("index invariant broken")

    with pytest.raises(opened.OpenedIndexPanicError, match="index invariant broken") as caught:
        opened._opened_call(panics)

    error = caught.value
    assert isinstance(error, opened.OpenedIndexError)
    assert isinstance(error, FduError)
    assert isinstance(error, Exception)
    assert isinstance(error.__cause__, _native.PanicException)


def test_an_ordinary_engine_failure_is_not_reported_as_a_panic() -> None:
    def fails() -> None:
        raise _native.OpenedIndexError("the opened index lifecycle lock is poisoned")

    with pytest.raises(opened.OpenedIndexError) as caught:
        opened._opened_call(fails)
    assert type(caught.value) is opened.OpenedIndexError
