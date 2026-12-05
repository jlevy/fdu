// TYPESCRIPT_DIR=... OXC_DIR=... JAVASCRIPT_SYNTAX_PROBE=... node --test explorations/code-structure/test_compare_typescript_syntax_admission.mjs
import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { compareTypeScriptSyntaxAdmission } from "./compare_typescript_syntax_admission.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const legacyOxc = await loadOxc(process.env.OXC_DIR);
const nativeProbe = process.env.JAVASCRIPT_SYNTAX_PROBE ?? process.env.JAVASCRIPT_PROBE;

test("the original specimens preserve parser admission, adapter facts, and checker diagnostics separately", {
  skip: !nativeProbe,
}, () => {
  const rows = compareTypeScriptSyntaxAdmission({ nativeProbe, ts, legacyOxc });
  assert.equal(rows.length, 20);
  assert.ok(rows.every((row) => row.alignedOxc === null));
  const classRests = rows.filter(({ id }) => id.includes("rest-rehearsal-overrefusal"));
  assert.equal(classRests.length, 3);
  for (const row of classRests) {
    assert.equal(row.native.admitted, true);
    assert.equal(row.typescript.admitted, true);
    assert.equal(row.legacyOxc.admitted, false);
    const [{ message, labels: [label] }] = row.legacyOxc.diagnostics;
    assert.equal(message, "Unexpected token");
    assert.equal(row.source.slice(label.start, label.end), "...");
    assert.equal(row.typescript.projection.interfaceMembers.count, 1);
    assert.equal(row.legacyOxc.projection.interfaceMembers.count, 0);
  }
  const loops = rows.filter(({ id }) => id.startsWith("typescript-parser-definite-"));
  assert.equal(loops.length, 2);
  for (const row of loops) {
    assert.equal(row.native.admitted, true);
    assert.equal(row.legacyOxc.admitted, true);
    assert.equal(row.typescript.admitted, false);
    assert.equal(row.typescript.diagnostics[0].code, 1005);
    assert.equal(row.typescript.projection.enumMembers.count, 0);
    assert.equal(row.typescript.checkerDiagnostics, null);
  }
  const escaped = rows.find(({ id }) => id === "typescript-parser-escaped-constructor-overrefusal");
  assert.equal(escaped.native.admitted, true);
  assert.equal(escaped.legacyOxc.admitted, true);
  assert.equal(escaped.typescript.admitted, false);
  assert.equal(escaped.typescript.diagnostics[0].code, 1260);
  assert.equal(escaped.typescript.projection.interfaceMembers.count, 0);
  assert.equal(escaped.legacyOxc.projection.interfaceMembers.count, 1);
  const freeFunctions = rows.filter(({ id }) => id.startsWith("free-function-decorated-rest-"));
  assert.deepEqual(freeFunctions.map(({ filename }) => filename), ["ordinary.ts", ".d.ts", "ordinary.cts"]);
  for (const row of freeFunctions) {
    assert.equal(row.native.admitted, false);
    assert.match(row.native.diagnostics, /Decorators are not valid here/u);
    assert.equal(row.native.entityCount, 0);
    // The compiler parser still accepts the exact source. The TypeScript member
    // adapter applies the native placement rule and refuses prior member facts.
    assert.equal(row.typescript.admitted, true);
    assert.equal(row.typescript.projection.interfaceMembers.count, 0);
    assert.equal(row.typescript.projection.enumMembers.count, 0);
    assert.equal(row.typescript.projection.interfaceMembers.status, "native_rejected");
    assert.equal(row.typescript.projection.enumMembers.status, "native_rejected");
    assert.equal(row.legacyOxc.admitted, false);
  }
  const indexNames = rows.filter(({ id }) => id.startsWith("class-index-keyword-"));
  assert.equal(indexNames.length, 6);
  for (const row of indexNames) {
    const compilerRefuses = !["class-index-keyword-await", "class-index-keyword-yield"].includes(row.id);
    assert.equal(row.native.admitted, true, row.id);
    assert.equal(row.typescript.admitted, !compilerRefuses, row.id);
    assert.equal(row.legacyOxc.admitted, compilerRefuses, row.id);
    if (compilerRefuses) assert.equal(row.typescript.diagnostics[0].code, 1359, row.id);
    else assert.ok(row.legacyOxc.diagnostics.length, row.id);
  }
  const checker = rows.filter(({ id }) => id.startsWith("checker-only-"));
  assert.deepEqual(checker.map(({ typescript }) => typescript.checkerDiagnostics.map(({ code }) => code)), [[2322], [2304]]);
  assert.ok(checker.every((row) => row.native.admitted && row.typescript.admitted && row.legacyOxc.admitted));
});

test("the optional parser receives unchanged inputs and leaves the other results visible", () => {
  const calls = [];
  const alignedOxc = {
    parseSync(filename, source, options) {
      calls.push({ filename, source, options });
      return { errors: [] };
    },
  };
  const execute = () => ({ status: 0, stdout: '{"entities":[]}', stderr: "" });
  const rows = compareTypeScriptSyntaxAdmission({ nativeProbe: "probe", ts, legacyOxc, alignedOxc, execute });
  assert.deepEqual(calls, rows.map(({ filename, source }) => ({ filename, source, options: { astType: "ts", showSemanticErrors: false } })));
  assert.ok(rows.some((row) => row.alignedOxc.admitted && !row.legacyOxc.admitted));
  assert.ok(rows.some((row) => row.alignedOxc.admitted && !row.typescript.admitted));
  assert.ok(rows.every((row) => !("projection" in row.alignedOxc)));
});

test("the report retains complete compiler-profile records beside compatibility refusals", () => {
  const execute = () => ({ status: 0, stdout: '{"entities":[]}', stderr: "" });
  const rows = compareTypeScriptSyntaxAdmission({ nativeProbe: "probe", ts, legacyOxc, execute });
  for (const { source, typescript, compilerProfile } of rows) {
    assert.equal(compilerProfile.admission.status, typescript.admitted ? "accepted" : "syntax_rejected");
    assert.deepEqual(compilerProfile.admission.diagnostics, typescript.diagnostics);
    assert.equal(compilerProfile.interfaces.interfaceMembers.length, Number(typescript.admitted));
    assert.equal(compilerProfile.enums.enumMembers.length, Number(typescript.admitted));
    if (typescript.admitted) {
      const raw = Buffer.from(source), [member] = compilerProfile.interfaces.interfaceMembers;
      assert.equal(raw.subarray(...member.key.span).toString("utf8"), member.key.raw);
      const [enumMember] = compilerProfile.enums.enumMembers;
      assert.equal(raw.subarray(...enumMember.key.span).toString("utf8"), "A");
    }
  }
  const decorated = rows.filter(({ id }) => id.startsWith("free-function-decorated-rest-"));
  assert.equal(decorated.length, 3);
  for (const row of decorated) {
    assert.equal(row.typescript.projection.interfaceMembers.status, "native_rejected");
    assert.equal(row.typescript.projection.enumMembers.status, "native_rejected");
    assert.equal(row.compilerProfile.interfaces.status, "accepted");
    assert.equal(row.compilerProfile.enums.status, "accepted");
  }
});

test("the optional SWC arm sees the original bytes and retains a distinct admission decision", () => {
  const calls = [];
  const execute = (_probe, [mode, stdin, filename], { input }) => {
    assert.equal(stdin, "--stdin");
    calls.push({ mode, filename, source: input.toString("utf8") });
    return mode === "--entities"
      ? { status: 0, stdout: '{"entities":[]}', stderr: "" }
      : { status: 2, stdout: "", stderr: "SWC source diagnostic" };
  };
  const rows = compareTypeScriptSyntaxAdmission({ nativeProbe: "probe", ts, legacyOxc, compareSwcNext: true, execute });
  assert.deepEqual(calls, rows.flatMap(({ filename, source }) => [
    { mode: "--entities", filename, source }, { mode: "--swc-entities", filename, source },
  ]));
  assert.ok(rows.every(({ native, swcNext }) => native.admitted && !swcNext.admitted && swcNext.entityCount === 0));
});

test("native refusal requires an empty result and a diagnostic", () => {
  const compare = (stdout, stderr) => compareTypeScriptSyntaxAdmission({
    nativeProbe: "probe", ts, legacyOxc, execute: () => ({ status: 2, stdout, stderr }),
  });
  assert.throws(() => compare('{"entities":[]}', "diagnostic"), /partial facts/u);
  assert.throws(() => compare("", ""), /no diagnostic/u);
});

test("the optional package version check refuses the old parser as an aligned binding", async () => {
  await assert.rejects(loadOxc(process.env.OXC_DIR, "0.159.0"), { code: "ERR_ASSERTION" });
});

const alignedDirectory = process.env.ALIGNED_OXC_DIR;

test("the audited npm binding matches native admission on the unchanged fixture", {
  skip: !alignedDirectory,
}, async () => {
  assert.ok(nativeProbe, "Pass JAVASCRIPT_SYNTAX_PROBE with the aligned package");
  const alignedOxc = await loadOxc(alignedDirectory, "0.159.0");
  const rows = compareTypeScriptSyntaxAdmission({ nativeProbe, ts, legacyOxc, alignedOxc });
  assert.equal(rows.length, 20);
  for (const row of rows) {
    assert.equal(row.alignedOxc.admitted, row.native.admitted, JSON.stringify({
      id: row.id, filename: row.filename, native: row.native, alignedOxc: row.alignedOxc,
    }));
  }
});
