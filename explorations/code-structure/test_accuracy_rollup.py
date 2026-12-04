"""Candidate qualification cases to replay through the future production generator."""

from __future__ import annotations

import re
import unittest
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Literal

Label = Literal["at_target", "below_target", "unmeasured"]
Cell = tuple[str, str, str, str]  # language, dialect, facet, kind
ENTITY_TARGETS = dict.fromkeys(
    (
        "namespace",
        "class",
        "interface",
        "trait",
        "struct",
        "enum",
        "union",
        "type_alias",
        "impl",
        "function",
        "method",
        "constructor",
        "theorem",
        "axiom",
        "macro",
        "field",
        "variant",
        "constant",
        "variable",
    ),
    100,
)
DECLARATION_MEASURES = ("recall", "precision")


@dataclass(frozen=True)
class Sample:
    matched: int
    total: int


@dataclass(frozen=True)
class Evidence:
    measures: Mapping[str, Sample]
    identity_matches: bool = True
    coverage_complete: bool | None = None


def roll_up(labels: Iterable[Label]) -> Label:
    labels = tuple(labels)
    if "below_target" in labels:
        return "below_target"
    if labels and all(label == "at_target" for label in labels):
        return "at_target"
    return "unmeasured"


def grade_measure(sample: Sample | None) -> Label:
    if sample is None:
        return "unmeasured"
    if type(sample.matched) is not int or type(sample.total) is not int:
        raise ValueError("evidence counts must be integers")
    if not 0 <= sample.matched <= sample.total:
        raise ValueError("match count must lie between zero and the denominator")
    if sample.matched != sample.total:
        return "below_target"
    return "at_target" if sample.total >= 300 else "unmeasured"


def grade_cell(required: tuple[str, ...], evidence: Evidence | None) -> Label:
    if not required or evidence is None:
        return "unmeasured"
    if type(evidence.identity_matches) is not bool or (
        evidence.coverage_complete is not None and type(evidence.coverage_complete) is not bool
    ):
        raise ValueError("evidence identity and coverage flags must be Boolean")
    if not evidence.identity_matches:
        return "unmeasured"
    result = roll_up(grade_measure(evidence.measures.get(name)) for name in required)
    if evidence.coverage_complete is False:
        return "below_target"
    if result == "at_target" and evidence.coverage_complete is None:
        return "unmeasured"
    return result


def grade_facet(
    required: Mapping[Cell, tuple[str, ...]], evidence: Mapping[Cell, Evidence]
) -> Label:
    # Iterate the registered cells: observed rows cannot shrink the promised scope.
    return roll_up(grade_cell(measures, evidence.get(cell)) for cell, measures in required.items())


class AccuracyRollupTests(unittest.TestCase):
    def test_every_documented_entity_kind_has_a_target(self):
        plan = (
            Path(__file__).resolve().parents[2]
            / "docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md"
        ).read_text(encoding="utf-8")
        entity_table = plan.split("Kinds are one vocabulary", 1)[1].split("**Scope rule.**", 1)[0]
        emitted_kinds = set(re.findall(r"^\| `(\w+)` \|", entity_table, flags=re.MULTILINE))
        self.assertEqual(set(ENTITY_TARGETS), emitted_kinds)
        threshold_table = plan.split("| Entity kinds | Recall and precision target |", 1)[1]
        threshold_table = threshold_table.split("\n\n", 1)[0]
        documented_targets = {
            kind: int(target)
            for names, target in re.findall(
                r"^\| (.+) \| (\d+)% \|$", threshold_table, re.MULTILINE
            )
            for kind in re.findall(r"`(\w+)`", names)
        }
        self.assertEqual(ENTITY_TARGETS, documented_targets)

    def test_each_previously_omitted_kind_blocks_entity_qualification(self):
        cases = (
            ("typescript", "typescript", "namespace"),
            ("lean", "lean", "axiom"),
            ("rust", "rust", "macro"),
        )
        for language, dialect, kind in cases:
            with self.subTest(kind=kind):
                function = (language, dialect, "entities", "function")
                other = (language, dialect, "entities", kind)
                required = {cell: DECLARATION_MEASURES for cell in (function, other)}
                measured = {
                    function: Evidence(
                        {"recall": Sample(300, 300), "precision": Sample(300, 300)},
                        coverage_complete=True,
                    )
                }
                self.assertEqual(grade_facet(required, measured), "unmeasured")

    def test_empty_missing_zero_and_sparse_evidence_never_qualify(self):
        required = DECLARATION_MEASURES
        cases = (
            None,
            Evidence({}),
            Evidence({"recall": Sample(0, 0), "precision": Sample(0, 0)}),
            Evidence({"recall": Sample(299, 299), "precision": Sample(299, 299)}),
            Evidence({"recall": Sample(300, 300), "precision": Sample(299, 299)}),
        )
        for evidence in cases:
            with self.subTest(evidence=evidence):
                self.assertEqual(grade_cell(required, evidence), "unmeasured")
        self.assertEqual(grade_facet({}, {}), "unmeasured")
        self.assertEqual(grade_cell((), Evidence({}, coverage_complete=True)), "unmeasured")

    def test_every_required_measure_and_cell_must_qualify(self):
        required = {
            ("fixture", "fixture", "entities", kind): DECLARATION_MEASURES
            for kind in ENTITY_TARGETS
        }
        evidence = {
            cell: Evidence(
                {measure: Sample(300, 300) for measure in measures}, coverage_complete=True
            )
            for cell, measures in required.items()
        }
        self.assertEqual(grade_facet(required, evidence), "at_target")

    def test_a_single_miss_is_rejected_even_with_sparse_or_other_missing_evidence(self):
        required = ("recall", "precision", "resolved_precision")
        for measure in required:
            for total in (1, 299, 300, 10_000):
                with self.subTest(measure=measure, total=total):
                    evidence = Evidence({measure: Sample(total - 1, total)})
                    self.assertEqual(grade_cell(required, evidence), "below_target")

    def test_complete_known_good_counts_cannot_hide_a_coverage_gap(self):
        measures = {name: Sample(300, 300) for name in DECLARATION_MEASURES}
        for complete, expected in (
            (None, "unmeasured"),
            (False, "below_target"),
            (True, "at_target"),
        ):
            with self.subTest(complete=complete):
                self.assertEqual(
                    grade_cell(
                        DECLARATION_MEASURES, Evidence(measures, coverage_complete=complete)
                    ),
                    expected,
                )

    def test_a_failed_cell_survives_other_missing_cells(self):
        function = ("rust", "rust", "entities", "function")
        macro = ("rust", "rust", "entities", "macro")
        evidence = {function: Evidence({"recall": Sample(0, 300), "precision": Sample(0, 0)})}
        for cells in ((function, macro), (macro, function)):
            with self.subTest(cells=cells):
                required = {cell: DECLARATION_MEASURES for cell in cells}
                self.assertEqual(grade_facet(required, evidence), "below_target")

    def test_a_registered_dialect_failure_survives_an_unmeasured_dialect(self):
        typescript = ("typescript", "typescript", "entities", "function")
        tsx = ("typescript", "tsx", "entities", "function")
        required = {cell: DECLARATION_MEASURES for cell in (typescript, tsx)}
        evidence = {tsx: Evidence({"recall": Sample(0, 300)})}
        self.assertEqual(grade_facet(required, evidence), "below_target")

    def test_identity_mismatches_remove_passing_and_failing_verdicts(self):
        required = DECLARATION_MEASURES
        for matched in (0, 300):
            with self.subTest(matched=matched):
                evidence = Evidence(
                    {"recall": Sample(matched, 300), "precision": Sample(matched, 300)},
                    identity_matches=False,
                    coverage_complete=True,
                )
                self.assertEqual(grade_cell(required, evidence), "unmeasured")

    def test_other_dialects_or_facets_cannot_fill_a_required_cell(self):
        cell = ("typescript", "typescript", "entities", "function")
        required = {cell: DECLARATION_MEASURES}
        for different in (
            ("typescript", "tsx", "entities", "function"),
            ("typescript", "typescript", "in_file_edges", "function"),
        ):
            with self.subTest(different=different):
                evidence = {
                    different: Evidence(
                        {"recall": Sample(300, 300), "precision": Sample(300, 300)},
                        coverage_complete=True,
                    )
                }
                self.assertEqual(grade_facet(required, evidence), "unmeasured")

    def test_rates_use_exact_counts_without_rounding_up(self):
        self.assertEqual(grade_measure(Sample(3_000, 3_000)), "at_target")
        self.assertEqual(grade_measure(Sample(2_999, 3_000)), "below_target")

    def test_invalid_counts_cannot_become_qualified_evidence(self):
        for sample in (
            Sample(-1, 300),
            Sample(301, 300),
            Sample(0, -1),
            Sample(300.5, 300.5),
            Sample(True, 300),
        ):
            with self.subTest(sample=sample), self.assertRaises(ValueError):
                grade_measure(sample)

    def test_invalid_flags_cannot_become_qualified_evidence(self):
        exact = {"recall": Sample(300, 300)}
        for evidence in (Evidence(exact, coverage_complete=0), Evidence(exact, identity_matches=1)):
            with self.subTest(evidence=evidence), self.assertRaises(ValueError):
                grade_cell(("recall",), evidence)


if __name__ == "__main__":
    unittest.main()
