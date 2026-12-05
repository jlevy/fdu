import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { registeredNeighborInputs } from "./compiler-profile-expanded.mjs";
import { runAmbientCandidate, sourceLimit } from "./typescript-ambient-candidate.mjs";

const typescriptDirectory = process.env.TYPESCRIPT_DIR;
const probe = process.env.SWC_COMPILER_PROFILE_PROBE;
assert.ok(typescriptDirectory && probe, "Set TYPESCRIPT_DIR and SWC_COMPILER_PROFILE_PROBE to the pinned existing tools");
const candidatePath = fileURLToPath(new URL("typescript-ambient-candidate.mjs", import.meta.url));
const digest = (raw) => createHash("sha256").update(raw).digest("hex");

function expectedRows(raw, definitions) {
  return definitions.map(([kind, name, owner, spelling = name]) => {
    const start = raw.indexOf(Buffer.from(spelling));
    assert.ok(start >= 0);
    return { kind, name, start, end: start + Buffer.byteLength(spelling),
      owner: owner === null ? null : raw.indexOf(Buffer.from(owner)) };
  });
}

test("ambient compiler candidate preserves nested original bytes instead of the refused prefix", () => {
  const raw = Buffer.from("\ufeff// 🦀\r\nfunction Outer() { class Nested {} }\r\n");
  const before = digest(raw), calls = [];
  const observed = runAmbientCandidate(typescriptDirectory, probe, "ambient.d.ts", raw, (command, args, options) => {
    calls.push(command);
    assert.equal(options.input, raw);
    assert.ok(args.includes("ambient.d.ts"));
    return spawnSync(command, args, options);
  });
  assert.deepEqual(calls, [probe, process.execPath]);
  assert.equal(digest(raw), before);
  assert.equal(observed.route, "typescript-ambient");
  assert.equal(observed.rawSwc.status, "source_refused");
  assert.deepEqual(observed.rawSwc.entities, []);
  assert.equal(observed.candidate.status, "accepted");
  assert.deepEqual(observed.candidate.entities, expectedRows(raw, [
    ["function", "Outer", null], ["class", "Nested", "Outer"],
  ]));
});

// Literal behaviors are independent of both projection implementations. In particular,
// a decorator's child declaration can precede the owning class's identifier in bytes.
const ambientCases = [
  ["all declaration kinds", "ambient.ts",
    "declare function Outer() { interface Inner {} type Alias = number; enum E { A } }",
    [["function", "Outer", null], ["interface", "Inner", "Outer"],
      ["type_alias", "Alias", "Outer"], ["enum", "E", "Outer"]]],
  ["ambient namespace", "ambient.ts",
    "declare namespace N { function Outer() { function Nested() {} } }",
    [["function", "Outer", null], ["function", "Nested", "Outer"]]],
  ["class lexical owner", "ambient.ts",
    "declare class C { method() { function Outer() { class Nested {} } } }",
    [["class", "C", null], ["function", "Outer", "C"], ["class", "Nested", "Outer"]]],
  ["expressions are not authored owners", "ambient.ts",
    "declare function Outer() { const f = function Expr() { function Nested() {} }; const C = class Expr { method() { class Deep {} } }; }",
    [["function", "Outer", null], ["function", "Nested", "Outer"], ["class", "Deep", "Outer"]]],
  ["decorator lexical owner", "ambient.ts",
    "declare function Outer() { @((() => { function Decor() {} })()) class Inner {} }",
    [["function", "Outer", null], ["function", "Decor", "Inner"], ["class", "Inner", "Outer"]]],
  ["escaped and supplementary identifiers", "ambient.ts",
    "declare function Caf\\u00e9() { class 𐐀 {} }",
    [["function", "Café", null, "Caf\\u00e9"], ["class", "𐐀", "Caf\\u00e9"]]],
  ["anonymous accepted zero", "ambient.d.ts", "export default function() {}", []],
  ["anonymous body descendants", "ambient.d.ts", "export default function() { class Nested {} }",
    [["class", "Nested", null]]],
  ["nested and sibling bodies", "ambient.d.ts",
    "function Outer() { function Nested() { class Deep {} } } function Sibling() {}",
    [["function", "Outer", null], ["function", "Nested", "Outer"],
      ["class", "Deep", "Nested"], ["function", "Sibling", null]]],
  ["TSX dialect", "ambient.tsx", "declare function Outer() { const view = <div />; class Nested {} }",
    [["function", "Outer", null], ["class", "Nested", "Outer"]]],
  ...["ambient.mts", "ambient.cts", "ambient.d.mts", "ambient.d.cts"].map((filename) => [
    filename, filename, "declare function Outer() { class Nested {} }",
    [["function", "Outer", null], ["class", "Nested", "Outer"]],
  ]),
];

for (const [label, filename, source, rows] of ambientCases) {
  test(`literal ambient behavior: ${label}`, () => {
    const raw = Buffer.from("\ufeff// 🦀 original bytes\r\n" + source + "\r\n");
    const observed = runAmbientCandidate(typescriptDirectory, probe, filename, raw);
    assert.equal(observed.rawSwc.status, "source_refused");
    assert.equal(observed.route, "typescript-ambient");
    assert.equal(observed.candidate.status, "accepted", observed.candidate.diagnostics);
    assert.deepEqual(observed.candidate.entities, expectedRows(raw, rows));
  });
}

function compilerChild(raw, filename, starts = [raw.indexOf("{")], options = {}) {
  return spawnSync(process.execPath, [candidatePath, "--compiler-ambient", typescriptDirectory,
    filename, JSON.stringify(starts)], { input: raw, encoding: "utf8", timeout: 30_000, ...options });
}

test("real syntactic and wrong-dialect refusals emit no declarations, including earlier valid ones", () => {
  for (const [filename, raw] of [
    ["ambient.d.ts", Buffer.from("function Outer() { class Nested {} } function broken(")],
    ["ambient.ts", Buffer.from("declare function Outer() { const view = <div />; class Nested {} }")],
    ["ambient.d.ts", Buffer.from([0xff])],
  ]) {
    const observed = runAmbientCandidate(typescriptDirectory, probe, filename, raw);
    assert.equal(observed.route, "raw-swc");
    assert.equal(observed.candidate.status, "source_refused");
    assert.deepEqual(observed.candidate.entities, []);
    const child = compilerChild(raw, filename);
    assert.equal(child.status, 2, child.stderr);
    assert.equal(child.stdout, "");
    assert.ok(JSON.parse(child.stderr).length > 0);
  }
});

function temporaryDirectory(t) {
  assert.ok(process.env.TMPDIR, "Set TMPDIR to the task's verified external scratch");
  const directory = mkdtempSync(join(process.env.TMPDIR, "ambient-candidate-test-"));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  return directory;
}

function temporaryProbe(t, program) {
  const directory = temporaryDirectory(t);
  const executable = join(directory, "probe.mjs");
  writeFileSync(executable, "#!/usr/bin/env node\n" + program);
  chmodSync(executable, 0o700);
  return executable;
}

const ambientRefusal = (start) => "javascript-probe: [Diagnostic { severity: Error, message: "
  + '"An implementation cannot be declared in ambient contexts", span: '
  + `${start}..${start + 1}, help: None, labels: [] }]`;

test("a diagnostic span must witness an actual retained ambient function body", (t) => {
  const raw = Buffer.from("function Ordinary() { class Nested {} }");
  const fakeProbe = temporaryProbe(t,
    `console.error(${JSON.stringify(ambientRefusal(raw.indexOf("{")))}); process.exitCode = 2;`);
  const observed = runAmbientCandidate(typescriptDirectory, fakeProbe, "ordinary.ts", raw);
  assert.equal(observed.route, "typescript-ambient");
  assert.equal(observed.candidate.status, "native_error");
  assert.deepEqual(observed.candidate.entities, []);
  assert.match(observed.candidate.diagnostics, /no corresponding compiler-retained ambient function body/u);
});

test("diagnostic wording, original opening byte, and TypeScript dialect all gate the compiler path", (t) => {
  const raw = Buffer.from("declare function Outer() { class Nested {} }");
  for (const [filename, diagnostic] of [
    ["ambient.js", ambientRefusal(raw.indexOf("{"))],
    ["ambient.ts", ambientRefusal(raw.indexOf("{") + 1)],
    ["ambient.ts", ambientRefusal(raw.indexOf("{")).replace("ambient contexts", "other contexts")],
    ["ambient.ts", ambientRefusal(raw.indexOf("{")) + "\nunrelated syntax refusal"],
  ]) {
    const fakeProbe = temporaryProbe(t, `console.error(${JSON.stringify(diagnostic)}); process.exitCode = 2;`);
    const observed = runAmbientCandidate(typescriptDirectory, fakeProbe, filename, raw);
    assert.equal(observed.route, "raw-swc");
    assert.equal(observed.candidate.status, "source_refused");
    assert.deepEqual(observed.candidate.entities, []);
  }
});

test("real malformed, partial, and failed native transports cannot turn into admitted files", (t) => {
  for (const program of [
    'console.log("not JSON");',
    'console.log(JSON.stringify({entities: []})); console.error("unexpected diagnostic");',
    'console.log(JSON.stringify({entities: []})); console.error("refusal"); process.exitCode = 2;',
    'console.log(JSON.stringify({entities: []})); process.exitCode = 1;',
    'console.log(JSON.stringify({entities: [{kind:"class",name:"Outside",start:100,end:107,owner:null}]}));',
  ]) {
    const fakeProbe = temporaryProbe(t, program);
    const observed = runAmbientCandidate(typescriptDirectory, fakeProbe, "ambient.d.ts", Buffer.from("class C {}"));
    assert.equal(observed.route, "raw-swc");
    assert.equal(observed.candidate.status, "native_error");
    assert.deepEqual(observed.candidate.entities, []);
  }
});

test("real compiler timeout and output overflow discard partial results", () => {
  const raw = Buffer.from("function Outer() { class Nested {} }");
  for (const budget of [{ timeout: 1 }, { maxBuffer: 16 }]) {
    let failedChild;
    const observed = runAmbientCandidate(typescriptDirectory, probe, "ambient.d.ts", raw,
      (command, args, options) => {
        const run = spawnSync(command, args, command === process.execPath ? { ...options, ...budget } : options);
        if (command === process.execPath) {
          failedChild = run;
        }
        return run;
      });
    assert.ok(failedChild.error, "The actual compiler child must hit the transport budget");
    assert.equal(observed.route, "typescript-ambient");
    assert.equal(observed.candidate.status, "native_error");
    assert.deepEqual(observed.candidate.entities, []);
  }
});

test("source budget refuses work before starting either child", () => {
  const observed = runAmbientCandidate(typescriptDirectory, probe, "ambient.d.ts", Buffer.alloc(sourceLimit + 1),
    () => { throw new Error("No child may start for an oversized source"); });
  assert.equal(observed.route, "source-budget");
  assert.equal(observed.rawSwc, null);
  assert.equal(observed.candidate.status, "native_error");
  const child = compilerChild(Buffer.alloc(sourceLimit + 1), "ambient.d.ts");
  assert.equal(child.status, 1);
  assert.equal(child.stdout, "");
  assert.match(child.stderr, /source exceeds qualification budget/u);
});

test("the candidate requires both the package and loaded compiler to be exactly 5.9.3", (t) => {
  const raw = Buffer.from("function Outer() { class Nested {} }");
  for (const [manifestVersion, moduleVersion] of [["5.9.2", "5.9.3"], ["5.9.3", "5.9.2"]]) {
    const directory = temporaryDirectory(t);
    writeFileSync(join(directory, "package.json"), JSON.stringify({
      name: "typescript", version: manifestVersion, main: "compiler.cjs",
    }));
    writeFileSync(join(directory, "compiler.cjs"), `module.exports = {version: ${JSON.stringify(moduleVersion)}};`);
    const observed = runAmbientCandidate(directory, probe, "ambient.d.ts", raw);
    assert.equal(observed.route, "typescript-ambient");
    assert.equal(observed.candidate.status, "native_error");
    assert.deepEqual(observed.candidate.entities, []);
    assert.match(observed.candidate.diagnostics, /5\.9\.2/u);
  }
});

test("the usable command reports both arms and uses distinct accepted and refusal exit statuses", () => {
  for (const [source, status, candidateStatus] of [
    ["function Outer() { class Nested {} }", 0, "accepted"],
    ["function Outer() { class Nested {} } function broken(", 2, "source_refused"],
  ]) {
    const run = spawnSync(process.execPath, [candidatePath, typescriptDirectory, probe, "ambient.d.ts"], {
      input: Buffer.from(source), encoding: "utf8", timeout: 30_000, maxBuffer: 4 * 1024 * 1024,
    });
    assert.equal(run.status, status, run.stderr);
    assert.equal(run.stderr, "");
    const observed = JSON.parse(run.stdout);
    assert.equal(observed.rawSwc.status, "source_refused");
    assert.equal(observed.candidate.status, candidateStatus);
    assert.equal(observed.candidate.entities.length, status === 0 ? 2 : 0);
  }
});

test("170 registered neighbors replay the retained authoritative rows without changing the raw SWC arm", {
  skip: process.env.TYPESCRIPT_NEIGHBOR_RECEIPT ? false : "Set TYPESCRIPT_NEIGHBOR_RECEIPT for retained-reference replay",
}, () => {
  const receipt = JSON.parse(readFileSync(process.env.TYPESCRIPT_NEIGHBOR_RECEIPT, "utf8"));
  assert.deepEqual(receipt.oracle, { name: "typescript", version: "5.9.3" });
  const executableSha256 = digest(readFileSync(probe));
  assert.equal(receipt.candidate.executableSha256, executableSha256);
  const inputs = registeredNeighborInputs();
  assert.equal(inputs.length, 170);
  assert.equal(receipt.files.length, inputs.length);
  let accepted = 0, refused = 0, fallback = 0, entities = 0;
  for (const [index, input] of inputs.entries()) {
    const expected = receipt.files[index];
    assert.deepEqual({ id: expected.id, source: expected.source, sourceText: expected.sourceText,
      bytes: expected.bytes, sha256: expected.sha256 }, {
      id: input.id, source: input.filename, sourceText: input.source, bytes: input.raw.length, sha256: digest(input.raw),
    });
    const observed = runAmbientCandidate(typescriptDirectory, probe, input.filename, input.raw);
    assert.deepEqual(observed.rawSwc, expected.candidate, `${input.id}: raw SWC changed`);
    const oracleStatus = expected.oracle.status === "accepted" ? "accepted" : "source_refused";
    assert.equal(observed.candidate.status, oracleStatus, input.id);
    assert.deepEqual(observed.candidate.entities, expected.oracle.entities, input.id);
    accepted += Number(oracleStatus === "accepted");
    refused += Number(oracleStatus === "source_refused");
    entities += observed.candidate.entities.length;
    fallback += Number(observed.route === "typescript-ambient");
  }
  assert.deepEqual({ accepted, refused, fallback, entities }, { accepted: 125, refused: 45, fallback: 1, entities: 465 });
  assert.equal(digest(readFileSync(probe)), executableSha256);
});
