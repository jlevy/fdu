import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import {
  esmSyntax, joinDeclarationTarget, projectOxcEsmDeclarations, projectTypeScriptEsmDeclarations,
} from "./compare_javascript_esm_declaration_targets.mjs";

const typescript = process.env.TYPESCRIPT_DIR;
const oxcDirectory = process.env.OXC_DIR;
const ts = loadTypeScript(typescript);
const oxc = await loadOxc(oxcDirectory);

function project(path, source) {
  const expected = projectTypeScriptEsmDeclarations(ts, path, source);
  const actual = projectOxcEsmDeclarations(oxc, path, source);
  assert.deepEqual(actual, expected);
  return actual;
}

function locate(source, text, containing = text) {
  const bytes = Buffer.from(source);
  const start = bytes.indexOf(containing);
  assert.ok(start >= 0, `Missing labelled substring: ${containing}`);
  const found = bytes.indexOf(text, start);
  assert.ok(found >= start && found < start + Buffer.byteLength(containing), `Missing labelled token: ${text}`);
  return [found, found + Buffer.byteLength(text)];
}

test("default, named, quoted and namespace imports retain distinct original identifier anchors", () => {
  const importer = String.raw`// 🧭 UTF-8 coordinates before CRLF and escaped tokens.
import DefaultLocal, { ori\u0067in as renamed, "beta-name" as shown } from "./target.js";
import { default as alias } from './target.js';
import * as ns from './target.js';
import "./side.js";
import {} from "./empty.js";
import data from "./typed.js" with { type: "json" };
`.replace(/\n/gu, "\r\n");
  assert.deepEqual(esmSyntax("entry.js", importer), { status: "accepted" });
  const fact = (name, text = name, containing = text) => ({ name, span: locate(importer, text, containing) });
  const packet = (specifier, literal, bindings, containing = literal, configured = false) => ({
    specifier, span: locate(importer, literal, containing), configured, bindings,
  });
  const expected = [
    packet("./target.js", '"./target.js"', [
      { kind: "default", imported: { name: "default", span: null }, local: fact("DefaultLocal") },
      { kind: "named", imported: fact("origin", String.raw`ori\u0067in`), local: fact("renamed") },
      { kind: "named", imported: fact("beta-name", '"beta-name"'), local: fact("shown") },
    ]),
    packet("./target.js", "'./target.js'", [
      { kind: "named", imported: fact("default"), local: fact("alias") },
    ], "import { default as alias } from './target.js'"),
    packet("./target.js", "'./target.js'", [{ kind: "namespace", imported: null, local: fact("ns", "ns", "as ns") }],
      "import * as ns from './target.js'"),
    packet("./side.js", '"./side.js"', []),
    packet("./empty.js", '"./empty.js"', []),
    packet("./typed.js", '"./typed.js"', [
      { kind: "default", imported: { name: "default", span: null }, local: fact("data") },
    ], '"./typed.js"', true),
  ];
  assert.deepEqual(project("entry.js", importer).imports, expected);
});

test("local export lists target exact authored identifiers and remote edges have explicit outcomes", () => {
  const text = String.raw`// 🐍 Binding targets should refer to names that declare them.
import { outside } from './remote.js';
export default class Named {}
export function ori\u0067in() {}
const { key: local, ...rest } = input;
export { local as "beta-name", rest, outside as forwarded };
var duplicate; if (condition) { var duplicate; var blockOnly; }
export { duplicate, blockOnly };
var single; function inner() { var single; }
export { single };
export * from './star.js';
export * as space from './space.js';
export { default as indirect } from './named.js';
`;
  assert.deepEqual(esmSyntax("target.js", text), { status: "accepted" });
  const facts = project("target.js", text);
  const named = (name, kind, spelling = name, containing = spelling) => ({
    kind, name, span: locate(text, spelling, containing),
  });
  assert.deepEqual(facts.exports, [
    { name: "default", kind: "declaration", declaration: named("Named", "class") },
    { name: "origin", kind: "declaration", declaration: named("origin", "function", String.raw`ori\u0067in`) },
    { name: "beta-name", kind: "declaration", declaration: named("local", "variable") },
    { name: "rest", kind: "declaration", declaration: named("rest", "variable") },
    { name: "forwarded", kind: "imported_reexport", declaration: null },
    { name: "duplicate", kind: "multiple_declarations", declaration: null },
    { name: "blockOnly", kind: "unavailable_local_declaration", declaration: null },
    { name: "single", kind: "declaration", declaration: named("single", "variable", "single", "var single; function") },
    { name: "space", kind: "namespace_reexport", declaration: null },
    { name: "indirect", kind: "named_reexport", declaration: null },
  ]);
  assert.deepEqual(facts.exportSources, [
    { specifier: "./star.js", span: locate(text, "'./star.js'"), kind: "star_reexport" },
    { specifier: "./space.js", span: locate(text, "'./space.js'"), kind: "namespace_reexport" },
    { specifier: "./named.js", span: locate(text, "'./named.js'"), kind: "named_reexport" },
  ]);
  const accepted = { status: "accepted" };
  const modules = new Map([["target.js", { syntax: accepted, facts }]]);
  const path = { status: "resolved", path: "target.js" };
  const request = { configured: false };
  const importer = { syntax: accepted };
  const member = (name) => ({ kind: "named", imported: { name } });
  for (const [name, status] of [
    ["default", "linked"], ["origin", "linked"], ["beta-name", "linked"],
    ["forwarded", "imported_reexport"], ["indirect", "named_reexport"], ["space", "namespace_reexport"],
    ["absent", "star_reexport_unresolved"], ["blockOnly", "unavailable_local_declaration"], ["duplicate", "multiple_declarations"],
  ]) assert.equal(joinDeclarationTarget(importer, request, member(name), path, modules).status, status, name);
  assert.deepEqual(joinDeclarationTarget(importer, request, member("beta-name"), path, modules), {
    status: "linked", path: "target.js", declaration: named("local", "variable"),
  });
  assert.deepEqual(joinDeclarationTarget(importer, request, member("default"), { status: "missing" }, modules), { status: "path_missing" });
  assert.deepEqual(joinDeclarationTarget(importer, request, member("origin"), { status: "excluded", reason: "outside_inventory" }, modules),
    { status: "path_excluded", reason: "outside_inventory" });
  assert.deepEqual(joinDeclarationTarget(importer, request, { kind: "namespace" }, path, modules), { status: "namespace_import" });
  assert.deepEqual(joinDeclarationTarget(importer, request, { kind: "no_bindings" }, path, modules), { status: "import_without_bindings" });
  assert.deepEqual(joinDeclarationTarget(importer, { configured: true }, member("default"), path, modules), { status: "configured_import" });
});

test("direct exports require one authored module declaration for the exported name", () => {
  const cases = [
    ["export var X=1; var X;", "X"],
    ["var X; export var X=1;", "X"],
    ["export var X=1; if (condition) { var X; }", "X"],
    ["if (condition) { var X; } export var X=1;", "X"],
    ["export var { key: X } = value; var X;", "X"],
    ["export var [X] = values; var [X] = other;", "X"],
  ];
  for (const [text, name] of cases) {
    assert.deepEqual(esmSyntax("target.js", text), { status: "accepted" }, text);
    assert.deepEqual(project("target.js", text).exports, [
      { name, kind: "multiple_declarations", declaration: null },
    ], text);
  }

  const accepted = [
    "export var X=1; function separate() { var X; }",
    "export var X=1; if (condition) { let X; }",
    "export var X = () => {}; X.metadata = 1;",
    "export var { key: X } = value; function separate() { var X; }",
  ];
  for (const text of accepted) {
    const span = locate(text, "X");
    assert.deepEqual(esmSyntax("target.js", text), { status: "accepted" }, text);
    assert.deepEqual(project("target.js", text).exports, [
      { name: "X", kind: "declaration", declaration: { kind: "variable", name: "X", span } },
    ], text);
  }

  const mixed = "export var { key: X, keep: Y } = input; var X; export { X as Alias };";
  assert.deepEqual(project("target.js", mixed).exports, [
    { name: "X", kind: "multiple_declarations", declaration: null },
    { name: "Y", kind: "declaration", declaration: { kind: "variable", name: "Y", span: locate(mixed, "Y") } },
    { name: "Alias", kind: "multiple_declarations", declaration: null },
  ]);
});

test("module syntax, expression defaults and anonymous declarations are distinct from authored named targets", () => {
  const refused = esmSyntax("refused.js", "export { missing }; export const valid = 1;");
  assert.equal(refused.status, "syntax_refused");
  assert.equal(esmSyntax("refused.js", "export const x = 1; export { x };").status, "syntax_refused");
  assert.equal(esmSyntax("never-executed.js", 'import "unavailable"; throw new Error("Never run");').status, "accepted");
  const accepted = { status: "accepted" };
  const importer = { syntax: accepted };
  const request = { configured: false };
  const member = { kind: "default", imported: { name: "default" } };
  const cases = [
    ["const value = 1; export default value;", "default_expression"],
    ["export default function () {}", "anonymous_default_declaration"],
    ["export default class {}", "anonymous_default_declaration"],
    ["export * from './other.js';", "missing_export"],
    ["export const other = 1;", "missing_export"],
  ];
  for (const [text, status] of cases) {
    const facts = project("target.js", text);
    const modules = new Map([["target.js", { syntax: accepted, facts }]]);
    const path = { status: "resolved", path: "target.js" };
    assert.deepEqual(joinDeclarationTarget(importer, request, member, path, modules), { status, path: "target.js" });
  }
  const localDefault = "const value = () => {}; value.metadata = 1; export { value as default };";
  const named = project("target.js", localDefault);
  assert.deepEqual(named.exports, [{
    name: "default", kind: "declaration", declaration: { kind: "variable", name: "value", span: [6, 11] },
  }]);
  const modules = new Map([["target.js", { syntax: refused }]]);
  const path = { status: "resolved", path: "target.js" };
  assert.deepEqual(joinDeclarationTarget(importer, request, member, path, modules), { status: "target_unavailable", path: "target.js" });
  assert.deepEqual(joinDeclarationTarget({ syntax: refused }, request, member, path, modules), { status: "importer_unavailable" });
});

test("the CLI regenerates both upstream receipts and keeps the qualified path at its importer anchor", (t) => {
  const work = mkdtempSync(join(tmpdir(), "fdu-esm-declaration-test-"));
  t.after(() => rmSync(work, { recursive: true }));
  const root = join(work, "sources");
  mkdirSync(root);
  mkdirSync(join(root, "sub"));
  const sources = [
    ["broken.js", 'import Good from "./target.js"; export { unavailable };\n'],
    ["cjs.cjs", "module.exports = 1;\n"],
    ["entry.js", `import Def, { name as local, absent, repeated } from "./target.js";
import Other from "./cjs.cjs";
import Missing from "./missing.js";
import Broken from "./broken.js";
import Queried from "./target.js?mode=2";
import { name as Encoded } from "./sub/%2e%2e/target.js";
`],
    ["sub/entry.js", 'import Escaped from "../../sources/target.js";\n'],
    ["target.js", "export default class Authored {} export const name = 1; export var repeated=1; var repeated;\n"],
  ];
  const hash = (value) => createHash("sha256").update(value).digest("hex");
  for (const [path, source] of sources) writeFileAtomicSync(join(root, path), source);
  const pin = hash(sources.map(([path, source]) => `${JSON.stringify(path)}\t${hash(source)}\n`).join(""));
  const written = join(work, "imports.json");
  const paths = join(work, "paths.json");
  const output = join(work, "links.json");
  const run = (script, ...args) => {
    const result = spawnSync(process.execPath, ["--experimental-vm-modules", "--experimental-import-meta-resolve",
      fileURLToPath(new URL(script, import.meta.url)), ...args], { encoding: "utf8", timeout: 90_000 });
    if (result.error) throw result.error;
    return result;
  };
  for (const invocation of [
    run("collect_js_ts_import_oracle.mjs", oxcDirectory, root, "javascript", written),
    run("compare_javascript_esm_relative_targets.mjs", typescript, root, pin, written, paths),
  ]) assert.equal(invocation.status, 0, invocation.stderr || invocation.stdout);
  const compare = () => run("compare_javascript_esm_declaration_targets.mjs", typescript, oxcDirectory, root, pin, written, paths, output);
  const good = compare();
  assert.equal(good.status, 0, good.stderr || good.stdout);
  const report = JSON.parse(readFileSync(output));
  assert.deepEqual(report.summary.outcomes, {
    linked: 3, missing_export: 1, multiple_declarations: 1, path_excluded: 3, path_missing: 1,
    importer_unavailable: 1, target_unavailable: 1,
  });
  assert.equal(report.summary.syntax.syntax_refused, 1);
  assert.deepEqual(report.summary.linkedKinds, { default: 1, named: 2 });
  assert.deepEqual(report.summary.linkedDeclarationKinds, { class: 1, variable: 2 });
  const { links } = report.files.find(({ source }) => source === "entry.js");
  const first = links[0];
  assert.deepEqual(first.result, { status: "linked", path: "target.js", declaration: { kind: "class", name: "Authored", span: [21, 29] } });
  assert.deepEqual(links.find(({ local }) => local.name === "repeated").result, { status: "multiple_declarations", path: "target.js" });
  assert.deepEqual(links.find(({ local }) => local.name === "Queried").result, { status: "path_excluded", reason: "url_query" });
  assert.deepEqual(links.find(({ local }) => local.name === "Encoded").result, links.find(({ local }) => local.name === "local").result);
  const outside = report.files.find(({ source }) => source === "sub/entry.js").links[0];
  assert.deepEqual(outside.result, { status: "path_excluded", reason: "outside_inventory" });
  rmSync(output);
  const original = readFileSync(paths);
  const forged = JSON.parse(original);
  const entry = forged.files.find(({ source }) => source === "entry.js").occurrences[0];
  entry.candidate.path = "cjs.cjs";
  entry.reference.path = "cjs.cjs";
  writeFileAtomicSync(paths, JSON.stringify(forged, null, 2) + "\n");
  const changedPath = compare();
  assert.equal(changedPath.status, 1, changedPath.stderr);
  assert.match(changedPath.stderr, /compare_javascript_esm_relative_targets.mjs: receipt differs/u);
  assert.throws(() => readFileSync(output), { code: "ENOENT" });
  writeFileAtomicSync(paths, original);
  const changed = JSON.parse(readFileSync(written));
  changed.cases.find(({ source }) => source === "entry.js").facts[0].specifier = "./cjs.cjs";
  writeFileAtomicSync(written, JSON.stringify(changed, null, 2) + "\n");
  const changedWritten = compare();
  assert.equal(changedWritten.status, 1, changedWritten.stderr);
  assert.match(changedWritten.stderr, /collect_js_ts_import_oracle.mjs: receipt differs/u);
  assert.throws(() => readFileSync(output), { code: "ENOENT" });
});
