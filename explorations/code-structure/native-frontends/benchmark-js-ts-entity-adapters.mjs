// Paired, warm-process entity adapters on the registered original JS or TS files.
// No installation, build, scratch file, or output-file mutation is performed.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, realpathSync } from "node:fs";
import { arch, platform, release } from "node:os";
import { extname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { loadTypeScript, projectEntities } from "../collect_typescript_declaration_oracle.mjs";

// Same whole-file populations registered by compare-corpora.sh, including zero files.
const populations = {
  javascript: {
    commit: "0047ed0abd7037421d2295b3165a7b24de5b912f", files: 538, entities: 14916,
    manifest: "8f17fc6ca1b6897258b773af1e62f93307732e3f84f9d7500a6b7f8bd3aa4f41",
    extensions: new Set([".js", ".jsx", ".mjs", ".cjs"]),
  },
  typescript: {
    commit: "0006467fa4533d20aed5640b4cb396cb7d7ff204", files: 391, entities: 2260,
    manifest: "4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6",
    extensions: new Set([".ts", ".tsx", ".mts", ".cts"]),
  },
};
const requestLimit = 2 * 1024 * 1024;
const responseLimit = 4 * 1024 * 1024;
const now = () => process.hrtime.bigint();
const elapsed = (start) => Number(now() - start);
const sha256 = (value) => createHash("sha256").update(value).digest("hex");
const encodedOutput = (path, entities) => JSON.stringify({ path,
  entities: entities.map(({ kind, name, start, end, owner }) => ({ kind, name, start, end, owner })),
}) + "\n";

function sourceFiles(root, extensions) {
  const paths = [], pending = [""];
  while (pending.length) {
    const directory = pending.pop();
    for (const entry of readdirSync(join(root, directory), { withFileTypes: true })) {
      const path = directory ? `${directory}/${entry.name}` : entry.name;
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && extensions.has(extname(path))) paths.push(path);
    }
  }
  return paths.sort();
}

function request(id, path, raw) {
  assert.ok(isUtf8(raw), `${path}: invalid UTF-8`);
  const bytes = Buffer.from(JSON.stringify({ id, sourceName: path, source: raw.toString("utf8") }));
  assert.ok(bytes.length > 0 && bytes.length <= requestLimit, `${path}: request exceeds worker protocol`);
  return bytes;
}

/** One existing worker for the complete warmup and all measured passes. */
export class NativeWorker {
  constructor(probe, deadlineMs = 30000) {
    this.deadlineMs = deadlineMs;
    this.child = spawn(probe, ["--worker"], { stdio: ["pipe", "pipe", "pipe"] });
    this.pending = Buffer.alloc(0);
    this.output = this.child.stdout[Symbol.asyncIterator]();
    this.stderr = "";
    this.child.stderr.on("data", (bytes) => { this.stderr = (this.stderr + bytes.toString()).slice(-4096); });
    this.child.stdin.on("error", () => {}); // The response/exit check reports failed transport.
    this.closed = new Promise((done) => {
      // A spawn failure has no PID; errors while signalling a live child are
      // not evidence that the owned process has exited.
      this.child.on("error", (error) => { if (!this.child.pid) done({ error }); });
      this.child.once("exit", (code, signal) => done({ code, signal }));
    });
  }

  async read(length) {
    while (this.pending.length < length) {
      const { value, done } = await this.output.next();
      assert.ok(!done, `Native worker ended before its response: ${this.stderr}`);
      this.pending = Buffer.concat([this.pending, value]);
      assert.ok(this.pending.length <= responseLimit + 4, "Native worker exceeded response bound");
    }
    const bytes = this.pending.subarray(0, length);
    this.pending = this.pending.subarray(length);
    return bytes;
  }

  async project(id, path, raw) {
    let timer;
    const exchange = async () => {
      const bytes = request(id, path, raw);
      const prefix = Buffer.alloc(4);
      prefix.writeUInt32BE(bytes.length);
      this.child.stdin.write(prefix);
      this.child.stdin.write(bytes);
      const length = (await this.read(4)).readUInt32BE();
      assert.ok(length > 0 && length <= responseLimit, "Invalid native response length");
      const response = JSON.parse((await this.read(length)).toString("utf8"));
      assert.deepEqual(Object.keys(response).sort(), ["id", "payload", "status"]);
      assert.equal(response.id, id);
      assert.equal(response.status, "complete", `${path}: native source refusal`);
      assert.deepEqual(Object.keys(response.payload), ["entities"]);
      assert.ok(Array.isArray(response.payload.entities));
      return response.payload.entities;
    };
    try {
      return await Promise.race([exchange(), new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error(`${path}: native request deadline exceeded`)), this.deadlineMs);
      })]);
    } catch (error) {
      // Reap before returning the request failure. A later finally/close call
      // joins this same cleanup, and cannot replace the original failure.
      await this.close(true).catch(() => {});
      throw error;
    } finally {
      clearTimeout(timer);
    }
  }

  async waitForExit() {
    let timer;
    try {
      return await Promise.race([this.closed, new Promise((done) => {
        timer = setTimeout(() => done(null), this.deadlineMs);
      })]);
    } finally {
      clearTimeout(timer);
    }
  }

  async shutdown(abort) {
    if (abort) this.child.kill("SIGTERM");
    else this.child.stdin.end();
    let result = await this.waitForExit();
    const timedOut = result === null;
    if (timedOut && !abort) {
      this.child.kill("SIGTERM");
      result = await this.waitForExit();
    }
    if (result === null) {
      this.child.kill("SIGKILL");
      result = await this.waitForExit();
      assert.ok(result, "Native worker did not exit after SIGKILL");
    }
    if (!abort) {
      assert.ok(!timedOut, "Native worker did not exit");
      assert.deepEqual(result, { code: 0, signal: null }, this.stderr);
    }
  }

  close(abort = false) {
    this.closing ??= this.shutdown(abort);
    return this.closing;
  }
}

export function typescriptEntities(ts, path, raw) {
  const projected = projectEntities(ts, path, raw);
  assert.equal(projected.status, "accepted", `${path}: TypeScript source refusal`);
  assert.deepEqual(projected.diagnostics, []);
  return projected.entities;
}

function inventory(root, qualification, language) {
  const population = populations[language];
  assert.ok(population, "Choose javascript or typescript");
  assert.equal(qualification.language, language);
  assert.equal(qualification.sourceManifestSha256, population.manifest);
  assert.equal(qualification.cases.length, population.files);
  assert.equal(qualification.authoredEntityComparison.summary.exactCompleteFiles, population.files);
  const rows = qualification.cases.map((row) => {
    const comparison = row.authoredEntities;
    assert.ok(comparison && ["missing", "extra", "metadataDisagreements"].every((key) =>
      Array.isArray(comparison[key]) && comparison[key].length === 0) && comparison.orderMismatch === false,
    `${row.source}: incomplete source qualification`);
    assert.ok(Number.isSafeInteger(comparison.nativeFacts) && comparison.nativeFacts >= 0);
    assert.equal(comparison.matched, comparison.nativeFacts);
    assert.ok(Number.isSafeInteger(row.bytes) && row.bytes >= 0 && /^[a-f0-9]{64}$/.test(row.sha256));
    assert.ok(!isAbsolute(row.source));
    const path = realpathSync(join(root, row.source));
    const local = relative(root, path);
    assert.ok(local !== ".." && !local.startsWith(`..${sep}`) && !isAbsolute(local), "Source outside corpus root");
    return { path: row.source, bytes: row.bytes, sha256: row.sha256, entities: comparison.nativeFacts };
  }).sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  assert.deepEqual(rows.map(({ path }) => path), sourceFiles(root, population.extensions), "Original inventory differs");
  const manifest = createHash("sha256");
  for (const [id, row] of rows.entries()) {
    const raw = readFileSync(join(root, row.path));
    assert.equal(raw.length, row.bytes, row.path);
    assert.equal(sha256(raw), row.sha256, row.path);
    request(id, row.path, raw); // Preflight encoded transport limits on every original.
    manifest.update(`${JSON.stringify(row.path)}\t${row.sha256}\n`);
  }
  assert.equal(manifest.digest("hex"), population.manifest);
  assert.equal(rows.reduce((sum, row) => sum + row.entities, 0), population.entities);
  return rows;
}

export async function replay(root, rows, project, expected) {
  const outputs = [];
  const sample = { inputReadNs: 0, projectAdapterNs: 0, outputSerializeNs: 0, outputBytes: 0 };
  const cpuStart = process.cpuUsage();
  const start = now();
  for (const [id, row] of rows.entries()) {
    let begin = now();
    const raw = readFileSync(join(root, row.path));
    sample.inputReadNs += elapsed(begin);
    begin = now();
    const entities = await project(id, row.path, raw);
    sample.projectAdapterNs += elapsed(begin);
    begin = now();
    const encoded = encodedOutput(row.path, entities);
    sample.outputBytes += Buffer.byteLength(encoded);
    outputs.push({ raw, entities, encoded });
    sample.outputSerializeNs += elapsed(begin);
  }
  sample.wallNs = elapsed(start);
  sample.driverCpuMicroseconds = process.cpuUsage(cpuStart);
  sample.driverRssAfterPassBytes = process.memoryUsage().rss;

  // Whole-source identity and full ordered facts are checked outside the timer.
  const facts = createHash("sha256");
  for (const [index, row] of rows.entries()) {
    const output = outputs[index];
    assert.equal(output.raw.length, row.bytes, row.path);
    assert.equal(sha256(output.raw), row.sha256, row.path);
    assert.equal(output.entities.length, row.entities, row.path);
    if (expected) assert.deepEqual(output.entities, expected[index], row.path);
    facts.update(output.encoded);
  }
  sample.orderedFactsSha256 = facts.digest("hex");
  return { sample, entities: outputs.map(({ entities }) => entities) };
}

export async function benchmark(options) {
  assert.equal(process.version, "v24.18.0");
  assert.ok(Number.isSafeInteger(options.rounds) && options.rounds > 0, "rounds must be positive");
  const probe = realpathSync(options.probe), root = realpathSync(options.source);
  assert.match(options.probeSha256, /^[a-f0-9]{64}$/, "Pass the independently recorded executable SHA256");
  assert.equal(sha256(readFileSync(probe)), options.probeSha256, "Native executable differs before replay");
  const qualificationBytes = readFileSync(options.qualification);
  const qualification = JSON.parse(qualificationBytes);
  assert.equal(qualification.candidate?.executableSha256, options.probeSha256,
    "Qualify the same native executable before benchmarking");
  const rows = inventory(root, qualification, options.language);
  const typescript = realpathSync(options.typescript);
  const packageBytes = readFileSync(join(typescript, "package.json"));
  const packageInfo = JSON.parse(packageBytes);
  const implementation = join(typescript, packageInfo.main);
  const typescriptSha256 = sha256(readFileSync(implementation));
  const ts = loadTypeScript(typescript);
  const worker = new NativeWorker(probe);
  let complete = false;
  try {
    const adapters = {
      typescript: (_, path, raw) => typescriptEntities(ts, path, raw),
      native: (id, path, raw) => worker.project(id, path, raw),
    };
    const warmupReference = await replay(root, rows, adapters.typescript);
    const expected = warmupReference.entities;
    const warmupNative = await replay(root, rows, adapters.native, expected);
    assert.equal(warmupNative.sample.orderedFactsSha256, warmupReference.sample.orderedFactsSha256);
    const rounds = [];
    for (let round = 0; round < options.rounds; round++) {
      const order = round % 2 === 0 ? ["native", "typescript"] : ["typescript", "native"];
      const samples = {};
      for (const arm of order) {
        samples[arm] = (await replay(root, rows, adapters[arm], expected)).sample;
        assert.equal(samples[arm].orderedFactsSha256, warmupReference.sample.orderedFactsSha256);
      }
      rounds.push({ order, samples });
    }
    assert.equal(sha256(readFileSync(probe)), options.probeSha256, "Native executable changed during replay");
    assert.equal(sha256(readFileSync(implementation)), typescriptSha256, "TypeScript changed during replay");
    inventory(root, qualification, options.language);
    const median = (values) => {
      const sorted = [...values].sort((a, b) => a - b), mid = Math.floor(sorted.length / 2);
      return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
    };
    const report = {
      schema: 1, projection: "js-ts-authored-entities-v1", language: options.language,
      status: "exact", host: { os: platform(), architecture: arch(), release: release(), node: process.version },
      scope: {
        workload: "warm-process adapters: original file read, parse and named-entity projection, normalized JSONL serialization into memory",
        native: "one persistent native --worker; per-file request JSON encoding, pipe transport, parsing, projection, response JSON serialization and decoding included",
        typescript: "one loaded Compiler API; projectEntities includes isolated syntactic diagnostics, parsing, projection and byte offsets",
        output: "identical ordered {path,entities} JSONL bytes retained in memory; no output filesystem writes or terminal rendering",
        verification: "source bytes, every ordered fact, names, byte anchors and owners checked after every pass outside timers; zero-entity files retained",
        exclusions: "initial Node startup, module loading, native process startup before warmup, preflight and postflight hashing, report generation; not parser-core timings",
        cache: "one whole-corpus warmup per adapter; no filesystem cache eviction; no host-pressure gate",
        memory: "driver RSS sampled after each pass includes TypeScript, retained expected facts and all pass inputs/outputs; excludes native child; not a parser peak or process-tree total",
        cpu: "driver CPU only; native child CPU is not measured and must not be compared with TypeScript driver CPU",
      },
      sources: { commit: populations[options.language].commit, sourceManifestSha256: populations[options.language].manifest,
        files: rows.length, zeroEntityFiles: rows.filter(({ entities }) => entities === 0).length,
        bytes: rows.reduce((n, row) => n + row.bytes, 0), entities: rows.reduce((n, row) => n + row.entities, 0) },
      tools: { nativeExecutableSha256: options.probeSha256, typescriptVersion: ts.version, typescriptSha256,
        typescriptPackageSha256: sha256(packageBytes), benchmarkSha256: sha256(readFileSync(fileURLToPath(import.meta.url))),
        oracleSha256: sha256(readFileSync(new URL("../collect_typescript_declaration_oracle.mjs", import.meta.url))) },
      qualificationSha256: sha256(qualificationBytes),
      inventoryQualificationNativeSha256: qualification.candidate.executableSha256,
      orderedFactsSha256: warmupReference.sample.orderedFactsSha256,
      warmup: { typescript: warmupReference.sample, native: warmupNative.sample }, rounds,
      mediansWallNs: Object.fromEntries(["native", "typescript"].map((arm) => [arm, median(rounds.map(({ samples }) => samples[arm].wallNs))])),
    };
    complete = true;
    return report;
  } finally {
    try {
      await worker.close(!complete);
    } catch (error) {
      // A failed trial remains primary after its bounded cleanup attempt.
      if (complete) throw error;
    }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const { values } = parseArgs({ options: {
    language: { type: "string" }, source: { type: "string" }, qualification: { type: "string" },
    probe: { type: "string" }, "probe-sha256": { type: "string" }, typescript: { type: "string" },
    rounds: { type: "string", default: "5" },
  } });
  assert.ok(["language", "source", "qualification", "probe", "probe-sha256", "typescript"].every((key) => values[key]),
    "Usage: node benchmark-js-ts-entity-adapters.mjs --language javascript|typescript --source ROOT --qualification RECEIPT --probe NATIVE --probe-sha256 SHA256 --typescript PACKAGE_DIR [--rounds 5]");
  const report = await benchmark({ ...values, probeSha256: values["probe-sha256"], rounds: Number(values.rounds) });
  process.stdout.write(JSON.stringify(report, null, 2) + "\n");
}
