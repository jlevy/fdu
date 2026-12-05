"""Exercise immutable source identity, fail-closed receipts and operational evidence."""

from __future__ import annotations

import dataclasses
import hashlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import replay_python_compiler_supervisor as replay
from atomic_write import write_bytes_atomic, write_text_atomic


def git(repo, *args, data=None):
    environment = {
        **os.environ,
        "GIT_AUTHOR_NAME": "QA",
        "GIT_AUTHOR_EMAIL": "qa@example.invalid",
        "GIT_COMMITTER_NAME": "QA",
        "GIT_COMMITTER_EMAIL": "qa@example.invalid",
    }
    return (
        subprocess.check_output(
            replay.git_command(repo, *args),
            input=data,
            env=environment,
            stderr=subprocess.DEVNULL,
        )
        .decode()
        .strip()
    )


def repository(root):
    repo = root / "originals.git"
    subprocess.run(
        ["git", "init", "--bare", str(repo)], check=True, capture_output=True
    )
    sources = {
        "accepted.py": b"\xef\xbb\xbfx = 1\r\n",
        "refused.py": b"return\n",
        "latin.py": b"# coding: latin1\nx = '\xe9'\n",
        "invalid.py": b"x = '\xff'\n",
    }
    blobs = {
        name: git(repo, "hash-object", "-w", "--stdin", data=raw)
        for name, raw in sources.items()
    }
    tree = git(
        repo,
        "mktree",
        data="".join(
            f"100644 blob {blobs[name]}\t{name}\n" for name in sorted(blobs)
        ).encode(),
    )
    commit = git(repo, "commit-tree", tree, data=b"immutable QA originals\n")
    manifest = hashlib.sha256(
        "".join(f"{blobs[name]}\t{name}\n" for name in sorted(blobs)).encode()
    ).hexdigest()
    pin = {
        "commit": commit,
        "roots": ["."],
        "files": len(blobs),
        "bytes": sum(map(len, sources.values())),
        "inventory": manifest,
    }
    return repo, pin, sources


FAKE_BINARY = """#!{python}
import hashlib,json,os,struct,sys,time
from pathlib import Path
TEST = {test!r}
MODE = {mode!r}
if '--list' in sys.argv:
    print(TEST+': test')
    raise SystemExit(0)
if MODE == 'timeout':
    time.sleep(60)
p=Path(os.environ['FDU_QA_COMPILER_PACK']).open('rb')
def framed():
    n=struct.unpack('>I',p.read(4))[0]
    return json.loads(p.read(n))
header=framed()
rows=[]
for _ in range(header['cases']):
    case=framed(); raw=p.read(case['source_bytes'])
    row={{'sequence':case['sequence'],'source_bytes':len(raw),
         'expected_status':case['status'],'expected_sha256':case['source_sha256'],
         'observed_status':case['status'],'observed_sha256':hashlib.sha256(raw).hexdigest(),
         'error_kind':None,'status_matches':True,'digest_matches':True}}
    rows.append(row)
if MODE == 'unavailable':
    rows[0]['observed_status']='unavailable'; rows[0]['status_matches']=False
if MODE == 'digest':
    rows[0]['observed_sha256']='0'*64; rows[0]['digest_matches']=False
if MODE == 'identity': rows[0]['sequence']=2
if MODE == 'flags': rows[0]['status_matches']=False
if MODE == 'bool-size': rows[0]['source_bytes']=True
bad=sum(not(r['status_matches'] and r['digest_matches']) for r in rows)
completion={{'schema':header['schema'],'complete':True,'cases':len(rows),'mismatches':bad,'launches':1}}
raw=''.join(json.dumps(row)+'\\n' for row in rows+[completion])
if MODE == 'duplicate': raw=raw.replace('"sequence": 1','"sequence": 1, "sequence": 1',1)
if MODE == 'truncated': raw=raw[:-1]
if MODE == 'trailing': raw+='{{}}\\n'
if MODE == 'oversized': raw='x'*2049+'\\n'+raw
# This test fixture publishes the deliberately malformed receipt as one whole file.
sys.path.insert(0,{scripts!r})
from atomic_write import write_text_atomic
write_text_atomic(Path(os.environ['FDU_QA_COMPILER_RECEIPTS']),raw)
raise SystemExit(101 if bad else 0)
"""


@unittest.skipUnless(os.name == "posix", "driver requires POSIX process cleanup")
class ReplayTest(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.repo, self.pin, self.sources = repository(self.root)

    def settings(self, mode="good", name="output"):
        binary = self.root / f"test-{name}"
        write_text_atomic(
            binary,
            FAKE_BINARY.format(
                python=sys.executable,
                test=replay.TEST,
                mode=mode,
                scripts=str(replay.ROOT / "scripts"),
            ),
        )
        binary.chmod(0o700)
        return replay.Settings(
            Path(sys.executable),
            replay.file_hash(Path(sys.executable)),
            binary,
            replay.file_hash(binary),
            {"fixture": self.repo},
            ("fixture",),
            self.root / name,
            5,
        )

    def execute(self, settings):
        return replay.run(settings, pins={"fixture": self.pin})

    def test_immutable_blob_pack_and_original_encoding_remain_distinct(self):
        settings = self.settings()
        code, report = self.execute(settings)
        self.assertEqual(
            code, 1
        )  # Fixture has refusals/exclusions absent from the registered corpora.
        self.assertTrue(report["complete"])
        self.assertFalse(report["all_registered_originals"])
        self.assertEqual(report["summary"]["direct"], {"accepted": 2, "refused": 2})
        self.assertEqual(
            report["summary"]["projection_encoding"],
            {"eligible": 2, "invalid": 1, "excluded": 1},
        )
        with (settings.output / "originals.pack").open("rb") as stream:

            def metadata():
                size = int.from_bytes(stream.read(4), "big")
                return json.loads(stream.read(size))

            self.assertEqual(metadata(), {"schema": replay.SCHEMA, "cases": 4})
            for row in report["files"]:
                value = metadata()
                raw = stream.read(value["source_bytes"])
                self.assertEqual(raw, self.sources[row["path"]])
                self.assertEqual(
                    value["source_sha256"], hashlib.sha256(raw).hexdigest()
                )
                self.assertEqual(row["rust"]["observed_sha256"], row["sha256"])
            self.assertEqual(stream.read(), b"")
        self.assertEqual(
            len(
                json.loads((settings.output / "encoding-exclusions.json").read_text())[
                    "files"
                ]
            ),
            1,
        )

    def test_registry_drift_and_missing_checkout_never_publish_a_pack(self):
        for change in ("missing", "manifest", "bytes"):
            with self.subTest(change=change):
                settings = self.settings(name=change)
                pin = dict(self.pin)
                if change == "missing":
                    settings = dataclasses.replace(
                        settings, repositories={"fixture": self.root / "missing"}
                    )
                else:
                    pin["inventory" if change == "manifest" else "bytes"] = (
                        "0" * 64 if change == "manifest" else 0
                    )
                code, report = replay.run(settings, pins={"fixture": pin})
                self.assertEqual(code, 2)
                self.assertFalse(report["complete"])
                self.assertEqual(report["files"], [])
                self.assertFalse((settings.output / "originals.pack").exists())
                self.assertFalse((settings.output / "rust.log").exists())

    def test_oversize_blob_header_is_refused_before_body_read(self):
        class HeaderOnly(io.BytesIO):
            def read(self, size=-1):
                raise AssertionError("unbounded body read")

        oid = "a" * 40
        process = SimpleNamespace(
            stdin=io.BytesIO(),
            stdout=HeaderOnly(f"{oid} blob {replay.SOURCE_BYTES + 1}\n".encode()),
        )
        with self.assertRaises(replay.ReplayFault):
            replay.read_blob(
                process, {"git_blob": oid, "bytes": replay.SOURCE_BYTES + 1}
            )

    def test_wrong_blob_digest_and_truncation_are_unavailable(self):
        oid = "a" * 40
        for raw in (b"x\n", b""):
            with self.subTest(raw=raw):
                process = SimpleNamespace(
                    stdin=io.BytesIO(),
                    stdout=io.BytesIO(f"{oid} blob 1\n".encode() + raw),
                )
                with self.assertRaises(replay.ReplayFault):
                    replay.read_blob(process, {"git_blob": oid, "bytes": 1})

    def test_operational_compiler_failure_preserves_all_direct_rows_without_a_pack(
        self,
    ):
        settings = self.settings()
        with patch.object(
            replay,
            "compiler_admission",
            side_effect=MemoryError("private source must not leak"),
        ):
            code, report = self.execute(settings)
        self.assertEqual(code, 2)
        self.assertEqual(report["summary"]["direct"], {"unavailable": 4})
        self.assertFalse((settings.output / "originals.pack").exists())
        self.assertNotIn(
            "private source", (settings.output / "report.json").read_text()
        )

    def test_malformed_rust_receipts_keep_raw_evidence_and_never_qualify(self):
        for mode in (
            "identity",
            "flags",
            "bool-size",
            "duplicate",
            "truncated",
            "trailing",
            "oversized",
        ):
            with self.subTest(mode=mode):
                settings = self.settings(mode, mode)
                code, report = self.execute(settings)
                self.assertEqual(code, 2)
                self.assertFalse(report["complete"])
                self.assertEqual(report["fault"]["stage"], "rust_receipts")
                self.assertTrue((settings.output / "rust-receipts.jsonl").is_file())
                self.assertEqual(len(report["files"]), 4)

    def test_retained_receipt_must_match_validated_snapshot(self):
        check = replay.check_receipts
        replacement = b"{}\n"
        for timing in ("before", "after", "remove"):
            with self.subTest(timing=timing):
                settings = self.settings(name=f"receipt-drift-{timing}")
                receipt = settings.output / "rust-receipts.jsonl"
                observed = []

                def change(
                    raw,
                    rows,
                    exit_code,
                    *,
                    timing=timing,
                    receipt=receipt,
                    observed=observed,
                ):
                    observed.append(hashlib.sha256(raw).hexdigest())
                    if timing == "before":
                        write_bytes_atomic(receipt, replacement)
                    completion = check(raw, rows, exit_code)
                    if timing == "after":
                        write_bytes_atomic(receipt, replacement)
                    if timing == "remove":
                        receipt.unlink()
                    return completion

                with patch.object(replay, "check_receipts", side_effect=change):
                    code, report = self.execute(settings)
                self.assertEqual(code, 2)
                self.assertFalse(report["complete"])
                self.assertFalse(report["qualified"])
                self.assertEqual(
                    report["fault"],
                    {"stage": "rust_receipts", "code": "changed_after_read"},
                )
                self.assertEqual(report["receipt_sha256"], observed[0])
                self.assertEqual(
                    report["summary"]["direct"], {"accepted": 2, "refused": 2}
                )
                self.assertEqual(
                    report["summary"]["rust"], {"accepted": 2, "refused": 2}
                )
                if timing == "remove":
                    self.assertNotIn(receipt.name, report["artifacts"])
                else:
                    self.assertEqual(
                        report["artifacts"][receipt.name]["sha256"],
                        hashlib.sha256(replacement).hexdigest(),
                    )

    def test_receipt_size_limit_bounds_the_snapshot(self):
        receipt = self.root / "oversized-receipt.jsonl"
        write_bytes_atomic(receipt, b"12345")
        with (
            patch.object(replay, "RECEIPT_BYTES", 4),
            self.assertRaises(replay.ReplayFault) as caught,
        ):
            replay.read_receipt(receipt)
        self.assertEqual(caught.exception.stage, "rust_receipts")
        self.assertEqual(caught.exception.code, "file_limit")

        fifo = self.root / "receipt-fifo"
        os.mkfifo(fifo)
        with self.assertRaises(replay.ReplayFault) as caught:
            replay.read_receipt(fifo)
        self.assertEqual(caught.exception.code, "not_regular_file")

    def test_unavailable_and_digest_mismatch_remain_distinct(self):
        for mode, expected in (("unavailable", 2), ("digest", 1)):
            with self.subTest(mode=mode):
                settings = self.settings(mode, mode)
                code, report = self.execute(settings)
                self.assertEqual(code, expected)
                self.assertTrue(report["complete"])
                self.assertEqual(report["rust_completion"]["mismatches"], 1)
                self.assertFalse(
                    report["files"][0]["rust"]["status_matches"]
                    if mode == "unavailable"
                    else report["files"][0]["rust"]["digest_matches"]
                )

    def test_timeout_retains_log_and_unobserved_originals(self):
        settings = dataclasses.replace(self.settings("timeout"), timeout=0.1)
        code, report = self.execute(settings)
        self.assertEqual(code, 2)
        self.assertEqual(report["fault"], {"stage": "rust", "code": "timeout"})
        self.assertEqual(report["summary"]["rust"], {"unobserved": 4})
        self.assertTrue((settings.output / "rust.log").exists())

    def test_interrupted_replay_reaps_its_owned_process_group(self):
        settings = self.settings("timeout")
        settings.output.mkdir()
        pack = settings.output / "unused.pack"
        write_bytes_atomic(pack, b"")
        waiting = []
        original_wait = subprocess.Popen.wait

        def interrupt_once(process, *args, **kwargs):
            if not waiting:
                waiting.append(process)
                raise KeyboardInterrupt
            return original_wait(process, *args, **kwargs)

        with (
            patch.object(subprocess.Popen, "wait", new=interrupt_once),
            self.assertRaises(KeyboardInterrupt),
        ):
            replay.invoke_rust(settings, pack, {})
        self.assertIsNotNone(waiting[0].returncode)
        self.assertFalse((settings.output / "rust.log").exists())

    def test_runtime_limits_and_executable_pins_fail_before_source_reads(self):
        settings = self.settings()
        with patch.object(sys, "get_int_max_str_digits", return_value=0):
            code, report = self.execute(settings)
        self.assertEqual(code, 2)
        self.assertEqual(report["files"], [])
        other = dataclasses.replace(
            settings, output=self.root / "bad-pin", test_binary_sha256="0" * 64
        )
        code, report = self.execute(other)
        self.assertEqual(code, 2)
        self.assertEqual(report["fault"]["code"], "executable_digest_differs")

    def test_selection_and_failed_replay_keep_executable_drift_evidence(self):
        settings = self.settings(name="selection-drift")
        captured = replay.captured

        def changing_selection(*args, **kwargs):
            result = captured(*args, **kwargs)
            write_bytes_atomic(
                settings.test_binary,
                settings.test_binary.read_bytes() + b"\n# changed\n",
            )
            return result

        with patch.object(replay, "captured", side_effect=changing_selection):
            code, report = self.execute(settings)
        self.assertEqual(code, 2)
        self.assertEqual(report["files"], [])
        self.assertNotEqual(
            report["provenance"]["before"], report["provenance"]["after"]
        )
        other = self.settings("duplicate", "malformed-and-drift")
        invoke = replay.invoke_rust

        def changing_failure(*args):
            result = invoke(*args)
            write_bytes_atomic(
                other.test_binary, other.test_binary.read_bytes() + b"\n# changed\n"
            )
            return result

        with patch.object(replay, "invoke_rust", side_effect=changing_failure):
            code, report = self.execute(other)
        self.assertEqual(code, 2)
        self.assertFalse(report["qualified"])
        self.assertNotEqual(
            report["provenance"]["before"], report["provenance"]["after"]
        )
        self.assertTrue((other.output / "rust-receipts.jsonl").exists())

    def test_output_is_not_replaced_and_executable_drift_invalidates_receipts(self):
        settings = self.settings()
        settings.output.mkdir()
        marker = settings.output / "retained"
        write_bytes_atomic(marker, b"existing evidence")
        with self.assertRaises(FileExistsError):
            self.execute(settings)
        self.assertEqual(marker.read_bytes(), b"existing evidence")
        other = self.settings(name="drift")
        invoke = replay.invoke_rust

        def drifting(*args):
            result = invoke(*args)
            write_bytes_atomic(
                other.test_binary, other.test_binary.read_bytes() + b"\n# changed\n"
            )
            return result

        with patch.object(replay, "invoke_rust", side_effect=drifting):
            code, report = self.execute(other)
        self.assertEqual(code, 2)
        self.assertEqual(report["fault"]["stage"], "provenance")
        self.assertFalse(report["complete"])


if __name__ == "__main__":
    if sys.version_info[:5] != (3, 12, 13, "final", 0):
        raise SystemExit("select CPython 3.12.13 with -I -B -S")
    unittest.main()
