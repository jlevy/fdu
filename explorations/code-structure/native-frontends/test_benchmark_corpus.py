"""Exercise fail-closed binding of ordered entity timing evidence."""

from __future__ import annotations

import copy
import sys
import unittest
from importlib import import_module
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
benchmark = import_module("benchmark-corpus")

FILES = [
    ("empty.ts", 0, "a" * 64, 0),
    ("member.ts", 30, "b" * 64, 2),
]
ORIGINAL = {"language": "typescript", "sourceManifestSha256": "c" * 64}
ORIGINAL_SHA = "d" * 64
EXECUTABLE_SHA = "e" * 64


def qualification():
    return {
        "schema": 1,
        "scope": "pinned-whole-file-entity-parity-only",
        "projection": "js-ts-authored-entities-v1",
        "originalQualificationSha256": ORIGINAL_SHA,
        **ORIGINAL,
        "oracle": {"name": "typescript", "version": "5.9.3"},
        "candidate": {"executableSha256": EXECUTABLE_SHA, "oxc": "0.159.0", "swcNext": "0.7.0"},
        "summary": {
            "files": 2, "exactFiles": 2, "disagreements": 0, "entities": 2, "zeroEntityFiles": 1,
        },
        "files": [
            {
                "status": "exact", "source": name, "bytes": size, "sha256": sha,
                "expectedEntities": count, "entities": [],
            }
            for name, size, sha, count in FILES
        ],
    }


class EntityTimingEvidence(unittest.TestCase):
    def setUp(self):
        self.receipt = qualification()
        self.receipt["files"][1]["entities"] = [
            {"kind": "function", "name": "café", "start": 4, "end": 9, "owner": 12},
            {"owner": None, "end": 16, "start": 12, "name": "Demo", "kind": "class"},
        ]

    def checksums(self, receipt):
        return benchmark.qualified_entity_checksums(
            receipt, ORIGINAL, ORIGINAL_SHA, EXECUTABLE_SHA, FILES
        )

    def test_complete_ordered_entities_and_empty_files_get_native_checksums(self):
        expected = (
            '{"entities":[{"kind":"function","name":"café","start":4,"end":9,"owner":12},'
            '{"kind":"class","name":"Demo","start":12,"end":16,"owner":null}]}'
        )
        self.assertEqual(self.checksums(self.receipt), [
            benchmark.fnv1a64(b'{"entities":[]}'),
            benchmark.fnv1a64(expected.encode("utf-8")),
        ])

    def test_refuses_corrupted_qualification_or_inventory(self):
        for field in ("sourceManifestSha256", "originalQualificationSha256", "scope"):
            with self.subTest(field=field):
                altered = {**self.receipt, field: "substituted"}
                with self.assertRaisesRegex(ValueError, "does not bind"):
                    self.checksums(altered)
        for key, value in (("status", "source_refused"), ("source", "other.ts"), ("sha256", "f" * 64)):
            with self.subTest(key=key):
                altered = copy.deepcopy(self.receipt)
                altered["files"][0][key] = value
                with self.assertRaisesRegex(ValueError, "missing exact"):
                    self.checksums(altered)
        altered = copy.deepcopy(self.receipt)
        altered["files"][1]["entities"].reverse()
        with self.assertRaisesRegex(ValueError, "invalid ordered"):
            self.checksums(altered)
        altered["files"][1]["entities"].reverse()
        altered["files"][1]["entities"][0]["owner"] = 3
        with self.assertRaisesRegex(ValueError, "invalid qualified entity owner"):
            self.checksums(altered)

    def test_cannot_publish_wrong_report_scope_rows_or_timing_order(self):
        checksums = self.checksums(self.receipt)
        timing = {"parseNs": 1, "parseAndEntitiesNs": 2, "parseAndEntitiesAndAstDropNs": 3}
        report = {
            "schema": 1,
            "scope": "native-parse-and-authored-entities-instrument",
            "projection": "js-ts-authored-entities-v1",
            "claimGrade": False,
            "oxc": "0.159.0",
            "swcNext": "0.7.0",
            "warmupPairs": 1,
            "files": [
                {"entityCount": row[3], "entityChecksum": checksum}
                for row, checksum in zip(FILES, checksums, strict=True)
            ],
            "pairs": [
                {"first": first, "oxc": dict(timing), "swcNext": dict(timing)}
                for first in ("oxc", "swcNext")
            ],
        }
        benchmark.verify_entity_pair(report, FILES, checksums)
        for mutate, error in (
            (lambda r: r.update(claimGrade=True), "pinned exploratory"),
            (lambda r: r["files"][1].update(entityChecksum="wrong"), "ordered entities differ"),
            (lambda r: r["pairs"][1].update(first="oxc"), "did not alternate"),
            (lambda r: r["pairs"][0]["swcNext"].update(parseNs=5), "inconsistent entity timing"),
        ):
            with self.subTest(error=error):
                damaged = copy.deepcopy(report)
                mutate(damaged)
                with self.assertRaisesRegex(ValueError, error):
                    benchmark.verify_entity_pair(damaged, FILES, checksums)


if __name__ == "__main__":
    unittest.main()
