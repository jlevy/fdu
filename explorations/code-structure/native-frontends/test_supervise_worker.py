"""Fault-inject the isolated parser supervisor with a framed child process."""

from __future__ import annotations

import importlib.util
import signal
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "scripts"))
from atomic_write import write_text_atomic

TOOLS = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("supervise_worker", TOOLS / "supervise-worker.py")
supervisor = importlib.util.module_from_spec(spec)
spec.loader.exec_module(supervisor)

STUB = """
import json, os, signal, struct, sys, time
input = sys.stdin.buffer
output = sys.stdout.buffer
while prefix := input.read(4):
    request = json.loads(input.read(struct.unpack('>I', prefix)[0]))
    source = request['source']
    if source == 'overflow':
        output.write(struct.pack('>I', 0xffffffff))
        output.flush()
        continue
    if source == 'exit':
        os._exit(17)
    if source == 'close stdout then exit':
        os.close(1)
        time.sleep(0.02)
        os._exit(17)
    if source == 'sigsegv':
        os.kill(os.getpid(), signal.SIGSEGV)
    if source == 'close stdout then stall':
        os.close(1)
        time.sleep(60)
    if source == 'stall':
        time.sleep(60)
    response = {'id': request['id'], 'status': 'complete', 'payload': [source]}
    if source == 'wrong id':
        response['id'] = True
    if source == 'missing facts':
        response['payload'] = None
    if source == 'conflicting status':
        response['error'] = {'code': 'source_refused'}
    if source == 'syntax':
        response = {'id': request['id'], 'status': 'error', 'error': {'code': 'source_refused'}}
    if source == 'duplicate field':
        payload = ('{"id":0,' + json.dumps(response)[1:]).encode('utf-8')
    else:
        encoding = 'utf-16' if source == 'wrong encoding' else 'utf-8'
        payload = json.dumps(response).encode(encoding)
    output.write(struct.pack('>I', len(payload)) + payload)
    output.flush()
"""


class SupervisorTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        stub = Path(temporary.name) / "stub"
        write_text_atomic(stub, f"#!{sys.executable}\n{STUB}", encoding="utf-8")
        stub.chmod(0o700)
        self.worker = supervisor.ParserWorker(stub, deadline_seconds=2)
        self.addCleanup(self.worker.close)

    def test_exact_transport_and_syntax_refusal_keep_one_worker(self):
        source = "\ufeffdef café():\r\n    pass\r\n"
        self.assertEqual(self.worker.project(0, "a.py", source.encode())["payload"], [source])
        self.assertEqual(
            self.worker.project(1, "a.py", b"syntax")["error"]["code"], "source_refused"
        )
        self.assertEqual(self.worker.project(2, "b.py", b"second")["payload"], ["second"])
        self.assertEqual(self.worker.starts, 1)

    def test_invalid_responses_and_exit_discard_facts_then_restart(self):
        controls = [
            b"overflow",
            b"exit",
            b"wrong id",
            b"missing facts",
            b"conflicting status",
            b"duplicate field",
            b"wrong encoding",
        ]
        for offset, control in enumerate(controls):
            with self.subTest(control=control):
                rejected = self.worker.project(offset + 1, "a.js", control)
                self.assertEqual(rejected["error"]["code"], "worker_failed")
                self.assertNotIn("payload", rejected)
                accepted = self.worker.project(offset + 4, "a.js", b"after failure")
                self.assertEqual(accepted["payload"], ["after failure"])
        self.assertEqual(self.worker.starts, len(controls) + 1)

    def test_deadline_discards_facts_then_restarts(self):
        self.assertEqual(
            self.worker.project(0, "a.js", b"stall")["error"]["code"], "worker_timeout"
        )
        self.assertEqual(
            self.worker.project(1, "a.js", b"after timeout")["payload"], ["after timeout"]
        )
        self.assertEqual(self.worker.starts, 2)

    def test_pipe_eof_waits_briefly_to_preserve_crash_exit_code(self):
        delayed = self.worker.project(0, "a.js", b"close stdout then exit")
        self.assertEqual(delayed["error"]["code"], "worker_failed")
        self.assertEqual(delayed["error"]["return_code"], 17)
        self.assertNotIn("payload", delayed)
        self.assertEqual(
            self.worker.project(1, "a.js", b"after delayed exit")["payload"],
            ["after delayed exit"],
        )

        for trial in range(10):
            with self.subTest(trial=trial):
                crashed = self.worker.project(trial * 2 + 2, "a.js", b"sigsegv")
                self.assertEqual(crashed["error"]["code"], "worker_failed")
                self.assertEqual(crashed["error"]["return_code"], -signal.SIGSEGV)
                self.assertNotIn("payload", crashed)
                recovered = self.worker.project(trial * 2 + 3, "a.js", b"after sigsegv")
                self.assertEqual(recovered["payload"], ["after sigsegv"])

        stalled = self.worker.project(100, "a.js", b"close stdout then stall")
        self.assertEqual(stalled["error"]["code"], "worker_failed")
        self.assertEqual(stalled["error"]["return_code"], -signal.SIGKILL)
        self.assertNotIn("payload", stalled)
        self.assertEqual(
            self.worker.project(101, "a.js", b"after stall")["payload"],
            ["after stall"],
        )


if __name__ == "__main__":
    unittest.main()
