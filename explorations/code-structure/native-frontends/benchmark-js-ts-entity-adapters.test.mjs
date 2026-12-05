import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { NativeWorker, replay } from "./benchmark-js-ts-entity-adapters.mjs";

const fixtureSource = (mode) => `#!${process.execPath}
import process from "node:process";
const mode = ${JSON.stringify(mode)};
if (mode === "ignore_term") process.on("SIGTERM", () => {});
if (mode === "ignore_term" || mode === "wait_for_term") setInterval(() => {}, 1000);
let pending = Buffer.alloc(0);
process.stdin.on("data", (chunk) => {
  pending = Buffer.concat([pending, chunk]);
  while (pending.length >= 4 && pending.length >= 4 + pending.readUInt32BE()) {
    const length = pending.readUInt32BE();
    const request = JSON.parse(pending.subarray(4, length + 4));
    pending = pending.subarray(length + 4);
    if (["hang", "ignore_term", "wait_for_term"].includes(mode)) continue;
    if (mode === "exit") process.exit(7);
    if (mode === "truncated") { process.stdout.end(Buffer.from([1, 0])); continue; }
    const response = mode === "malformed" ? "invalid" : JSON.stringify({
      id: request.id + Number(mode === "wrong_id"), status: "complete", payload: { entities: [] },
    });
    const bytes = Buffer.from(response), prefix = Buffer.alloc(4);
    prefix.writeUInt32BE(bytes.length);
    process.stdout.write(Buffer.concat([prefix, bytes]));
  }
});
process.stdin.on("end", () => {
  if (!["ignore_term", "wait_for_term"].includes(mode)) process.exit(0);
});
process.stderr.write("ready\\n");
`;

function assertReaped(worker) {
  assert.ok(worker.child.exitCode !== null || worker.child.signalCode !== null);
  assert.throws(() => process.kill(worker.child.pid, 0), { code: "ESRCH" });
}

async function fixture(t, mode, deadlineMs = 100) {
  const directory = mkdtempSync(join(tmpdir(), "fdu-benchmark-worker-"));
  const probe = join(directory, "worker.mjs");
  writeFileSync(probe, fixtureSource(mode), { mode: 0o755 });
  const worker = new NativeWorker(probe, deadlineMs);
  t.after(async () => {
    // The test controller owns final containment even when a red test fails.
    if (worker.child.exitCode === null && worker.child.signalCode === null) worker.child.kill("SIGKILL");
    await worker.closed;
    assertReaped(worker);
    rmSync(directory, { recursive: true });
  });
  const [ready] = await once(worker.child.stderr, "data");
  assert.equal(ready.toString(), "ready\n");
  const signals = [], kill = worker.child.kill.bind(worker.child);
  worker.child.kill = (signal = "SIGTERM") => { signals.push(signal); return kill(signal); };
  return { worker, directory, signals };
}

for (const mode of ["hang", "ignore_term"]) {
  test(`request failure reaps a ${mode} worker before rejecting and cleanup is shared`, { timeout: 5000 }, async (t) => {
    const { worker, signals } = await fixture(t, mode);
    await assert.rejects(worker.project(0, "zero.ts", Buffer.from("// zero\n")), /native request deadline exceeded/);
    assertReaped(worker);
    const closing = worker.close(true);
    assert.equal(worker.close(true), closing);
    await closing;
    await worker.close();
    assert.deepEqual(signals, mode === "hang" ? ["SIGTERM"] : ["SIGTERM", "SIGKILL"]);
  });
}

for (const mode of ["wait_for_term", "ignore_term"]) {
  test(`graceful close failure reaps a ${mode} worker before rejecting`, { timeout: 5000 }, async (t) => {
    const { worker, signals } = await fixture(t, mode);
    const closing = worker.close();
    await assert.rejects(closing, /Native worker did not exit/);
    assertReaped(worker);
    assert.equal(worker.close(true), closing);
    await assert.rejects(worker.close(), /Native worker did not exit/);
    assert.deepEqual(signals, mode === "wait_for_term" ? ["SIGTERM"] : ["SIGTERM", "SIGKILL"]);
  });
}

for (const mode of ["wrong_id", "malformed", "truncated", "exit"]) {
  test(`failed ${mode} transport is reaped without replacing its original error`, { timeout: 5000 }, async (t) => {
    const { worker } = await fixture(t, mode, 1000);
    const close = worker.close.bind(worker), cleanupError = new Error("secondary cleanup failure");
    worker.close = async (abort) => { await close(abort); throw cleanupError; };
    await assert.rejects(worker.project(0, "zero.ts", Buffer.from("// zero\n")), (error) => {
      assert.notEqual(error, cleanupError);
      assert.match(error.message, mode === "wrong_id" ? /1 !== 0/ : mode === "malformed" ? /JSON/ : /ended before its response/);
      return true;
    });
    assertReaped(worker);
  });
}

test("a signalling error is not mistaken for the owned child's exit", { timeout: 5000 }, async (t) => {
  const { worker, signals } = await fixture(t, "ignore_term");
  worker.child.emit("error", new Error("injected signal failure"));
  worker.child.emit("error", new Error("second injected signal failure"));
  await worker.close(true);
  assertReaped(worker);
  assert.deepEqual(signals, ["SIGTERM", "SIGKILL"]);
});

test("request preflight failure reaps the already owned worker", { timeout: 5000 }, async (t) => {
  const { worker } = await fixture(t, "good");
  await assert.rejects(worker.project(0, "invalid.ts", Buffer.from([255])), /invalid UTF-8/);
  assertReaped(worker);
  await worker.close(true);
});

test("spawn failure settles and repeated cleanup does not wait for a nonexistent child", { timeout: 5000 }, async () => {
  const worker = new NativeWorker(join(tmpdir(), "fdu-nonexistent-worker", "absent"), 100);
  await assert.rejects(worker.project(0, "zero.ts", Buffer.from("// zero\n")), /ended before its response/);
  await worker.close(true);
  assert.equal(worker.child.pid, undefined);
  assert.equal((await worker.closed).error.code, "ENOENT");
});

test("successful repeated replays use one worker and retain output accounting", { timeout: 5000 }, async (t) => {
  const { worker, directory, signals } = await fixture(t, "good", 1000);
  const raw = Buffer.from("// no entities\n"), source = join(directory, "zero.ts");
  writeFileSync(source, raw);
  const rows = [{ path: "zero.ts", bytes: raw.length,
    sha256: createHash("sha256").update(raw).digest("hex"), entities: 0 }];
  const expectedOutput = JSON.stringify({ path: "zero.ts", entities: [] }) + "\n";
  const pid = worker.child.pid;
  for (let pass = 0; pass < 3; pass++) {
    const result = await replay(directory, rows, worker.project.bind(worker), [[]]);
    assert.deepEqual(result.entities, [[]]);
    assert.equal(result.sample.outputBytes, Buffer.byteLength(expectedOutput));
    assert.equal(result.sample.orderedFactsSha256, createHash("sha256").update(expectedOutput).digest("hex"));
    assert.equal(worker.child.pid, pid);
    assert.equal(worker.child.exitCode, null);
  }
  await worker.close();
  await worker.close(true);
  assertReaped(worker);
  assert.deepEqual(signals, []);
});
