"""Executable examples for the proposed extractor ownership and admission contract."""

from __future__ import annotations

import heapq
import itertools
import unittest
from collections.abc import Iterator
from dataclasses import dataclass


@dataclass(frozen=True)
class Claims:
    producer: str
    declarations: tuple[str, ...] = ()
    relations: tuple[tuple[str, str], ...] = ()


@dataclass(frozen=True)
class Owners:
    declarations: dict[str, str]
    relations: dict[tuple[str, str], str]


def register(supported: set[str], claims: tuple[Claims, ...]) -> Owners:
    declarations: dict[str, str] = {}
    relations: dict[tuple[str, str], str] = {}
    identities: set[str] = set()
    for claim in claims:
        if claim.producer in identities:
            raise ValueError("duplicate producer")
        identities.add(claim.producer)
        for dialect in claim.declarations:
            if dialect in declarations:
                raise ValueError("overlapping declaration claim")
            declarations[dialect] = claim.producer
        for key in claim.relations:
            if key in relations:
                raise ValueError("overlapping relationship claim")
            relations[key] = claim.producer
    if declarations.keys() != supported or any(
        dialect not in supported for dialect, _ in relations
    ):
        raise ValueError("claims do not match supported dialects")
    return Owners(declarations, relations)


@dataclass(frozen=True)
class Occurrence:
    file: str
    kind: str
    start: int
    ordinal: int = 0

    def anchor(self) -> tuple[int, int]:
        return self.start, self.ordinal


@dataclass(frozen=True)
class Result:
    producer: str
    records: tuple[Occurrence, ...]


@dataclass(frozen=True)
class Declaration:
    file: str
    key: str
    start: int
    end: int


@dataclass(frozen=True)
class Admission[T]:
    recognized: int
    kept: tuple[T, ...]
    omitted: int
    recognition_complete: bool = True


def admit_declarations(
    owners: Owners,
    dialect: str,
    file: str,
    producer: str,
    completed: Iterator[Declaration],
    limit: int,
    recognition_limit: int,
) -> Admission[Declaration]:
    if owners.declarations.get(dialect) != producer:
        raise ValueError("unclaimed declaration owner")
    seen: set[str] = set()
    complete = True

    def recognized() -> Iterator[Declaration]:
        nonlocal complete
        for record in completed:
            if len(seen) == recognition_limit:
                complete = False
                return
            if record.file != file or not 0 <= record.start < record.end:
                raise ValueError("invalid declaration record")
            if record.key in seen:
                raise ValueError("repeated declaration key")
            seen.add(record.key)
            yield record

    canonical = heapq.nsmallest(
        max(1, limit), recognized(), key=lambda record: (record.start, record.key)
    )
    kept = tuple(canonical[:limit]) if complete else ()
    return Admission(len(seen), kept, len(seen) - len(kept), complete)


def admit_edges(
    owners: Owners,
    dialect: str,
    file: str,
    results: tuple[Result, ...],
    limit: int,
    recognition_limit: int = 32,
) -> Admission[Occurrence]:
    registered = {
        producer
        for (kind_dialect, _), producer in owners.relations.items()
        if kind_dialect == dialect
    }
    batches: dict[str, Result] = {}
    for result in results:
        if result.producer not in registered:
            raise ValueError("unclaimed relationship owner")
        if result.producer in batches:
            raise ValueError("duplicate producer result")
        batches[result.producer] = result

    seen: set[tuple[str, str, int, int]] = set()
    complete = True

    def recognized() -> Iterator[tuple[str, Occurrence]]:
        nonlocal complete
        for producer, result in sorted(batches.items()):
            for record in result.records:
                if len(seen) == recognition_limit:
                    complete = False
                    return
                if record.file != file or owners.relations.get((dialect, record.kind)) != producer:
                    raise ValueError("record outside producer ownership")
                key = (producer, record.kind, *record.anchor())
                if key in seen:
                    raise ValueError("repeated occurrence identity")
                seen.add(key)
                yield producer, record

    canonical = heapq.nsmallest(
        max(1, limit),
        recognized(),
        key=lambda item: (item[0], item[1].anchor(), item[1].kind),
    )
    kept = tuple(record for _, record in canonical[:limit]) if complete else ()
    return Admission(len(seen), kept, len(seen) - len(kept), complete)


class ExtractorOwnershipTests(unittest.TestCase):
    def setUp(self):
        self.declaration = Claims("declarations", ("python",))
        self.imports = Claims("imports", relations=(("python", "imports"),))
        self.types = Claims("types", relations=(("python", "uses_type"),))
        self.owners = register({"python"}, (self.types, self.imports, self.declaration))
        self.file = "project/main.py"

    def test_registration_rejects_collisions_before_any_records(self):
        cases = (
            (Claims("other", ("python",)), "overlapping declaration"),
            (Claims("other", relations=(("python", "uses_type"),)), "overlapping relationship"),
            (Claims("types"), "duplicate producer"),
            (Claims("other", ("typescript",)), "supported dialects"),
        )
        for claim, message in cases:
            with self.subTest(claim=claim), self.assertRaisesRegex(ValueError, message):
                register({"python"}, (self.declaration, self.imports, self.types, claim))
        with self.assertRaisesRegex(ValueError, "supported dialects"):
            register({"python"}, (self.imports,))
        self.assertIsNone(self.owners.relations.get(("python", "calls")))

    def test_completion_order_cannot_choose_the_retained_records(self):
        early = Occurrence(self.file, "imports", 7)
        same_token = Occurrence(self.file, "imports", 7, 1)
        later = Occurrence(self.file, "imports", 90)
        other_kind = Occurrence(self.file, "uses_type", 2)
        for imports in itertools.permutations((early, same_token, later)):
            results = (Result("imports", imports), Result("types", (other_kind,)))
            for order in itertools.permutations(results):
                with self.subTest(order=order):
                    self.assertEqual(
                        admit_edges(self.owners, "python", self.file, order, 2),
                        Admission(4, (early, same_token), 2),
                    )

    def test_declared_source_order_wins_even_if_the_enclosing_record_finishes_last(self):
        outer = Declaration(self.file, "outer", 4, 80)
        inner = Declaration(self.file, "inner", 12, 24)
        for order in itertools.permutations((outer, inner)):
            with self.subTest(order=order):
                self.assertEqual(
                    admit_declarations(
                        self.owners, "python", self.file, "declarations", iter(order), 1, 2
                    ),
                    Admission(2, (outer,), 1),
                )

    def test_protective_limit_keeps_a_lower_bound_and_stops_the_producer(self):
        reads = []

        def many_declarations() -> Iterator[Declaration]:
            for index in range(1_000):
                reads.append(index)
                yield Declaration(self.file, f"name-{index}", index, index + 1)

        admission = admit_declarations(
            self.owners, "python", self.file, "declarations", many_declarations(), 1, 4
        )
        self.assertEqual(admission, Admission(4, (), 4, recognition_complete=False))
        self.assertEqual(reads, [0, 1, 2, 3, 4])

    def test_duplicate_declarations_are_rejected_even_when_only_one_fits(self):
        outer = Declaration(self.file, "outer", 4, 80)
        changed = Declaration(self.file, "outer", 8, 90)
        with self.assertRaisesRegex(ValueError, "repeated declaration key"):
            admit_declarations(
                self.owners, "python", self.file, "declarations", iter((outer, changed)), 1, 2
            )

    def test_zero_retention_still_validates_relationships(self):
        valid = Occurrence(self.file, "imports", 7)
        result = Result("imports", (valid,))
        self.assertEqual(
            admit_edges(self.owners, "python", self.file, (result,), 0), Admission(1, (), 1)
        )
        with self.assertRaisesRegex(ValueError, "repeated occurrence"):
            admit_edges(self.owners, "python", self.file, (Result("imports", (valid, valid)),), 0)

    def test_reinstalling_an_accepted_result_does_not_append_occurrences(self):
        # A warm restore reuses the complete, validated record set for this file and
        # owner. Transactional validation and cache identity are production requirements.
        record = Occurrence(self.file, "imports", 7)
        live = {}
        result = Result("imports", (record,))
        expected = Admission(1, (record,), 0)
        for _ in range(2):
            live[self.file, result.producer] = result
            self.assertEqual(
                admit_edges(self.owners, "python", self.file, tuple(live.values()), 1),
                expected,
            )

    def test_invalid_records_still_fail_beyond_the_retention_cutoff(self):
        valid = Occurrence(self.file, "imports", 7)
        cases = (
            (valid, "repeated occurrence"),
            (Occurrence("project/other.py", "imports", 8), "outside producer ownership"),
            (Occurrence(self.file, "uses_type", 9), "outside producer ownership"),
        )
        for record, message in cases:
            with self.subTest(record=record), self.assertRaisesRegex(ValueError, message):
                admit_edges(
                    self.owners, "python", self.file, (Result("imports", (valid, record)),), 1
                )
        result = Result("imports", (valid,))
        with self.assertRaisesRegex(ValueError, "duplicate producer result"):
            admit_edges(self.owners, "python", self.file, (result, result), 1)


if __name__ == "__main__":
    unittest.main()
