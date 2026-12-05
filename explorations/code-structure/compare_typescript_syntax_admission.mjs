// Compare exact parser inputs. The optional sibling Oxc binding is a parser
// alignment witness. The independent TypeScript compiler stays in every run.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { parseArgs } from "node:util";
import { loadTypeScript, parseSource } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { syntaxContextFixtures } from "./fixtures/typescript-syntax-contexts.mjs";
import { projectOxcInterfaceMembers, projectTypeScriptInterfaceMembers } from "./compare_typescript_interface_members.mjs";
import { projectOxcEnumMembers, projectTypeScriptEnumMembers } from "./compare_typescript_enum_members.mjs";
import { projectCompilerProfileMembers } from "./compare_typescript_compiler_profile.mjs";

const nativeParserVersion = "0.159.0";
const fixtures = JSON.parse(readFileSync(new URL("./fixtures/typescript-syntax-admission.json", import.meta.url), "utf8"));
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

function nativeSyntax(probe, mode, filename, raw, execute) {
  const result = execute(probe, [mode, "--stdin", filename], {
    input: raw, encoding: "utf8", timeout: 30_000,
  });
  if (result.error) throw result.error;
  assert.ok(result.status === 0 || result.status === 2, result.stderr || `Probe terminated: ${result.signal}`);
  if (result.status === 2) {
    assert.equal(result.stdout, "", "Native parser refusal emitted partial facts");
    assert.ok(result.stderr.trim(), "Native parser refusal has no diagnostic");
    return { admitted: false, exitCode: 2, entityCount: 0, diagnostics: result.stderr.trim() };
  }
  assert.equal(result.stderr, "", "Native parser admission emitted diagnostics");
  const { entities } = JSON.parse(result.stdout);
  assert.ok(Array.isArray(entities));
  return { admitted: true, exitCode: 0, entityCount: entities.length, diagnostics: "" };
}

function oxcSyntax(oxc, filename, source) {
  const { errors } = oxc.parseSync(filename, source, { astType: "ts", showSemanticErrors: false });
  return { admitted: errors.length === 0, diagnostics: errors.map(({ message, labels }) => ({ message, labels })) };
}

function checkerDiagnostics(ts, filename, source) {
  const options = { noLib: true, noResolve: true, noEmit: true, strict: true, target: ts.ScriptTarget.Latest };
  const input = ts.createSourceFile(filename, source, options.target, true);
  const host = {
    ...ts.createCompilerHost(options),
    getSourceFile: (name) => name === filename ? input : undefined,
    fileExists: (name) => name === filename,
    readFile: (name) => name === filename ? source : undefined,
  };
  const program = ts.createProgram([filename], options, host);
  return program.getSemanticDiagnostics(input).map(({ code, messageText }) => ({
    code, message: ts.flattenDiagnosticMessageText(messageText, "\n"),
  }));
}

function projection(interfaceProjection, enumProjection) {
  return {
    interfaceMembers: { status: interfaceProjection.status, count: interfaceProjection.interfaceMembers.length },
    enumMembers: { status: enumProjection.status, count: enumProjection.enumMembers.length },
  };
}

export function compareTypeScriptSyntaxAdmission({
  nativeProbe, ts, legacyOxc, alignedOxc, compareSwcNext = false, execute = spawnSync,
  activeFixtures = fixtures,
}) {
  return activeFixtures.map(({ id, family, filename, source, inspectChecker }) => {
    const raw = Buffer.from(source);
    const { diagnostics } = parseSource(ts, filename, raw);
    return {
      id, family, filename, source, sha256: sha256(raw),
      native: nativeSyntax(nativeProbe, "--entities", filename, raw, execute),
      swcNext: compareSwcNext ? nativeSyntax(nativeProbe, "--swc-entities", filename, raw, execute) : null,
      typescript: {
        admitted: diagnostics.length === 0,
        diagnostics,
        checkerDiagnostics: inspectChecker ? checkerDiagnostics(ts, filename, source) : null,
        projection: projection(projectTypeScriptInterfaceMembers(ts, filename, raw), projectTypeScriptEnumMembers(ts, filename, raw)),
      },
      legacyOxc: {
        ...oxcSyntax(legacyOxc, filename, source),
        projection: projection(projectOxcInterfaceMembers(legacyOxc, filename, raw), projectOxcEnumMembers(legacyOxc, filename, raw)),
      },
      alignedOxc: alignedOxc ? oxcSyntax(alignedOxc, filename, source) : null,
      compilerProfile: projectCompilerProfileMembers(ts, filename, raw),
    };
  });
}

export function summarizeContextAdmissions(rows) {
  const arms = ["native", "swcNext", "legacyOxc", "alignedOxc"];
  const groups = Map.groupBy(rows, ({ family }) => family);
  return Object.fromEntries([...groups].map(([family, cases]) => {
    const comparisons = {};
    for (const arm of arms) {
      const counts = { agrees: 0, extraAdmissions: 0, extraRefusals: 0, unmeasured: 0 };
      for (const row of cases) {
        const outcome = row[arm];
        if (outcome === null) counts.unmeasured++;
        else if (outcome.admitted === row.typescript.admitted) counts.agrees++;
        else if (outcome.admitted) counts.extraAdmissions++;
        else counts.extraRefusals++;
      }
      comparisons[arm] = counts;
    }
    return [family, { cases: cases.length, comparisons }];
  }));
}

const usage = `node explorations/code-structure/compare_typescript_syntax_admission.mjs
  --typescript-dir DIR --legacy-oxc-dir DIR --native-probe PATH [--aligned-oxc-dir DIR] [--compare-swc-next]
  [--fixture-set held-out|contexts]`;

async function main() {
  const { values } = parseArgs({ options: {
    "typescript-dir": { type: "string" }, "legacy-oxc-dir": { type: "string" },
    "native-probe": { type: "string" }, "aligned-oxc-dir": { type: "string" },
    "compare-swc-next": { type: "boolean" },
    "fixture-set": { type: "string", default: "held-out" }, help: { type: "boolean" },
  } });
  if (values.help) {
    process.stdout.write(`${usage}\n`);
    return;
  }
  const nativeProbe = values["native-probe"];
  assert.ok(values["typescript-dir"] && values["legacy-oxc-dir"] && nativeProbe, usage);
  const fixtureSet = values["fixture-set"];
  assert.ok(fixtureSet === "held-out" || fixtureSet === "contexts", "Unknown TypeScript admission fixture set");
  const activeFixtures = fixtureSet === "contexts" ? syntaxContextFixtures() : fixtures;
  const ts = loadTypeScript(values["typescript-dir"]);
  const legacyOxc = await loadOxc(values["legacy-oxc-dir"]);
  const alignedDir = values["aligned-oxc-dir"];
  const alignedOxc = alignedDir ? await loadOxc(alignedDir, nativeParserVersion) : null;
  const compareSwcNext = values["compare-swc-next"];
  const executableSha256 = sha256(readFileSync(nativeProbe));
  const rows = compareTypeScriptSyntaxAdmission({ nativeProbe, ts, legacyOxc, alignedOxc, compareSwcNext, activeFixtures });
  const report = {
    formatVersion: 1,
    ...(fixtureSet === "contexts" ? { fixtureSet, contextSummary: summarizeContextAdmissions(rows) } : {}),
    tools: {
      node: process.version,
      native: { expectedParserVersion: nativeParserVersion, sha256: executableSha256, mode: "--entities --stdin" },
      swcNext: compareSwcNext
        ? { expectedParserVersion: "0.7.0", sha256: executableSha256, mode: "--swc-entities --stdin" }
        : null,
      typescript: ts.version,
      legacyOxc: "0.95.0",
      alignedOxc: alignedOxc ? { packageVersion: nativeParserVersion, mode: "syntax only" } : null,
    },
    fixtures: rows,
  };
  assert.equal(sha256(readFileSync(nativeProbe)), executableSha256, "native probe changed during comparison");
  process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
}

if (import.meta.main) await main();
