"""A blocked ``changes`` call ends idle when its ``ChangeCancel`` is cancelled.

The native engine's tests place the cancel at the wait boundary deterministically; these
hold the Python surface to the same outcome, which does not depend on where the poll is
when the cancel lands: idle, cursor unmoved, promptly, and with the root still open.
"""

from __future__ import annotations

import threading
import time
from collections.abc import Iterator
from pathlib import Path

import pytest
from fdu import opened

#: Long enough that a poll returning within ``PROMPT`` was woken, not timed out.
UNCANCELLED_WAIT = 60.0
PROMPT = 5.0


@pytest.fixture
def index(tmp_path: Path) -> Iterator[opened.OpenedIndex]:
    (tmp_path / "a.txt").write_bytes(b"a")
    with opened.OpenedIndex.open(tmp_path) as index:
        # Settled, so no discovery commit lands while a test waits on an idle journal.
        state = index.state()
        for _ in range(40):
            if state.state.phase is opened.LifecyclePhase.READY:
                break
            index.changes(state.change_cursor, timeout=0.25)
            state = index.state()
        assert state.state.phase is opened.LifecyclePhase.READY
        yield index


def poll_in_thread(
    index: opened.OpenedIndex, cursor: opened.EngineVersion, cancel: opened.ChangeCancel | None
) -> tuple[threading.Thread, list[opened.ChangePoll]]:
    polls: list[opened.ChangePoll] = []
    thread = threading.Thread(
        target=lambda: polls.append(index.changes(cursor, timeout=UNCANCELLED_WAIT, cancel=cancel)),
        daemon=True,
    )
    thread.start()
    return thread, polls


def test_a_cancelled_wait_returns_idle_with_its_cursor_unmoved(
    index: opened.OpenedIndex,
) -> None:
    cursor = index.state().change_cursor
    cancel = opened.ChangeCancel()
    assert not cancel.is_cancelled
    thread, polls = poll_in_thread(index, cursor, cancel)
    time.sleep(0.1)

    started = time.monotonic()
    cancel.cancel()
    thread.join(PROMPT)
    assert not thread.is_alive(), "the cancel did not wake the wait"
    assert time.monotonic() - started < PROMPT
    (poll,) = polls
    assert poll.outcome.kind is opened.ChangeOutcomeKind.IDLE
    assert poll.cursor == cursor
    assert cancel.is_cancelled
    assert index.state().change_cursor == cursor, "a cancel commits nothing"


def test_a_cancelled_handle_never_waits_and_leaves_other_waiters_alone(
    index: opened.OpenedIndex, tmp_path: Path
) -> None:
    cursor = index.state().change_cursor
    other, others = poll_in_thread(index, cursor, opened.ChangeCancel())

    # Cancelled before its poll starts: the poll never waits.
    cancel = opened.ChangeCancel()
    cancel.cancel()
    started = time.monotonic()
    poll = index.changes(cursor, timeout=UNCANCELLED_WAIT, cancel=cancel)
    assert time.monotonic() - started < PROMPT
    assert poll.outcome.kind is opened.ChangeOutcomeKind.IDLE

    # Cancelled while it waits beside ``other``: this cancel wakes the root's waiters, so
    # it is the one that could end ``other`` too. ``other`` is given time to return if it
    # was disturbed before it is checked.
    waiting = opened.ChangeCancel()
    cancelled, cancelled_polls = poll_in_thread(index, cursor, waiting)
    time.sleep(0.1)
    waiting.cancel()
    cancelled.join(PROMPT)
    assert not cancelled.is_alive(), "the cancel did not wake the wait"
    (poll,) = cancelled_polls
    assert poll.outcome.kind is opened.ChangeOutcomeKind.IDLE
    other.join(0.2)
    assert other.is_alive(), "another handle's wait ended with this cancel"

    (tmp_path / "b.txt").write_bytes(b"b")
    index.refresh(["b.txt"])
    other.join(PROMPT)
    assert not other.is_alive()
    (changed,) = others
    assert changed.outcome.kind is opened.ChangeOutcomeKind.CHANGES
