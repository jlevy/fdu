"""Exercise candidate accuracy-label rules before the production generator exists."""

import unittest
from dataclasses import dataclass, replace


@dataclass(frozen=True)
class Analyzer:
    name: str
    version: int
    options: frozenset[tuple[str, str]] = frozenset()


@dataclass(frozen=True)
class AccuracyCell:
    analyzer: Analyzer
    inputs: frozenset[Analyzer]
    language: str
    facet: str
    dialects: frozenset[str]
    mapping: str
    resolver: Analyzer | None
    limits: frozenset[tuple[str, int]]


def publish_label(current: AccuracyCell, measured: AccuracyCell | None, label: str) -> str:
    """Apply the identity check after the oracle evidence has been graded."""
    if measured != current:
        return "unmeasured"
    return label


class AccuracyIdentityTests(unittest.TestCase):
    def setUp(self):
        self.lines = Analyzer("content-basic-v1", 2)
        self.lexer = Analyzer("code-sloc-v1", 4, frozenset({("regex", "enabled")}))
        self.cell = AccuracyCell(
            analyzer=Analyzer("code-structure-v1", 1),
            inputs=frozenset({self.lines, self.lexer}),
            language="typescript",
            facet="cross_file_edges",
            dialects=frozenset({"typescript", "tsx"}),
            mapping="declaration-and-edge-rules",
            resolver=Analyzer("resolver", 1),
            limits=frozenset({("scope_bindings", 64), ("link_visits", 256)}),
        )

    def test_an_exact_match_keeps_the_oracle_verdict(self):
        current = replace(self.cell, inputs=frozenset((self.lexer, self.lines)))
        for label in ("at_target", "below_target", "unmeasured"):
            with self.subTest(label=label):
                self.assertEqual(publish_label(current, self.cell, label), label)

    def test_only_the_lexer_changes_at_the_same_scanner_version(self):
        changed_lexers = (
            replace(self.lexer, version=5),
            replace(self.lexer, options=frozenset({("regex", "disabled")})),
        )
        for lexer in changed_lexers:
            with self.subTest(lexer=lexer):
                current = replace(self.cell, inputs=frozenset({self.lines, lexer}))
                self.assertEqual(current.analyzer, self.cell.analyzer)
                self.assertEqual(publish_label(current, self.cell, "at_target"), "unmeasured")

    def test_missing_input_or_other_measurement_changes_refuse_the_old_verdict(self):
        mismatches = (
            None,
            replace(self.cell, analyzer=replace(self.cell.analyzer, version=2)),
            replace(self.cell, inputs=frozenset({self.lexer})),
            replace(self.cell, inputs=frozenset({replace(self.lines, version=3), self.lexer})),
            replace(self.cell, language="javascript"),
            replace(self.cell, facet="in_file_edges"),
            replace(self.cell, dialects=frozenset({"tsx"})),
            replace(self.cell, mapping="different-rules"),
            replace(self.cell, resolver=None),
            replace(self.cell, resolver=Analyzer("resolver", 2)),
            replace(self.cell, limits=frozenset({("scope_bindings", 64), ("link_visits", 512)})),
        )
        for evidence in mismatches:
            with self.subTest(evidence=evidence):
                self.assertEqual(publish_label(self.cell, evidence, "at_target"), "unmeasured")


if __name__ == "__main__":
    unittest.main()
