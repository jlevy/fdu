// Qualify the bounded TypeScript compiler recovery alongside the raw SWC outcome.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { writeFileAtomicSync } from "../../../scripts/atomic-write.mjs";
import { loadTypeScript, projectEntities } from "../collect_typescript_declaration_oracle.mjs";
import { registeredNeighborInputs, verifyExpandedReceipt } from "./compiler-profile-expanded.mjs";
import { runAmbientCandidate, sourceLimit, outputLimit, timeoutMs, compilerHeapMiB } from "./typescript-ambient-candidate.mjs";

const [typescriptDirectory, probe, referencePath, outputDirectory, ...extra] = process.argv.slice(2);
assert.ok(typescriptDirectory && probe && referencePath && outputDirectory && !extra.length,
  "Usage: qualify-typescript-ambient.mjs TYPESCRIPT_DIR SWC_PROBE RAW_NEIGHBOR_RECEIPT RESULTS_DIR");
const digest = (raw) => createHash("sha256").update(raw).digest("hex");
const readJson = (path) => JSON.parse(readFileSync(path, "utf8"));
const reference = readJson(referencePath), ts = loadTypeScript(typescriptDirectory);
const executableSha256 = digest(readFileSync(probe));
verifyExpandedReceipt(reference, "neighbors", executableSha256);
assert.deepEqual(reference.oracle, { name: "typescript", version: "5.9.3" });
const files = registeredNeighborInputs().map((input, index) => {
  const retained = reference.files[index];
  assert.deepEqual([retained.id, retained.source, retained.sourceText, retained.bytes, retained.sha256],
    [input.id, input.filename, input.source, input.raw.length, digest(input.raw)]);
  const observed = runAmbientCandidate(typescriptDirectory, probe, input.filename, input.raw);
  assert.deepEqual(observed.rawSwc, retained.candidate, `${input.id}: changed raw SWC arm`);
  assert.equal(observed.candidate.status, retained.oracle.status === "accepted" ? "accepted" : "source_refused", input.id);
  assert.deepEqual(observed.candidate.entities, retained.oracle.entities, input.id);
  return { id: input.id, source: input.filename, sourceText: input.source,
    bytes: input.raw.length, sha256: digest(input.raw), oracle: retained.oracle, ...observed };
});
assert.equal(files.length, 170);

const targets = [
  ["declaration-kinds", "ambient.ts", "declare function Outer() { interface Inner {} type Alias = number; enum E { A } }"],
  ["namespace", "ambient.ts", "declare namespace N { function Outer() { function Nested() {} } }"],
  ["class-owner", "ambient.ts", "declare class C { method() { function Outer() { class Nested {} } } }"],
  ["expression-owners", "ambient.ts", "declare function Outer() { const f = function Expr() { function Nested() {} }; const C = class Expr { method() { class Deep {} } }; }"],
  ["decorator-owner", "ambient.ts", "declare function Outer() { @((() => { function Decor() {} })()) class Inner {} }"],
  ["escaped-supplementary", "ambient.ts", "declare function Caf\\u00e9() { class 𐐀 {} }"],
  ["anonymous-zero", "ambient.d.ts", "export default function() {}"],
  ["anonymous-nested", "ambient.d.ts", "export default function() { class Nested {} }"],
  ["nested-sibling", "ambient.d.ts", "function Outer() { function Nested() { class Deep {} } } function Sibling() {}"],
  ["tsx", "ambient.tsx", "declare function Outer() { const view = <div />; class Nested {} }"],
  ...["ambient.mts", "ambient.cts", "ambient.d.mts", "ambient.d.cts"].map((filename) => [
    filename, filename, "declare function Outer() { class Nested {} }",
  ]),
  ["late-syntax", "ambient.d.ts", "function Outer() { class Nested {} } function broken("],
  ["wrong-dialect", "ambient.ts", "declare function Outer() { const view = <div />; class Nested {} }"],
  ["ordinary-passthrough", "ordinary.ts", "function Outer() { class Nested {} }"],
  ["invalid-utf8", "ambient.d.ts", Buffer.from([0xff])],
];
const targeted = targets.map(([id, source, text]) => {
  const raw = Buffer.isBuffer(text) ? text : Buffer.from("\ufeff// 🦀 original bytes\r\n" + text + "\r\n");
  const oracle = projectEntities(ts, source, raw);
  const observed = runAmbientCandidate(typescriptDirectory, probe, source, raw);
  assert.equal(observed.candidate.status, oracle.status === "accepted" ? "accepted" : "source_refused", id);
  assert.deepEqual(observed.candidate.entities, oracle.entities, id);
  return { id, source, sourceText: Buffer.isBuffer(text) ? null : raw.toString("utf8"),
    sourceBase64: raw.toString("base64"), bytes: raw.length, sha256: digest(raw), oracle, ...observed };
});
assert.equal(digest(readFileSync(probe)), executableSha256);
const manifest = readJson(resolve(typescriptDirectory, "package.json"));
const lock = readJson(new URL("./references/package-lock.json", import.meta.url));
const identities = {
  schema: 1, scope: "ambient-function-body-qualification-only-no-production-selection-or-timing",
  node: process.version,
  candidate: { path: "explorations/code-structure/native-frontends/typescript-ambient-candidate.mjs",
    sha256: digest(readFileSync(new URL("./typescript-ambient-candidate.mjs", import.meta.url))),
    testsSha256: digest(readFileSync(new URL("./typescript-ambient-candidate.test.mjs", import.meta.url))) },
  rawSwc: { executableSha256, swcNext: "0.7.0", mode: "--swc-compiler-profile-entities --stdin" },
  compiler: { name: manifest.name, version: manifest.version, integrity: lock.packages["node_modules/typescript"].integrity,
    main: manifest.main, moduleSha256: digest(readFileSync(resolve(typescriptDirectory, manifest.main))),
    manifestSha256: digest(readFileSync(resolve(typescriptDirectory, "package.json"))) },
  retainedReference: { path: referencePath, sha256: digest(readFileSync(referencePath)), identity: reference.identity },
  independentProjection: { reference: "retained traversal/owner-stack oracle rows; refreshed independently for targets",
    candidate: "parent-linked AST plus UTF-16/UTF-8 boundary table",
    literalBehaviors: "committed focused JS tests define declaration kinds, owners, and escaped byte spellings independently" },
  budgets: { sourceBytes: sourceLimit, childOutputBytes: outputLimit, perChildDeadlineMs: timeoutMs,
    compilerV8HeapMiB: compilerHeapMiB, note: "heap bound is not an RSS limit; raw SWC and compiler are serial children" },
};
function receipt(cohort, rows) {
  const summary = { files: rows.length, admitted: 0, refused: 0, entities: 0, compilerFallbacks: 0, rawSwcPreserved: true };
  for (const row of rows) {
    summary.admitted += Number(row.candidate.status === "accepted");
    summary.refused += Number(row.candidate.status === "source_refused");
    summary.entities += row.candidate.entities.length;
    summary.compilerFallbacks += Number(row.route === "typescript-ambient");
  }
  return { schema: 1, scope: identities.scope, cohort, identities, exact: true, summary, files: rows };
}
const neighbors = receipt("registered-170-neighbors", files), targetReceipt = receipt("targeted-ambient-variants", targeted);
assert.deepEqual(neighbors.summary, { files: 170, admitted: 125, refused: 45, entities: 465,
  compilerFallbacks: 1, rawSwcPreserved: true });
assert.deepEqual(targetReceipt.summary, { files: 18, admitted: 15, refused: 3, entities: 34,
  compilerFallbacks: 14, rawSwcPreserved: true });
for (const [name, value] of [["identities", identities], ["neighbors", neighbors], ["targets", targetReceipt]]) {
  const destination = resolve(outputDirectory, `typescript-ambient-${name}.json`);
  assert.ok(!existsSync(destination), `Refusing to overwrite ${destination}`);
  writeFileAtomicSync(destination, JSON.stringify(value, null, 2) + "\n");
}
console.log(JSON.stringify({ neighbors: neighbors.summary, targets: targetReceipt.summary }));
