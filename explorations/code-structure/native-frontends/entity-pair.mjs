// Exact entity qualification only. This command does not enable projected-work timing.
// node entity-pair.mjs TYPESCRIPT_DIR JAVASCRIPT_PROBE SOURCE_FILE [SOURCE_FILE ...]
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, realpathSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { loadTypeScript, projectEntities } from "../collect_typescript_declaration_oracle.mjs";
import { difference } from "./record-comparison.mjs";

const entityKinds = new Set(["function", "class", "interface", "type_alias", "enum"]);
const fields = ["end", "kind", "name", "owner", "start"];
const offset = (value) => Number.isInteger(value) && value >= 0 && value <= 0xffffffff;

export function isAuthoredEntityArray(rows) {
  return Array.isArray(rows) && rows.every((row) =>
    row && JSON.stringify(Object.keys(row).sort()) === JSON.stringify(fields)
    && entityKinds.has(row.kind) && typeof row.name === "string"
    && offset(row.start) && offset(row.end) && row.start < row.end
    && (row.owner === null || offset(row.owner))
  );
}

export function classifyNativeRun(run) {
  if (run.error || run.signal || ![0, 2].includes(run.status)) {
    return { status: "native_error", reason: run.error?.message ?? run.signal ?? `exit ${run.status}` };
  }
  if (run.status === 2) {
    if (run.stdout !== "") return { status: "native_error", reason: "source refusal emitted stdout" };
    if (!run.stderr?.trim()) return { status: "native_error", reason: "source refusal lacked a diagnostic" };
    return { status: "source_refused" };
  }
  if (run.stderr !== "") return { status: "native_error", reason: "accepted source emitted stderr" };
  let payload;
  try {
    payload = JSON.parse(run.stdout);
  } catch {
    return { status: "native_error", reason: "accepted source did not emit JSON" };
  }
  if (!payload || Object.keys(payload).length !== 1 || !Array.isArray(payload.entities)) {
    return { status: "native_error", reason: "expected exactly one entities array" };
  }
  if (!isAuthoredEntityArray(payload.entities)) {
    return { status: "native_error", reason: "invalid authored entity fields" };
  }
  return { status: "accepted", entities: payload.entities };
}

export function compareProjections(oracle, oxc, swcNext) {
  if (oracle.status === "native_rejected") {
    if (oxc.status === "source_refused" && swcNext.status === "source_refused") {
      return { status: "source_refused" };
    }
    return { status: "disagreement", oracle, oxc, swcNext };
  }
  assert.equal(oracle.status, "accepted", "unexpected TypeScript oracle outcome");
  const compare = (native) => {
    if (native.status !== "accepted") return { ...native, status: "disagreement" };
    const facts = difference(oracle.entities, native.entities, Infinity, true);
    const exact = !facts.missing.length && !facts.extra.length
      && !facts.metadataDisagreements.length && !facts.orderMismatch;
    return { status: exact ? "exact" : "disagreement", ...facts };
  };
  const first = compare(oxc), second = compare(swcNext);
  return first.status === "exact" && second.status === "exact"
    ? { status: "exact", entities: oracle.entities }
    : { status: "disagreement", oracle, oxc: first, swcNext: second };
}

export function compareSource(ts, probe, sourceName, raw) {
  const oracle = projectEntities(ts, sourceName, raw);
  const project = (flag) => classifyNativeRun(spawnSync(probe, [flag, "--stdin", sourceName], {
    input: raw, encoding: "utf8", timeout: 30_000, maxBuffer: 4 * 1024 * 1024,
  }));
  return compareProjections(oracle, project("--entities"), project("--swc-entities"));
}

function main() {
  const [typescriptDirectory, probePath, ...sources] = process.argv.slice(2);
  assert.ok(typescriptDirectory && probePath && sources.length,
    "Usage: node entity-pair.mjs TYPESCRIPT_DIR JAVASCRIPT_PROBE SOURCE_FILE [SOURCE_FILE ...]");
  assert.equal(new Set(sources).size, sources.length, "duplicate source paths");
  const ts = loadTypeScript(typescriptDirectory), probe = realpathSync(probePath);
  const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");
  const executableSha256 = sha256(readFileSync(probe));
  const files = sources.map((path) => {
    const raw = readFileSync(path);
    return { path, bytes: raw.length, sha256: sha256(raw), ...compareSource(ts, probe, path, raw) };
  });
  assert.equal(sha256(readFileSync(probe)), executableSha256, "probe changed during qualification");
  const summary = {
    files: files.length,
    exactFiles: files.filter(({ status }) => status === "exact").length,
    refusedFiles: files.filter(({ status }) => status === "source_refused").length,
    disagreements: files.filter(({ status }) => status === "disagreement").length,
  };
  console.log(JSON.stringify({
    schema: 1, scope: "explicit-whole-file-entity-parity-only", projection: "js-ts-authored-entities-v1",
    oracle: { name: "typescript", version: ts.version },
    candidate: { executableSha256, oxc: "0.159.0", swcNext: "0.7.0" }, summary, files,
  }));
  if (summary.disagreements) process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
