"""The harness's own contracts: judging answers, the registry, and the fixture.

None of these tests runs fdu, so they hold on a machine with no build.
"""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from datetime import datetime
from io import StringIO
from pathlib import Path
from typing import Any
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import registry
from fixture import build_fixture, copy_fixture
from runner import (
    CLOCK_MISMATCH,
    Invocation,
    _read_jsonl_report,
    case_key,
    compare,
    merged_facts,
    normalize,
    several_facts,
    split_counters,
)


def answer(**overrides: Any) -> dict[str, Any]:
    base: dict[str, Any] = {
        "schema": "fdu.report/14",
        "request": {
            "scope": {"read_controls": True},
            "analyze": [],
            "views": ["summary"],
        },
        "status": {"complete": True, "coverage": {"kind": "complete"}, "errors": []},
        "provenance": {
            "source": "cold_scan",
            "freshness": "fresh",
            "scan_started_at": "2026-01-01T00:00:00Z",
            "generated_at": "2026-01-01T00:00:01Z",
        },
        "reports": [{"rows": [{"name": "a", "bytes": 1}, {"name": "b", "bytes": 2}]}],
    }
    base.update(overrides)
    return base


def cli(
    result: dict[str, Any] | None,
    *,
    exit: int = 0,
    stderr: str = "",
    file_opens: int | None = None,
) -> Invocation:
    return Invocation("cli-report", "fdu", exit, stderr, result, file_opens)


class WatchEligibilityTests(unittest.TestCase):
    def test_watch_compares_supported_metadata_requests(self) -> None:
        import matrix
        from runner import watch_can_serve

        for policy in ("off", "auto", "on"):
            self.assertTrue(watch_can_serve(matrix.spec(no_gitignore=True), policy))
            self.assertTrue(watch_can_serve(matrix.spec(analyze="none"), policy))
        for request, policy in (
            (matrix.spec(), matrix.STALE_OK),
            (matrix.spec(analyze="lines"), "auto"),
            (matrix.spec(views=["code"]), "auto"),
            (matrix.spec(views=["summary", "documents"]), "auto"),
            (matrix.spec(scan_depth=1), "auto"),
            (matrix.spec(one_fs=True), "auto"),
        ):
            self.assertFalse(watch_can_serve(request, policy))
        self.assertTrue(watch_can_serve(matrix.spec(views=["languages", "full"]), "auto"))


class HeldSpecTests(unittest.TestCase):
    """An index route is opened with the analyzers the one-shot request enabled."""

    def test_the_cold_answer_names_the_analyzers_an_index_needs(self) -> None:
        import matrix
        from runner import held_spec

        request = matrix.spec(views=["code"])
        enabled = cli(answer(request={"analyze": ["lines", "code"], "views": ["code"]}))
        self.assertEqual(held_spec(request, enabled)["analyze"], "lines,code")
        self.assertEqual(held_spec(request, enabled)["views"], ["code"])
        self.assertNotIn("analyze", request, "the request itself is unchanged")
        nothing = cli(answer(request={"analyze": [], "views": ["summary"]}))
        self.assertEqual(held_spec(matrix.spec(), nothing)["analyze"], "none")
        refused = cli(None, exit=2, stderr="fdu: invalid --view")
        self.assertIs(held_spec(request, refused), request)


class CompareTests(unittest.TestCase):
    """What counts as the same answer, and which differences are allowed outcomes."""

    def test_provenance_is_excluded_and_nothing_else(self) -> None:
        content, provenance = normalize(answer())
        self.assertEqual(
            set(provenance),
            {"source", "freshness", "scan_started_at", "generated_at"},
        )
        self.assertIn("status", content)
        self.assertIn("request", content)
        warm = answer(
            provenance={
                "source": "warm_revalidate",
                "freshness": "stale",
                "scan_started_at": "earlier",
                "generated_at": "later",
                "tiers": {"entries": {"source": "revalidated"}},
            }
        )
        self.assertEqual(compare(cli(answer()), cli(warm), policy="auto").kind, "same")

    def test_tree_status_is_compared(self) -> None:
        partial = answer(
            status={
                "complete": False,
                "coverage": {"kind": "partial", "reason": "unavailable"},
                "errors": [{"message": "permission denied", "path": "x"}],
            }
        )
        verdict = compare(cli(answer()), cli(partial), policy="auto")
        self.assertEqual(verdict.kind, "differs")
        self.assertEqual(
            verdict.paths,
            (
                "status.complete",
                "status.coverage.kind",
                "status.coverage.reason",
                "status.errors[]",
            ),
        )

    def test_request_is_compared(self) -> None:
        changed = answer(
            request={
                "scope": {"read_controls": False},
                "analyze": [],
                "views": ["summary"],
            }
        )
        verdict = compare(cli(answer()), cli(changed), policy="auto")
        self.assertEqual(verdict.paths, ("request.scope.read_controls",))

    def test_missing_or_invalid_report_status_is_a_failure(self) -> None:
        for malformed in (
            answer(status={}),
            answer(status={"complete": "yes"}),
            answer(schema="not-an-fdu-report"),
        ):
            with self.subTest(malformed=malformed):
                self.assertEqual(cli(malformed).outcome, "failure")

    def test_watch_jsonl_reader_reassembles_every_requested_section(self) -> None:
        envelope = answer(reports=[])
        envelope["request"]["views"] = ["summary", "types"]
        summary = {"view": "summary", "summary": {"files": 1}}
        types = {"view": "types", "metrics": {"rows": []}}
        later_change = {"schema": "fdu.stream/3", "record": "change"}
        stream = StringIO(
            "\n".join(json.dumps(value) for value in (envelope, summary, types, later_change))
            + "\n"
        )

        parsed = _read_jsonl_report(stream)

        self.assertEqual(parsed["reports"], [summary, types])
        self.assertEqual(json.loads(stream.readline()), later_change)

    def test_watch_jsonl_reader_refuses_a_missing_or_wrong_section(self) -> None:
        envelope = answer(reports=[])
        envelope["request"]["views"] = ["summary"]
        for section in (None, {"view": "types"}):
            values = [envelope] + ([] if section is None else [section])
            with (
                self.subTest(section=section),
                self.assertRaises((EOFError, ValueError)),
            ):
                _read_jsonl_report(
                    StringIO("\n".join(json.dumps(value) for value in values) + "\n")
                )

    def test_age_normalization_keeps_metric_errors_and_does_not_mutate_evidence(self) -> None:
        def timed(reference: int, age: int) -> dict[str, Any]:
            return answer(
                age_reference_ns=reference,
                reports=[
                    {"files": [{"path": "env", "time_ns": -10, "mtime_ns": -10, "age_ns": age}]}
                ],
            )

        earlier = timed(100, 110)
        later = timed(200, 210)
        self.assertEqual(compare(cli(earlier), cli(later), policy="auto").kind, "same")
        self.assertEqual(earlier["reports"][0]["files"][0]["age_ns"], 110)
        wrong = timed(200, 209)
        self.assertEqual(
            compare(cli(earlier), cli(wrong), policy="auto").paths, ("reports[].files[].age_ns",)
        )

    def test_a_change_time_is_compared_by_what_a_copy_can_keep(self) -> None:
        # Two copies of one tree have their own change times; what must agree is whether
        # one is known and that it is never older than the modification time. The row's
        # time is on the change clock, so it is its change time, or its modification time
        # where none was observed.
        def changed(value: int | None) -> dict[str, Any]:
            time = 50 if value is None else value
            row = {"path": "a", "time_ns": time, "mtime_ns": 50, "changed_ns": value}
            return answer(reports=[{"files": [row]}])

        self.assertEqual(compare(cli(changed(60)), cli(changed(90)), policy="auto").kind, "same")
        self.assertEqual(
            compare(cli(changed(60)), cli(changed(None)), policy="auto").paths,
            ("reports[].files[].changed_ns",),
        )
        # Older than its modification time, the change time is wrong as the row's time too.
        self.assertEqual(
            compare(cli(changed(60)), cli(changed(40)), policy="auto").paths,
            ("reports[].files[].changed_ns", "reports[].files[].time_ns"),
        )

    def test_a_row_read_on_the_wrong_clock_differs_where_masking_would_accept_it(self) -> None:
        # A route that answers the change clock with modification times gives each time
        # that is never older than the modification time, which the masking accepts; the
        # row's own raw clocks show its time is not the one its request reads.
        def read(time: int) -> dict[str, Any]:
            row = {"path": "a", "time_ns": time, "mtime_ns": 1000, "changed_ns": 9000}
            tree = {"name": ".", "time_ns": time, "newest_file_time_ns": time, "children": []}
            return answer(
                request={"time": "changed"},
                reports=[{"view": "files", "files": [row]}, {"view": "tree", "tree": tree}],
            )

        verdict = compare(cli(read(9000)), cli(read(1000)), policy="auto")
        self.assertEqual(verdict.kind, "differs")
        # A tree node carries no raw clock to hold its time to; the change-clock windows,
        # bounded between the fixture's modification times and its copies, cover it.
        self.assertEqual(verdict.paths, ("reports[].files[].time_ns",))
        measured, _ = normalize(read(1000))
        self.assertEqual(measured["reports"][0]["files"][0]["time_ns"], CLOCK_MISMATCH)

    def test_correct_change_clock_rows_agree_across_copies_with_their_own_change_times(
        self,
    ) -> None:
        def copy(change: int) -> dict[str, Any]:
            rows = [
                {"path": "a", "time_ns": change, "mtime_ns": 1000, "changed_ns": change},
                # A status change that was not observed is timed by modification time.
                {"path": "b", "time_ns": 2000, "mtime_ns": 2000, "changed_ns": None},
            ]
            return answer(request={"time": "changed"}, reports=[{"view": "files", "files": rows}])

        self.assertEqual(compare(cli(copy(9000)), cli(copy(7000)), policy="auto").kind, "same")

    def test_a_modification_clock_row_whose_time_is_not_its_mtime_differs(self) -> None:
        def read(time: int) -> dict[str, Any]:
            row = {"path": "a", "time_ns": time, "mtime_ns": 1000, "changed_ns": 9000}
            return answer(request={"time": "modified"}, reports=[{"view": "files", "files": [row]}])

        self.assertEqual(compare(cli(read(1000)), cli(read(1000)), policy="auto").kind, "same")
        verdict = compare(cli(read(1000)), cli(read(9000)), policy="auto")
        self.assertEqual(verdict.paths, ("reports[].files[].time_ns",))
        measured, _ = normalize(read(9000))
        self.assertEqual(measured["reports"][0]["files"][0]["time_ns"], CLOCK_MISMATCH)

    def test_band_edges_and_free_space_are_read_time_facts_and_counts_are_content(self) -> None:
        # A band's instants move with the reference and free space with the host; the
        # files a band counts, and what each filesystem holds and the report counted on
        # it, are what the tree decides.
        def read(instant: int, files: int, available: int, counted: int) -> dict[str, Any]:
            band = {
                "band": "under 1h",
                "since_age_ns": 3600,
                "before_age_ns": 0,
                "since_ns": instant - 3600,
                "before_ns": instant,
                "since_at": str(instant - 3600),
                "before_at": str(instant),
                "files": files,
            }
            volume = {
                "device": 1,
                "capacity_bytes": 100,
                "available_bytes": available,
                "counted": {"files": counted},
            }
            return answer(
                reports=[
                    {"view": "ages", "bands": [band]},
                    {
                        "view": "volumes",
                        "observed_at_ns": instant,
                        "observed_at": str(instant),
                        "volumes": [volume],
                    },
                ]
            )

        self.assertEqual(
            compare(cli(read(100, 2, 40, 2)), cli(read(900, 2, 30, 2)), policy="auto").kind,
            "same",
        )
        self.assertEqual(
            compare(cli(read(100, 2, 40, 2)), cli(read(100, 3, 40, 2)), policy="auto").paths,
            ("reports[].bands[].files",),
        )
        self.assertEqual(
            compare(cli(read(100, 2, 40, 2)), cli(read(100, 2, 40, 1)), policy="auto").paths,
            ("reports[].volumes[].counted.files",),
        )

    def test_a_change_time_differs_by_copy_and_a_modification_time_never_does(self) -> None:
        # Each copy of the fixture is written at its own instant, so a tree read by change
        # time differs between two copies in its times alone; read by modification time,
        # which a copy keeps, the same difference is a real one.
        def read(clock: str, newest: int) -> dict[str, Any]:
            tree = {"name": ".", "time_ns": newest, "newest_file_time_ns": newest, "children": []}
            return answer(request={"time": clock}, reports=[{"tree": tree}])

        changed = compare(cli(read("changed", 100)), cli(read("changed", 900)), policy="auto")
        self.assertEqual(changed.kind, "same")
        modified = compare(cli(read("modified", 100)), cli(read("modified", 900)), policy="auto")
        self.assertEqual(
            modified.paths, ("reports[].tree.newest_file_time_ns", "reports[].tree.time_ns")
        )

    def test_recent_order_is_compared_only_on_the_clock_a_copy_keeps(self) -> None:
        def read(clock: str, order: list[str]) -> dict[str, Any]:
            rows = [{"path": path, "time_ns": 5, "mtime_ns": 5} for path in order]
            return answer(request={"time": clock}, reports=[{"view": "recent", "files": rows}])

        changed = compare(
            cli(read("changed", ["a", "b"])), cli(read("changed", ["b", "a"])), policy="auto"
        )
        self.assertEqual(changed.kind, "same")
        modified = compare(
            cli(read("modified", ["a", "b"])), cli(read("modified", ["b", "a"])), policy="auto"
        )
        self.assertEqual(modified.kind, "differs")

    def test_tree_node_ages_are_compared_as_residuals_at_every_depth(self) -> None:
        def timed(reference: int, root_age: int | None, leaf_age: int) -> dict[str, Any]:
            leaf = {"name": "f", "time_ns": 30, "age_ns": leaf_age, "children": []}
            tree = {"name": ".", "time_ns": 40, "age_ns": root_age, "children": [leaf]}
            return answer(
                age_reference_ns=reference,
                age_reference_at=f"read at {reference}",
                reports=[{"tree": tree}],
            )

        earlier = timed(100, 60, 70)
        self.assertEqual(
            compare(cli(earlier), cli(timed(500, 460, 470)), policy="auto").kind, "same"
        )
        self.assertEqual(earlier["reports"][0]["tree"]["children"][0]["age_ns"], 70)
        self.assertEqual(
            compare(cli(earlier), cli(timed(500, 460, 469)), policy="auto").paths,
            ("reports[].tree.children[].age_ns",),
        )
        self.assertEqual(
            compare(cli(earlier), cli(timed(500, None, 470)), policy="auto").paths,
            ("reports[].tree.age_ns",),
            "a known age and an unknown one are different answers",
        )

    def test_list_indices_are_generalized(self) -> None:
        swapped = answer(reports=[{"rows": [{"name": "a", "bytes": 1}, {"name": "b", "bytes": 3}]}])
        verdict = compare(cli(answer()), cli(swapped), policy="auto")
        self.assertEqual(verdict.paths, ("reports[].rows[].bytes",))

    def test_list_elements_align_by_identity(self) -> None:
        rows = [{"name": "b", "bytes": 2}, {"name": "c", "bytes": 3}]
        inserted = answer(reports=[{"rows": [{"name": "a", "bytes": 1}, *rows]}])
        cold = answer(reports=[{"rows": rows}])
        verdict = compare(cli(cold), cli(inserted), policy="auto")
        self.assertEqual(verdict.paths, ("reports[].rows[]",))

    def test_reordering_is_a_difference(self) -> None:
        rows = [{"name": "a", "bytes": 1}, {"name": "b", "bytes": 2}]
        reordered = answer(reports=[{"rows": list(reversed(rows))}])
        verdict = compare(cli(answer(reports=[{"rows": rows}])), cli(reordered), policy="auto")
        self.assertEqual(verdict.paths, ("reports[].rows<order>",))

    def test_the_root_is_compared_by_placeholder(self) -> None:
        here = answer(
            root="/tmp/one/tree",
            status={"complete": True, "errors": ["/tmp/one/tree/src: denied"]},
        )
        there = answer(
            root="C:\\copy\\tree",
            status={"complete": True, "errors": ["C:\\copy\\tree/src: denied"]},
        )
        self.assertEqual(compare(cli(here), cli(there), policy="auto").kind, "same")
        elsewhere = answer(
            root="/tmp/one/tree",
            status={"complete": True, "errors": ["/tmp/one/tree/docs: denied"]},
        )
        self.assertEqual(
            compare(cli(here), cli(elsewhere), policy="auto").paths,
            ("status.errors[]",),
        )

    def test_several_roots_are_compared_by_their_placeholders(self) -> None:
        def several(first: str, second: str) -> dict[str, Any]:
            return answer(
                root=None,
                roots=[
                    {"label": first, "path": "/private" + first},
                    {"label": second, "path": "/private" + second},
                ],
                reports=[{"files": [{"root": 1, "path": "a.md", "note": f"{second}/a.md"}]}],
            )

        here = several("/tmp/one/src", "/tmp/one/docs")
        there = several("/var/two/src", "/var/two/docs")
        self.assertEqual(compare(cli(here), cli(there), policy="auto").kind, "same")
        content, _ = normalize(here)
        self.assertEqual(
            content["roots"],
            [{"label": "<root:0>", "path": "<root:0>"}, {"label": "<root:1>", "path": "<root:1>"}],
        )
        self.assertEqual(content["reports"][0]["files"][0]["note"], "<root:1>/a.md")

    def test_a_cache_only_failure_is_a_named_refusal(self) -> None:
        miss = cli(None, exit=1, stderr="fdu: snapshot is not usable: no usable snapshot")
        self.assertEqual(compare(cli(answer()), miss, policy="stale-ok").kind, "refused")
        self.assertEqual(compare(cli(answer()), miss, policy="auto").kind, "outcome_class")
        py_miss = Invocation("py-open", "py-open", 1, "FduError: snapshot is not usable: x", None)
        self.assertEqual(compare(cli(answer()), py_miss, policy="stale-ok").kind, "refused")

    def test_a_crash_under_cache_only_is_not_a_refusal(self) -> None:
        crashes = [
            cli(None, exit=101, stderr="thread 'main' panicked at src/lib.rs"),
            cli(None, exit=1, stderr="fdu: I/O error: permission denied"),
            cli(None, exit=-11, stderr=""),
            Invocation("py-report", "py-report", 3, "TypeError: bad argument", None),
        ]
        for crash in crashes:
            with self.subTest(crash.stderr):
                verdict = compare(cli(answer()), crash, policy="stale-ok")
                self.assertEqual(verdict.kind, "outcome_class")

    def test_an_exact_seed_must_serve_instead_of_refusing_or_scanning(self) -> None:
        oracle = cli(answer())
        miss = cli(None, exit=1, stderr="fdu: snapshot is not usable: no usable snapshot")
        cached = cli(answer(provenance={"source": "cache_only", "freshness": "stale"}))
        fresh = cli(answer(provenance={"source": "cache_only", "freshness": "fresh"}))
        self.assertFalse(compare(oracle, miss, policy="stale-ok", must_serve=True).allowed)
        self.assertFalse(compare(oracle, oracle, policy="stale-ok", must_serve=True).allowed)
        self.assertFalse(compare(oracle, fresh, policy="stale-ok", must_serve=True).allowed)
        self.assertEqual(compare(oracle, cached, policy="stale-ok", must_serve=True).kind, "same")

    def test_a_serving_control_fails_when_both_runs_fail_identically(self) -> None:
        # Two identical failures are `same` for ordinary cases, but a serving control
        # that never served has not shown the cache works, whatever the oracle did.
        crash = cli(None, exit=101, stderr="thread 'main' panicked at src/lib.rs")
        miss = cli(None, exit=1, stderr="fdu: snapshot is not usable: no usable snapshot")
        cached = cli(answer(provenance={"source": "cache_only", "freshness": "stale"}))
        for failure in (crash, miss):
            with self.subTest(failure.stderr):
                self.assertEqual(compare(failure, failure, policy="stale-ok").kind, "same")
                verdict = compare(failure, failure, policy="stale-ok", must_serve=True)
                self.assertEqual(verdict.kind, "outcome_class")
                self.assertFalse(
                    compare(failure, cached, policy="stale-ok", must_serve=True).allowed
                )

    def test_cache_contract_phase_catches_a_cache_that_never_serves(self) -> None:
        import matrix
        from fixture import FixtureFacts
        from runner import MatrixRun, Surfaces, Workspace

        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            run = MatrixRun(
                matrix.SUBSET,
                Surfaces(Path("unused-fdu"), Path("unused-python")),
                Workspace(base),
                FixtureFacts(base / "tree", False, False),
            )
            run.cold = {request: cli(answer()) for request in matrix.SUBSET.requests}
            cached = cli(answer(provenance={"source": "cache_only", "freshness": "stale"}))
            miss = cli(None, exit=1, stderr="fdu: snapshot is not usable: no usable snapshot")
            with patch("runner.run_cli", return_value=cli(answer())):
                with patch("runner.run_route", return_value=cached):
                    healthy = run.phase_cache_contract()
                with patch("runner.run_route", return_value=miss):
                    broken = run.phase_cache_contract()
            self.assertEqual(len(healthy), 18)
            self.assertEqual(len(broken), len(healthy))
            self.assertTrue(all(case.verdict.allowed for case in healthy))
            self.assertTrue(all(not case.verdict.allowed for case in broken))
            with patch("runner.run_cli", return_value=miss), patch("runner.run_route") as measured:
                unseeded = run.phase_cache_contract()
                measured.assert_not_called()
            self.assertEqual(len(unseeded), len(healthy))
            self.assertTrue(all(not case.verdict.allowed for case in unseeded))

    def test_implied_phase_requires_equal_answers_and_serving_across_each_pair(self) -> None:
        import matrix
        from fixture import FixtureFacts
        from runner import MatrixRun, Surfaces, Workspace

        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            run = MatrixRun(
                matrix.SUBSET,
                Surfaces(Path("unused-fdu"), Path("unused-python")),
                Workspace(base),
                FixtureFacts(base / "tree", False, False),
            )
            run.cold = {request: cli(answer()) for request in matrix.SUBSET.requests}
            cached = cli(answer(provenance={"source": "cache_only", "freshness": "stale"}))
            miss = cli(None, exit=1, stderr="fdu: snapshot is not usable: no usable snapshot")

            def warm(content: str) -> Invocation:
                provenance = {
                    "source": "warm_revalidate",
                    "freshness": "fresh",
                    "tiers": {"content": {"source": content}},
                }
                return cli(answer(provenance=provenance))

            reused, rescanned = warm("revalidated"), warm("scanned")
            with patch("runner.run_cli", return_value=reused):
                with patch("runner.run_route", return_value=cached):
                    healthy = run.phase_implied()
                with patch("runner.run_route", return_value=miss):
                    broken = run.phase_implied()
            with (
                patch("runner.run_cli", return_value=rescanned),
                patch("runner.run_route", return_value=cached),
            ):
                unreused = run.phase_implied()
            pairs = len(matrix.IMPLIED)
            # One cold comparison per pair, then each direction on three routes under
            # --stale-ok, then each direction under auto.
            self.assertEqual(len(healthy), pairs + pairs * 2 * 3 + pairs * 2)
            self.assertTrue(all(case.verdict.allowed for case in healthy))
            self.assertEqual(sum(not case.verdict.allowed for case in broken), pairs * 2 * 3)
            # An auto run that read every file again, though its answer is right, did not
            # reuse the pair's sidecar.
            failed = [case for case in unreused if not case.verdict.allowed]
            self.assertEqual(len(failed), pairs * 2)
            self.assertTrue(
                all(case.verdict.paths == ("provenance.tiers.content.source",) for case in failed)
            )

            # A pair whose two cold runs differ, or both refuse, fails its cold case.
            run.cold["v_code"] = cli(answer(reports=[]))
            with (
                patch("runner.run_cli", return_value=reused),
                patch("runner.run_route", return_value=cached),
            ):
                differing = run.phase_implied()
            self.assertFalse(differing[0].verdict.allowed)
            refused = cli(None, exit=2, stderr="fdu: refused")
            run.cold["v_code"] = run.cold["a_code"] = refused
            with (
                patch("runner.run_cli", return_value=reused),
                patch("runner.run_route", return_value=cached),
            ):
                vacuous = run.phase_implied()
            self.assertEqual(vacuous[0].verdict.kind, "outcome_class")

    def test_units_phase_holds_every_covered_reader_to_serving_and_reuse(self) -> None:
        import matrix
        from fixture import FixtureFacts
        from runner import MatrixRun, Surfaces, Workspace

        # The analyzer units each request enables, as its `request.analyze` states them.
        units = {
            "a_lines": ["lines"],
            "a_code": ["lines", "code"],
            "a_words": ["lines", "words"],
            "a_all": ["lines", "code", "words"],
            "v_code": ["lines", "code"],
            "v_documents": ["lines", "words"],
            "v_code_documents": ["lines", "code", "words"],
            "a_lines_v_documents": ["lines", "words"],
        }
        named = {id(matrix.REQUESTS[request]): request for request in units}

        def body(request: str, provenance: dict[str, Any]) -> dict[str, Any]:
            asked = {"scope": {"read_controls": True}, "analyze": units[request], "views": []}
            return answer(request=asked, provenance=provenance)

        counted: list[str] = []

        def cache(evicts: bool, rereads: bool = False) -> Any:
            """A fake `run_cli` over one cache home per case: a unit set per analyzer
            unit, or, with `evicts`, one set per request that the next run replaces.
            With `rereads`, a served run still says `revalidated` but opens its files."""
            held: dict[Path, set[str]] = {}

            def run(
                _s: Any, _root: Any, spec: Any, policy: str, xdg: Path, *, counters: bool = False
            ) -> Invocation:
                if counters:
                    counted.append(policy)
                request = named[id(spec)]
                wanted = set(units[request])
                stored = held.setdefault(xdg, set())
                served = wanted == stored if evicts else wanted <= stored
                if policy == matrix.STALE_OK:
                    if not served:
                        return cli(None, exit=1, stderr="fdu: snapshot is not usable: no sidecar")
                    tiers = {"content": {"source": "cached"}}
                    provenance = {"source": "cache_only", "freshness": "stale", "tiers": tiers}
                    return cli(body(request, provenance))
                held[xdg] = wanted if evicts else stored | wanted
                tiers = {"content": {"source": "revalidated" if served else "scanned"}}
                provenance = {"source": "warm_revalidate", "freshness": "fresh", "tiers": tiers}
                opens = 0 if served and not rereads else 2
                return cli(body(request, provenance), file_opens=opens if counters else None)

            return run

        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            run = MatrixRun(
                matrix.FULL,
                Surfaces(Path("unused-fdu"), None),
                Workspace(base),
                FixtureFacts(base / "tree", False, False),
            )
            run.cold = {request: cli(body(request, {})) for request in units}
            with patch("runner.run_cli", side_effect=cache(evicts=False)):
                healthy = run.phase_units()
            with patch("runner.run_cli", side_effect=cache(evicts=True)):
                evicting = run.phase_units()
            with patch("runner.run_cli", side_effect=cache(evicts=False, rereads=True)):
                rereading = run.phase_units()

        histories, readers = len(matrix.UNIT_HISTORIES), len(matrix.UNIT_READERS)
        # Each reader after each history, under --stale-ok and then auto.
        self.assertEqual(len(healthy), histories * readers * 2)
        self.assertEqual(len(evicting), len(healthy))
        self.assertTrue(all(case.verdict.allowed for case in healthy), healthy)
        # A reader naming a unit no step of its history ran may refuse under --stale-ok;
        # a reader every unit of which some step ran may not.
        refused = {case.key for case in healthy if case.verdict.kind == "refused"}
        self.assertIn("units/cli-report/stale-ok/a_lines+a_code/-/a_words", refused)
        self.assertIn("units/cli-report/stale-ok/a_lines+a_code/-/a_all", refused)
        self.assertNotIn("units/cli-report/stale-ok/a_lines+a_code/-/a_code", refused)
        self.assertNotIn("units/cli-report/stale-ok/a_code+a_words/-/a_all", refused)
        # A cache that keeps one set per request fails the covered readers it evicted:
        # after code, words, and code again, words is covered and must still serve.
        failed = {case.key for case in evicting if not case.verdict.allowed}
        self.assertIn("units/cli-report/stale-ok/a_code+a_words+a_code/-/a_words", failed)
        self.assertIn("units/cli-report/auto/a_code+a_words+a_code/-/a_words", failed)
        self.assertIn("units/cli-report/stale-ok/a_all+a_lines/-/a_all", failed)
        self.assertIn("units/cli-report/auto/v_code+v_documents/-/v_code_documents", failed)
        self.assertIn("units/cli-report/stale-ok/a_lines+a_code/-/a_lines", failed)
        # An uncovered reader is held to its cold answer alone, which either cache gives.
        self.assertNotIn("units/cli-report/auto/a_lines+a_code/-/a_words", failed)
        reused = [case for case in evicting if case.key.startswith("units/cli-report/auto/")]
        self.assertTrue(
            all(
                case.verdict.paths == ("provenance.tiers.content.source",)
                for case in reused
                if not case.verdict.allowed
            )
        )
        # Only a covered reader under auto is asked with counters on, and a cache that
        # says `revalidated` yet opens content files fails every such reader, by its count.
        self.assertIn("auto", counted)
        self.assertNotIn(matrix.STALE_OK, counted)
        covered = {
            case.key
            for case in healthy
            if case.key.startswith("units/cli-report/stale-ok/") and case.verdict.kind == "same"
        }
        reread = {case.key for case in rereading if not case.verdict.allowed}
        self.assertTrue(covered)
        self.assertEqual(reread, {key.replace("/stale-ok/", "/auto/") for key in covered})
        self.assertTrue(
            all(
                case.verdict.paths == ("<counters:file opens>",)
                for case in rereading
                if not case.verdict.allowed
            )
        )

    def test_the_counter_report_is_split_from_what_the_run_printed(self) -> None:
        report = (
            "[filesystem operations]\n"
            "  directory opens                                      1\n"
            "  file opens                                           3\n"
            "  file read calls                                      3\n\n"
            "[memory]\n"
            "  allocations                                       1318\n"
        )
        self.assertEqual(split_counters("fdu: refused\n" + report), ("fdu: refused\n", 3))
        self.assertEqual(split_counters(report), ("", 3))
        self.assertEqual(split_counters("fdu: refused"), ("fdu: refused", None))
        headed = "[filesystem operations]\n  directory opens  1\n"
        self.assertEqual(split_counters(headed), ("", None))

    def test_an_answer_where_cold_refused_is_an_outcome_difference(self) -> None:
        refused = cli(None, exit=2, stderr="fdu: requires content analysis")
        verdict = compare(refused, cli(answer()), policy="stale-ok")
        self.assertEqual(verdict.kind, "outcome_class")

    def test_refusals_compare_wording_only_on_the_same_surface(self) -> None:
        cold = cli(None, exit=2, stderr="fdu: requires content analysis")
        self.assertEqual(
            compare(cold, cli(None, exit=2, stderr=cold.stderr), policy="auto").kind,
            "same",
        )
        reworded = cli(None, exit=2, stderr="fdu: needs analysis")
        self.assertEqual(compare(cold, reworded, policy="auto").paths, ("<error>",))
        refused_in_python = Invocation("py-open", "py-open", 2, "ValueError: x", None)
        self.assertEqual(compare(cold, refused_in_python, policy="auto").kind, "same")
        crashed_in_python = Invocation("py-open", "py-open", 3, "TypeError: x", None)
        self.assertEqual(compare(cold, crashed_in_python, policy="auto").paths, ("<error>",))

    def test_stale_needs_cache_only_the_earlier_answer_and_its_label(self) -> None:
        earlier = cli(answer())
        after_change = cli(answer(reports=[]))
        stale = cli(answer(provenance={"freshness": "stale"}))
        unlabelled = cli(answer(provenance={"freshness": "fresh"}))
        self.assertEqual(
            compare(after_change, stale, policy="stale-ok", earlier=earlier).kind, "stale"
        )
        verdict = compare(after_change, unlabelled, policy="stale-ok", earlier=earlier)
        self.assertEqual((verdict.kind, verdict.paths), ("differs", ("provenance.freshness",)))
        self.assertEqual(
            compare(after_change, stale, policy="auto", earlier=earlier).kind, "differs"
        )

    def test_case_keys_name_every_axis(self) -> None:
        self.assertEqual(
            case_key("warm", "cli-report", "auto", "W_all", "", "a_lines"),
            "warm/cli-report/auto/W_all/-/a_lines",
        )


A = "warm/cli-report/auto/W_all/-/a_lines"
B = "warm/cli-report/auto/W_all/-/a_code"
C = "warm/cli-report/auto/W_all/-/a_words"
D = "warm/cli-report/auto/W_all/-/a_all"
NEW = "warm/cli-report/auto/W_code/-/a_lines"
SHAPE = ("analysis.analyze[]",)

REGISTRY = f"""
[classes.content-containment]
description = "A narrower request served from a wider record"
clears_with = "Phase 1 item 2"
bead = "fdu-gija"

[[violation]]
class = "content-containment"
paths = ["analysis.analyze[]"]
keys = ["{A}", "{B}"]
"""


def entry(known: registry.Registry, key: str, platform: str) -> tuple[Any, ...] | None:
    found = known.entry_for(key, platform)
    return None if found is None else (found.klass, found.paths, found.platforms)


def node(name: str, **fields: Any) -> dict[str, Any]:
    base: dict[str, Any] = {
        "name": name,
        "path": "",
        "bytes": 10,
        "allocated": 512,
        "files": 1,
        "dirs": 0,
        "ignored": {"files": 0, "dirs": 0, "bytes": 0, "allocated": 0},
        "newest_file_time_ns": 5,
        "time_ns": 7,
        "complete": True,
        "age_ns": 0,
        "children": [],
    }
    base.update(fields)
    return base


class MergeOracleTests(unittest.TestCase):
    """The merge a report over several roots is held to, from single-root answers."""

    def test_a_summary_sums_and_an_unknown_ignored_share_stays_unknown(self) -> None:
        row = {"files": 2, "dirs": 1, "bytes": 30, "allocated": 1024, "newest_file_time_ns": 4}
        known = {**row, "ignored": {"files": 1, "dirs": 0, "bytes": 5, "allocated": 512}}
        single = lambda summary: {"reports": [{"summary": summary}]}  # noqa: E731
        merged = merged_facts(
            "r_summary", [single(known), single({**known, "newest_file_time_ns": 9})]
        )
        self.assertEqual(
            (merged["files"], merged["bytes"], merged["newest_file_time_ns"]), (4, 60, 9)
        )
        self.assertEqual(merged["ignored"], {"files": 2, "dirs": 0, "bytes": 10, "allocated": 1024})
        unknown = merged_facts("r_summary", [single(known), single({**row, "ignored": None})])
        self.assertIsNone(unknown["ignored"])

    def test_rows_keep_their_root_and_trees_their_own_shape(self) -> None:
        singles = [
            {"reports": [{"files": [{"path": "b"}, {"path": "a"}]}]},
            {"reports": [{"files": [{"path": "a"}]}]},
        ]
        self.assertEqual(
            merged_facts("r_files", singles),
            [{"root": 0, "path": "a"}, {"root": 0, "path": "b"}, {"root": 1, "path": "a"}],
        )
        trees = [
            {"reports": [{"tree": node(".", time_ns=3)}]},
            {"reports": [{"tree": node(".", complete=False)}]},
        ]
        merged = merged_facts("r_full_tree", trees)
        self.assertIsNone(merged["tree"])
        self.assertEqual(merged["total"]["bytes"], 20)
        self.assertEqual(merged["total"]["time_ns"], 7, "the newest under any root")
        self.assertFalse(merged["total"]["complete"], "complete only when every root is")
        self.assertEqual(merged["trees"]["1"]["name"], "<root:1>")
        several = {
            "reports": [
                {
                    "tree": None,
                    "total": {**merged["total"], "age_ns": 4, "time_at": "x"},
                    "trees": [
                        {"root": 1, "tree": node("<root:1>", complete=False)},
                        {"root": 0, "tree": node("<root:0>", time_ns=3)},
                    ],
                }
            ]
        }
        self.assertEqual(several_facts("r_full_tree", several), merged)

    def test_extension_buckets_sum_across_roots(self) -> None:
        row = lambda ext, files, ignored: {  # noqa: E731
            "extension": ext,
            "files": files,
            "bytes": files * 10,
            "allocated": files * 512,
            "ignored": ignored,
        }
        share = {"files": 0, "bytes": 0}
        singles = [
            {"reports": [{"extensions": [row(".md", 1, share), row(".rs", 2, share)]}]},
            {"reports": [{"extensions": [row(".md", 3, share)]}]},
        ]
        merged = merged_facts("r_extensions", singles)
        self.assertEqual(merged[".md"]["files"], 4)
        self.assertEqual(merged[".rs"]["bytes"], 20)
        self.assertEqual(merged[".md"]["ignored"], share)
        singles[1]["reports"][0]["extensions"][0]["ignored"] = None
        self.assertIsNone(merged_facts("r_extensions", singles)[".rs"]["ignored"])


class RegistryTests(unittest.TestCase):
    """Each way a run and the registry can disagree fails the run."""

    def verify(self, judged: list[registry.Judged], text: str = REGISTRY, **kw: Any) -> list[str]:
        options: dict[str, Any] = {
            "full": False,
            "platform": "linux",
            "cold_answers": 1,
        } | kw
        failures = registry.verify(registry.parse(text), judged, **options)
        return [failure.reason for failure in failures]

    def conforming(self) -> list[registry.Judged]:
        return [(A, False, SHAPE), (B, False, SHAPE), (C, True, ())]

    def test_a_conforming_run_passes(self) -> None:
        self.assertEqual(self.verify(self.conforming(), full=True), [])

    def test_the_conformance_gate_rejects_even_matching_registered_failures(self) -> None:
        from runner import CaseResult, RunResult, Verdict, judge

        result = RunResult(tier="subset", cold_answers=1)
        result.cases = [
            CaseResult(key, Verdict("same" if allowed else "differs", paths))
            for key, allowed, paths in self.conforming()
        ]
        reasons = [failure.reason for failure in judge(result, registry.parse(REGISTRY))]
        self.assertEqual(reasons, ["known violations are not allowed by the conformance gate"])

    def test_an_unregistered_difference_fails(self) -> None:
        judged = [*self.conforming(), (D, False, ("reports[]",))]
        self.assertEqual(self.verify(judged), ["unregistered difference"])

    def test_a_changed_difference_fails(self) -> None:
        judged = [(A, False, ("reports[]",)), (B, False, SHAPE)]
        self.assertEqual(self.verify(judged), ["difference changed shape"])

    def test_a_registered_case_that_now_conforms_fails(self) -> None:
        judged = [(A, True, ()), (B, False, SHAPE)]
        self.assertEqual(self.verify(judged), ["registered case now conforms; remove its entry"])

    def test_empty_classes_and_unexecuted_entries_fail_only_a_full_run(self) -> None:
        unused = '\n[classes.unused]\ndescription = "x"\nclears_with = "x"\nbead = "fdu-x"\n'
        judged = [(A, False, SHAPE)]
        self.assertEqual(self.verify(judged, REGISTRY + unused), [])
        self.assertEqual(
            sorted(self.verify(judged, REGISTRY + unused, full=True)),
            [
                "class has no entries; remove it",
                "registered case is not in the full matrix",
            ],
        )

    def test_unclassified_and_undefined_classes_fail(self) -> None:
        text = REGISTRY.replace('class = "content-containment"', 'class = "unclassified"')
        self.assertIn("entry is unclassified", self.verify(self.conforming(), text))
        text = REGISTRY.replace('class = "content-containment"', 'class = "nowhere"')
        self.assertIn("entry names an undefined class", self.verify(self.conforming(), text))

    def test_an_empty_run_fails(self) -> None:
        self.assertEqual(
            self.verify([], cold_answers=0),
            ["run executed no cases", "run parsed no cold answers"],
        )

    def test_platform_entries_apply_only_on_their_platform(self) -> None:
        text = REGISTRY.replace("keys =", 'platforms = ["win32"]\nkeys =')
        self.assertEqual(self.verify(self.conforming(), text, platform="win32"), [])
        self.assertEqual(
            self.verify(self.conforming(), text, platform="linux"),
            ["unregistered difference"] * 2,
        )

    def test_one_case_may_take_a_different_shape_per_platform(self) -> None:
        text = REGISTRY.replace("keys =", 'platforms = ["darwin", "linux"]\nkeys =') + (
            '\n[[violation]]\nclass = "content-containment"\nplatforms = ["win32"]\n'
            f'paths = ["reports[].allocated"]\nkeys = ["{A}"]\n'
        )
        self.assertEqual(self.verify(self.conforming(), text, platform="linux"), [])
        windows = [(A, False, ("reports[].allocated",)), (B, True, ())]
        self.assertEqual(self.verify(windows, text, platform="win32"), [])

    def test_overlapping_platforms_and_malformed_entries_are_refused(self) -> None:
        overlap = f'\n[[violation]]\nclass = "content-containment"\npaths = ["x"]\nkeys = ["{A}"]\n'
        malformed = {
            "overlap": REGISTRY + overlap,
            "unknown field": REGISTRY.replace("keys =", 'platform = ["win32"]\nkeys ='),
            "short key": REGISTRY.replace(A, "warm/a"),
            "no paths": REGISTRY.replace('paths = ["analysis.analyze[]"]', "paths = []"),
            "class field": REGISTRY.replace("bead =", "owner = 1\nbead ="),
        }
        for name, text in malformed.items():
            with self.subTest(name), self.assertRaises(ValueError):
                registry.parse(text)

    def test_record_keeps_classes_marks_new_cases_and_round_trips(self) -> None:
        known = registry.parse(REGISTRY)
        judged = [(A, False, SHAPE), (B, True, ()), (NEW, False, ("reports[]",))]
        updated = registry.record(known, judged, platform="linux")
        self.assertEqual(entry(updated, A, "win32"), ("content-containment", SHAPE, None))
        self.assertIsNone(entry(updated, B, "linux"))
        self.assertEqual(entry(updated, B, "win32")[2], ("darwin", "win32"))  # type: ignore[index]
        self.assertEqual(entry(updated, NEW, "linux"), ("unclassified", ("reports[]",), ("linux",)))
        self.assertIsNone(entry(updated, NEW, "darwin"))
        reparsed = registry.parse(registry.dump(updated))
        self.assertEqual(reparsed.entries, updated.entries)
        self.assertEqual(reparsed.classes, updated.classes)

    def test_merging_every_platform_regroups_shared_shapes(self) -> None:
        known = registry.parse(REGISTRY)
        runs = {
            "linux": [(A, False, SHAPE), (NEW, False, ("reports[]",))],
            "darwin": [
                (A, False, ("reports[].bytes", *SHAPE)),
                (NEW, False, ("reports[]",)),
            ],
            "win32": [(A, False, SHAPE), (NEW, False, ("reports[]",))],
        }
        merged = registry.merge(known, runs)
        self.assertEqual(entry(merged, NEW, "win32"), ("unclassified", ("reports[]",), None))
        self.assertEqual(entry(merged, A, "linux")[2], ("linux", "win32"))  # type: ignore[index]
        self.assertEqual(entry(merged, A, "darwin")[1], ("analysis.analyze[]", "reports[].bytes"))  # type: ignore[index]
        self.assertEqual(entry(merged, B, "linux"), ("content-containment", SHAPE, None))

    def test_dump_escapes_strings(self) -> None:
        key = 'a/b/c/d/e/"f'
        known = registry.Registry(
            classes={"c": registry.ViolationClass("c", "d", 'quote " and \\ and \t', "fdu-x")},
            entries={key: [registry.Entry(key, "c", ("p",))]},
        )
        self.assertEqual(registry.parse(registry.dump(known)), known)


class FixtureTests(unittest.TestCase):
    """Two builds are byte- and timestamp-identical, so answers are reproducible."""

    def snapshot(self, root: Path) -> dict[str, tuple[Any, ...]]:
        seen: dict[str, tuple[Any, ...]] = {}
        for directory, names, files in os.walk(root):
            for name in [*names, *files]:
                path = Path(directory) / name
                stat = path.lstat()
                relative = path.relative_to(root).as_posix()
                if path.is_symlink():
                    seen[relative] = ("link", os.readlink(path), stat.st_mtime_ns)
                elif path.is_dir():
                    seen[relative] = ("dir", stat.st_mtime_ns)
                else:
                    seen[relative] = ("file", path.read_bytes(), stat.st_mtime_ns)
        seen["."] = ("dir", root.stat().st_mtime_ns)
        return seen

    def test_builds_are_identical(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            first = build_fixture(Path(scratch) / "one")
            second = build_fixture(Path(scratch) / "two")
            self.assertEqual(first.symlinks, second.symlinks)
            self.assertEqual(self.snapshot(first.root), self.snapshot(second.root))
            self.assertEqual(len((first.root / "data/blob.bin").read_bytes()), 9000)

    def test_a_copy_keeps_every_mtime(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            facts = build_fixture(Path(scratch) / "fixture")
            copy_fixture(facts, Path(scratch) / "copy")
            self.assertEqual(self.snapshot(facts.root), self.snapshot(Path(scratch) / "copy"))

    def test_the_change_windows_fall_between_every_mtime_and_any_copy(self) -> None:
        # Only there do the two clocks select different files, so only there can a window
        # catch a route that read the modification clock where the change clock was asked.
        import matrix

        bound = int(datetime.fromisoformat(matrix.CHANGE_WINDOW_BOUND).timestamp()) * 10**9
        for name in ("chgsince", "chgbefore"):
            selection = matrix.REQUESTS[name]["sel"]
            self.assertNotIn("time", selection, f"{name} reads the default change clock")
            self.assertIn(matrix.CHANGE_WINDOW_BOUND, selection.values())
        with tempfile.TemporaryDirectory() as scratch:
            facts = build_fixture(Path(scratch) / "fixture")
            copy = Path(scratch) / "copy"
            copy_fixture(facts, copy)
            for path in [copy, *copy.rglob("*")]:
                stat = path.lstat()
                self.assertLess(stat.st_mtime_ns, bound, path)
                self.assertGreater(stat.st_ctime_ns, bound, path)


if __name__ == "__main__":
    unittest.main()
