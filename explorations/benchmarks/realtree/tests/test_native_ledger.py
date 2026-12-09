"""Exercise the standard recorder and evidence gate with injected native observations."""

from __future__ import annotations

import copy
import gzip
import html
import io
import json
import shutil
import tempfile
import unittest
from contextlib import chdir, redirect_stderr
from pathlib import Path

from benchmarks.realtree import native_experiment, native_frontends, record, report_html, summary, timeline, validate
from benchmarks.realtree.tests import test_native_replay

SCHEMA = (
    Path(__file__).resolve().parents[4] / "docs/project/experiments" / native_experiment.SCHEMA_NAME
)


class NativeLedgerTests(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(chdir(self.root))
        self.directory = Path("docs/project/experiments")
        self.directory.mkdir(parents=True)
        shutil.copyfile(SCHEMA, self.directory / SCHEMA.name)
        original, entity = test_native_replay.receipts()
        self.original = self.directory / "original.json"
        self.original.write_bytes(original)
        self.entity = self.directory / "entities.json.gz"
        self.entity.write_bytes(gzip.compress(entity, mtime=0))
        self.run_path = self.directory / "qualified-run.json.gz"
        self.archive = self.directory / "probe-build.json"
        self.build = test_native_replay.build_receipt()
        self.archive.write_bytes(self.build)

    def _run(self, *, trials: int = 4) -> None:
        document = test_native_replay.run(
            trials=trials,
            build_receipt_raw=self.build,
            build_receipt_sha256=native_frontends._sha256(self.build),
            executable_size_bytes=len(b"pinned executable identity"),
        )
        self.run_path.write_bytes(gzip.compress(json.dumps(document).encode(), mtime=0))

    def _arguments(self, *, decision: str = "baseline") -> list[str]:
        return [
            "--run", str(self.run_path), "--id", "exp-901", "--title", "Native component baseline",
            "--control", "Oxc", "--candidate", "SWC Next", "--decision", decision,
            "--primary-job", native_frontends.JOB, "--original-qualification", str(self.original),
            "--entity-qualification", str(self.entity), "--build-receipt", str(self.archive),
            "--corpus-provenance", "Export the pinned corpus\nusing its tracked inventory.",
            "--corpus-reconstructible", "--reason", "Measure an equal workload",
            "--output-dir", str(self.directory), "--no-validate",
        ]

    def test_standard_recorder_joins_native_ledger_and_replays_artifacts(self) -> None:
        self._run()
        self.assertEqual(record.main(self._arguments()), 0)
        legacy, components = summary.load_experiment_corpus(self.directory)
        self.assertEqual(legacy, [])
        self.assertEqual(len(components), 1)
        item = components[0]
        self.assertEqual(item["method"]["build_binding"], "externally-pinned-at-start")
        self.assertEqual(item["subject"]["corpus_provenance"], "Export the pinned corpus\nusing its tracked inventory.")
        self.assertEqual(item["results"][0]["metrics"]["wall_ns"]["pairs"], 4)
        self.assertEqual(validate.validate_corpus(self.directory).native_replayed, 1)
        markdown = summary.render(legacy, native_components=components)
        self.assertIn("Native frontend component measurements", markdown)
        self.assertIn("Candidate median", markdown)
        self.assertIn("exp-901", markdown)
        self.assertIn("Native stage wall and throughput", markdown)
        self.assertIn("Parse + exact projection", markdown)
        self.assertIn("Through AST drop", markdown)
        self.assertIn("Control MiB/s", markdown)
        self.assertIn("one valid child ordinal", markdown)
        self.assertIn("no per-stage observations", markdown)

        artifact = Path(item.pop("_path"))
        original = artifact.read_bytes()
        baseline = copy.deepcopy(item)
        item["results"][0]["metrics"]["wall_ns"]["candidate_median"] /= 10
        native_experiment.NativeComponentExperiment.model_validate(item)
        artifact.write_text(record._render(
            item, "# Modified evidence", contract=native_experiment.CONTRACT,
            schema_name=native_experiment.SCHEMA_NAME,
        ))
        with self.assertRaisesRegex(summary.SummaryError, "differs from its archived measurements"):
            summary.load_experiment_corpus(self.directory)
        artifact.write_bytes(original)

        for metric in ("wall_ns", "throughput_mib_s"):
            changed = copy.deepcopy(baseline)
            changed["stage_evidence"]["stages"]["parse"][metric]["candidate_median"] *= 2
            # Shape and local consistency pass; only replay knows the observed value.
            native_experiment.NativeComponentExperiment.model_validate(changed)
            artifact.write_text(record._render(
                changed, "# Changed stage evidence", contract=native_experiment.CONTRACT,
                schema_name=native_experiment.SCHEMA_NAME,
            ))
            with self.assertRaisesRegex(summary.SummaryError, "differs from its archived measurements"):
                summary.load_experiment_corpus(self.directory)
            with self.assertRaisesRegex(validate.CorpusError, "differs from its archived measurements"):
                validate.validate_corpus(self.directory)
        artifact.write_bytes(original)

        self.original.write_bytes(self.original.read_bytes() + b" ")
        with self.assertRaisesRegex(summary.SummaryError, "qualification byte binding"):
            summary.load_experiment_corpus(self.directory)
        with self.assertRaisesRegex(validate.CorpusError, "qualification byte binding"):
            validate.validate_corpus(self.directory)

    def test_few_samples_do_not_produce_a_claim_and_accept_is_refused(self) -> None:
        self._run(trials=2)
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as raised:
            record.main(self._arguments(decision="accepted"))
        self.assertEqual(raised.exception.code, 2)
        self.assertEqual(list(self.directory.glob("exp-*.md")), [])
        self.assertEqual(record.main(self._arguments()), 0)
        _, (item,) = summary.load_experiment_corpus(self.directory)
        self.assertIsNone(item["verdict"]["change_pct"])
        self.assertIsNone(item["results"][0]["metrics"]["wall_ns"]["ci95_low_pct"])
        self.assertEqual(validate.validate_corpus(self.directory).native_replayed, 1)

    def test_older_compact_records_remain_loadable_without_invented_stages(self) -> None:
        self._run()
        self.assertEqual(record.main(self._arguments()), 0)
        _, (item,) = summary.load_experiment_corpus(self.directory)
        artifact = Path(item.pop("_path"))
        item.pop("stage_evidence")
        artifact.write_text(record._render(
            item, "# Older compact evidence", contract=native_experiment.CONTRACT,
            schema_name=native_experiment.SCHEMA_NAME,
        ))
        _, (loaded,) = summary.load_experiment_corpus(self.directory)
        self.assertIsNone(loaded["stage_evidence"])
        self.assertEqual(validate.validate_corpus(self.directory).native_replayed, 1)
        self.assertNotIn("Native stage wall and throughput", summary.render([], native_components=[loaded]))

    def test_stage_html_shows_outer_samples_normalization_and_absent_intervals(self) -> None:
        self._run(trials=2)
        self.assertEqual(record.main(self._arguments()), 0)
        engine, components = summary.load_experiment_corpus(self.directory)
        page = report_html.render(timeline.project(engine, native_components=components))
        self.assertIn("<h4>Native stage wall and throughput</h4>", page)
        self.assertIn("one valid child ordinal", page)
        self.assertIn("serial total over 2 timed passes", page)
        self.assertIn("no per-stage observations", page)
        self.assertIn("Control MiB/s", page)
        self.assertIn("95% wall interval", page)
        for label in native_experiment.STAGE_LABELS.values():
            row = page.split(f'<th scope="row">{label}</th>', 1)[1].split("</tr>", 1)[0]
            self.assertIn('<td class="n">2</td><td class="n">—</td><td class="n">—</td>', html.unescape(row))
        components[0]["stage_evidence"] = None
        self.assertNotIn("<h4>Native stage wall and throughput</h4>",
            report_html.render(timeline.project(engine, native_components=components)))


if __name__ == "__main__":
    unittest.main()
