"""Each bound ``fdu.opened`` exports is the bound the engine enforces.

A caller sizes its requests from these names instead of copying numbers. So each value is
held to the engine's own behavior at the bound, not to a second copy of the number: the
request at the bound is accepted, the one past it is refused, and the refusal names the
exported value. The bounds no request can reach from here are compared with the Rust
constants by the native module's own test,
``opened_binding::tests::every_opened_bound_is_the_engines``: report views (a query names
each view once, and there are fewer views than the bound), dirty paths, issues, and the
continuation record.
"""

from __future__ import annotations

from collections.abc import Callable, Iterator
from pathlib import Path

import pytest
from fdu import InvalidArgumentError, _native, opened

EXPORTED = (
    "DEFAULT_COUNT_CAP",
    "DEFAULT_JOURNAL_CAPACITY_BYTES",
    "MAX_ANCESTOR_PATHS",
    "MAX_CHANGED_PATHS",
    "MAX_CONTINUATIONS",
    "MAX_CONTINUATION_RECORD_BYTES",
    "MAX_COUNT_CAP",
    "MAX_ISSUE_MESSAGE_BYTES",
    "MAX_ISSUE_PATH_BYTES",
    "MAX_LOOKUP_PATHS",
    "MAX_PAGE_ROWS",
    "MAX_PAGE_WORK",
    "MAX_PRIORITY_PATHS",
    "MAX_READ_PROJECTIONS",
    "MAX_REFRESH_PATHS",
    "MAX_REMOVED_SUBTREES",
    "MAX_REPORT_VIEWS",
    "MAX_RETAINED_ISSUES",
    "MIN_JOURNAL_CAPACITY_BYTES",
)


@pytest.fixture
def index(tmp_path: Path) -> Iterator[opened.OpenedIndex]:
    (tmp_path / "a.txt").write_bytes(b"a")
    (tmp_path / "b.txt").write_bytes(b"b")
    with opened.OpenedIndex.open(tmp_path) as index:
        state = index.state()
        for _ in range(40):
            if state.state.coverage.kind is opened.CoverageKind.COMPLETE:
                break
            index.changes(state.change_cursor, timeout=0.25)
            state = index.state()
        yield index


def refusal(call: Callable[[], object]) -> str:
    with pytest.raises(opened.OpenedIndexLimitError) as caught:
        call()
    return str(caught.value)


def test_every_bound_is_exported_as_the_native_value() -> None:
    for name in EXPORTED:
        value = getattr(opened, name)
        assert name in opened.__all__, name
        assert type(value) is int and value > 0, name
        assert value == getattr(_native, name), name


def test_a_read_takes_exactly_max_read_projections(index: opened.OpenedIndex) -> None:
    bound = opened.MAX_READ_PROJECTIONS
    assert len(index.read(*[opened.Diagnostics()] * bound).results) == bound
    message = refusal(lambda: index.read(*[opened.Diagnostics()] * (bound + 1)))
    assert message == f"read request contains {bound + 1} projections; limit is {bound}"


def test_lookup_many_takes_exactly_max_lookup_paths(index: opened.OpenedIndex) -> None:
    bound = opened.MAX_LOOKUP_PATHS
    paths = tuple(f"missing-{i}" for i in range(bound + 1))
    result = index.read(opened.LookupMany(paths[:bound])).results[0]
    assert isinstance(result, opened.LookupManyResult)
    assert len(result.values) == bound
    message = refusal(lambda: index.read(opened.LookupMany(paths)))
    assert message == f"lookup_many request contains {bound + 1} paths; limit is {bound}"


def test_a_page_takes_exactly_max_page_rows_and_max_page_work(
    index: opened.OpenedIndex,
) -> None:
    rows, work = opened.MAX_PAGE_ROWS, opened.MAX_PAGE_WORK
    widest = index.read(opened.Flat(page=opened.Page(limit=rows, max_work=work))).results[0]
    assert isinstance(widest, opened.FlatResult)
    message = refusal(lambda: index.read(opened.Flat(page=opened.Page(limit=rows + 1))))
    assert message == f"page row limit {rows + 1} is outside 1..={rows}"
    message = refusal(lambda: index.read(opened.Flat(page=opened.Page(max_work=work + 1))))
    assert message == f"page work limit {work + 1} is outside 1..={work}"


def test_a_count_takes_exactly_max_count_cap_and_defaults_to_the_engines_cap(
    index: opened.OpenedIndex,
) -> None:
    assert opened.Aggregate().count_cap == opened.DEFAULT_COUNT_CAP
    cap = opened.MAX_COUNT_CAP
    widest = index.read(opened.Aggregate(count_cap=cap)).results[0]
    assert isinstance(widest, opened.AggregateResult)
    message = refusal(lambda: index.read(opened.Aggregate(count_cap=cap + 1)))
    assert message == f"aggregate count cap {cap + 1} is outside 1..={cap}"


def test_refresh_and_prioritize_take_exactly_their_path_bounds(
    index: opened.OpenedIndex,
) -> None:
    refresh, priority = opened.MAX_REFRESH_PATHS, opened.MAX_PRIORITY_PATHS
    names = [f"missing-{ordinal}" for ordinal in range(max(refresh, priority) + 1)]

    index.refresh(names[:refresh])
    message = refusal(lambda: index.refresh(names[: refresh + 1]))
    assert message == f"refresh request contains {refresh + 1} paths; limit is {refresh}"

    index.prioritize(names[:priority])
    message = refusal(lambda: index.prioritize(names[: priority + 1]))
    assert message == f"priority request contains {priority + 1} paths; limit is {priority}"

    # Over-limit lists fail immediately with OpenedIndexLimitError before parsing items (C2).
    assert "limit is" in refusal(lambda: index.prioritize(["ok.txt"] * priority + [123]))  # type: ignore[list-item]
    assert "limit is" in refusal(lambda: index.refresh(["ok.txt"] * refresh + [123]))  # type: ignore[list-item]
    assert "limit is" in refusal(
        lambda: index.read(*([opened.Diagnostics()] * opened.MAX_READ_PROJECTIONS), 123)  # type: ignore[arg-type]
    )


def test_the_oldest_continuation_past_max_continuations_is_evicted(
    index: opened.OpenedIndex,
) -> None:
    def first_page() -> opened.Continuation:
        result = index.read(opened.Flat(page=opened.Page(limit=1))).results[0]
        assert isinstance(result, opened.FlatResult)
        assert result.value.next is not None
        return result.value.next

    tokens = [first_page() for _ in range(opened.MAX_CONTINUATIONS + 1)]
    oldest, kept = (
        index.read(opened.Continue(token)).results[0] for token in (tokens[0], tokens[1])
    )
    assert isinstance(oldest, opened.RefusedResult)
    assert oldest.reason is opened.RefusalReason.CONTINUATION_UNAVAILABLE
    assert isinstance(kept, opened.FlatResult)


def test_the_journal_budget_floor_is_min_journal_capacity_bytes(tmp_path: Path) -> None:
    floor = opened.MIN_JOURNAL_CAPACITY_BYTES
    with opened.OpenedIndex.open(tmp_path, opened.OpenedOptions(journal_capacity_bytes=floor)):
        pass
    with pytest.raises(InvalidArgumentError, match=f"\\b{floor}\\b"):
        opened.OpenedIndex.open(tmp_path, opened.OpenedOptions(journal_capacity_bytes=floor - 1))
