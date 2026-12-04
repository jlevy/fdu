"""Check that incomplete or changed captures never qualify for parser replay."""

from __future__ import annotations

import hashlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from stage_verified_source_corpus import stage


class VerifiedSourceTest(unittest.TestCase):
    name = "src/café.py"
    source = "\ufeffdef café():\r\n    pass\r\n"
    exact = source.encode("utf-8")

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.summary = {"record": "summary", "files": 1, "bytes": len(self.exact)}
        self.file = {
            "file": self.name,
            "record": "source",
            "status": "committed",
            "bytes": len(self.exact),
            "source": self.source,
        }
        self.pin = {"bytes": len(self.exact), "sha256": hashlib.sha256(self.exact).hexdigest()}

    def capture(self, *records):
        return io.StringIO("".join(json.dumps(record) + "\n" for record in records))

    def test_accept_original_bytes_for_both_inventory_shapes(self):
        for group, name in [("files", "path"), ("cases", "source")]:
            with self.subTest(group=group):
                directory = self.root / group
                summary = stage(
                    self.capture(self.file, self.summary),
                    {group: [{name: self.name, **self.pin}]},
                    directory,
                )
                self.assertEqual(summary, self.summary)
                self.assertEqual((directory / self.name).read_bytes(), self.exact)

    def test_refuse_wrong_bytes_or_incomplete_framing(self):
        for index, records in enumerate(
            [
                (),
                (self.file,),
                (self.summary,),
                (self.file, self.file, self.summary),
                (self.file, self.summary, self.file),
                (self.file, self.summary, self.summary),
                (self.file, dict(self.summary, files=0)),
                (dict(self.file, status="stale"), self.summary),
                (dict(self.file, bytes=0), self.summary),
                (dict(self.file, source=self.source.replace("pass", "None")), self.summary),
                (dict(self.file, file="../café.py"), self.summary),
            ]
        ):
            with self.subTest(records=records), self.assertRaises(ValueError):
                stage(
                    self.capture(*records),
                    {"files": [{"path": self.name, **self.pin}]},
                    self.root / str(index),
                )

    def test_refuse_unterminated_summary(self):
        capture = self.capture(self.file, self.summary).getvalue().removesuffix("\n")
        with self.assertRaises(ValueError):
            stage(
                io.StringIO(capture),
                {"files": [{"path": self.name, **self.pin}]},
                self.root / "out",
            )


if __name__ == "__main__":
    unittest.main()
