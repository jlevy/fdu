// Independent Oxc projection for the standalone bounded Rust fixture probe.
// Usage: node test_typescript_scanner.mjs OXC_PACKAGE_DIRECTORY SCANNER_BINARY [SOURCE_FILE ...]
// All paths must already exist; this script never installs or builds dependencies.
// This fixture-level experiment does not close the scanner design gate or measure
// corpus accuracy. See the Rust module comment for the deliberately missing grammar.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const [packageDirectory, binary, ...sourcePaths] = process.argv.slice(2);
assert.ok(packageDirectory && binary, "Pass the installed Oxc package directory and compiled probe");
const manifest = JSON.parse(readFileSync(resolve(packageDirectory, "package.json"), "utf8"));
assert.equal(manifest.name, "oxc-parser");
assert.equal(manifest.version, "0.95.0");
const { parseSync } = await import(pathToFileURL(resolve(packageDirectory, manifest.main)).href);

// Keep the original AST assertions as a separate prerequisite, unchanged.
const reference = spawnSync(process.execPath, [
  fileURLToPath(new URL("./typescript-oracle.mjs", import.meta.url)), packageDirectory,
], { encoding: "utf8" });
assert.equal(reference.status, 0, reference.stderr);
process.stdout.write(reference.stdout);

function oracle(source, filename = "probe.tsx") {
  // Use one AST span convention while the filename selects the source grammar.
  const { program, errors, comments } = parseSync(filename, source, { astType: "ts" });
  assert.deepEqual(errors, [], `${filename}: comparison input must be valid for its source dialect`);
  const byte = (offset) => Buffer.byteLength(source.slice(0, offset));
  const events = [];
  const span = (kind, start, end) => ({ kind, start: byte(start), end: byte(end) });
  let overload;
  for (const wrapper of program.body) {
    const node = wrapper.type === "ExportNamedDeclaration" ? wrapper.declaration : wrapper;
    if (["TSDeclareFunction", "FunctionDeclaration"].includes(node?.type)) {
      const { id } = node;
      const role = node.type === "TSDeclareFunction" ? "signature" : "implementation";
      const group = overload?.name === id.name ? overload.group : byte(id.start);
      events.push({ ...span("function", id.start, id.end), name: id.name, group, role });
      overload = role === "signature" ? { name: id.name, group } : undefined;
    } else {
      overload = undefined;
      if (node?.type === "VariableDeclaration") {
        for (const { id, init } of node.declarations) {
          if (id.type === "Identifier" && init?.type === "ArrowFunctionExpression" && init.typeParameters) {
            events.push({ ...span("generic_arrow", id.start, id.end), name: id.name });
          }
        }
      }
    }
  }

  function visit(node) {
    if (!node || typeof node !== "object") return;
    if (node.type === "Literal" && node.regex) events.push(span("regex", node.start, node.end));
    if (node.type === "JSXText") events.push(span("jsx_text", node.start, node.end));
    if (node.type === "TemplateElement") {
      // The TypeScript AST range includes the opening and closing delimiters.
      // Oxc normalizes CRLF and CR in raw values while the span addresses source bytes.
      const rawStart = node.start + 1;
      const rawEnd = node.end - (node.tail ? 1 : 2);
      assert.equal(source.slice(rawStart, rawEnd).replace(/\r\n?/gu, "\n"), node.value.raw);
      events.push(span("template_raw", rawStart, rawEnd));
    }
    if (node.type === "BinaryExpression" && node.operator === "/") {
      // The AST bounds and comment nodes isolate the operator, independently of the probe's
      // slash-context heuristic. Do not search the fixture for a known expression or offset.
      const candidates = [];
      for (let position = node.left.end; position < node.right.start; position++) {
        const comment = comments.find(({ start, end }) => start <= position && position < end);
        if (comment) { position = comment.end - 1; continue; }
        if (!/\s/u.test(source[position])) candidates.push(position);
      }
      assert.equal(candidates.length, 1, "exactly one division operator between AST operands");
      assert.equal(source[candidates[0]], "/");
      events.push(span("division", candidates[0], candidates[0] + 1));
    }
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) value.forEach(visit);
      else if (value && typeof value === "object") visit(value);
    }
  }
  visit(program);
  return events;
}

function compare(source, records, filename = "probe.tsx") {
  assert.ok(records.length >= 1, "probe must emit a terminal record");
  assert.deepEqual(records.at(-1), { kind: "complete", bytes: Buffer.byteLength(source) });
  const events = records.slice(0, -1);
  const canonical = (items) => items.map((item) => JSON.stringify(Object.fromEntries(
    Object.entries(item).sort(([left], [right]) => left.localeCompare(right)),
  ))).sort();
  assert.deepEqual(canonical(events), canonical(oracle(source, filename)), `${filename}: scanner events differ from Oxc`);
}

function scan(source) {
  const result = spawnSync(resolve(binary), [], { input: source, encoding: "utf8", maxBuffer: 1024 * 1024 });
  assert.equal(result.error, undefined);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stderr, "");
  return result.stdout.trimEnd().split("\n").map((line) => JSON.parse(line));
}

const fixture = readFileSync(new URL("./fixtures/oracle.tsx", import.meta.url), "utf8");
// Rename every extracted identifier and move all spans, including an astral prefix.
// This detects implementations which reproduce fixture text or fixed byte positions.
const moved = "// moved 𐐀 🦀\n\n" + fixture
  .replaceAll("𐐀name", "𐐁renamed")
  .replaceAll("identity", "differentArrow");
const alternate = [
  "function convert(value: string): string;",
  "function convert(value: number): number;",
  "function convert(value: string | number) { return value; }",
  "const breakGroup = 1;",
  "function convert(value: boolean): boolean;",
  "function convert(value: boolean) { return value; }",
  "const choose = <Item,>(value: Item) => value;",
  "const comparison = 1 < 2;",
  "const divided = (8) /* operator trivia */ / /* more trivia */ (2);",
  'if (comparison) /[\\/{}]/u.test("/");',
  'if (comparison) { /a/.test("a"); }',
  '/[{}]/.test("}");',
  "const plain = <aside>function fake() /* text */ /notRegex/</aside>;",
  'const nested = `outer \\${ + 𐐀 ${`inner ${/[{}]/.test("{")}`} tail`;',
  'const escaped = `\\` \\${stillText} \\n`;',
].join("\n");
const crlfTemplate = 'const text = `𐐀\r\nbefore ${`inner\r\n🦀`} after\r\n`;\r\n';
const bareCrTemplate = crlfTemplate.replaceAll("\r\n", "\r");
const emptyJsx = "const empty = <div></div>;";
const slashContexts = [
  "const objectDivision = (1) / {} / 2;",
  "function declared() {}",
  '/[{}]/.test("{");',
  "if (true) {}",
  '/a/.test("a");',
].join("\n");
const propertyNames = [
  "function f() { return obj.function(); }",
  "const x = { function: 1 };",
  "function trivia() { return obj. /* member trivia */ function(); }",
  "const keys = { first: 1, function /* key trivia */ : 2, nested: { function // line trivia\r\n : 3 } };",
  "const divided = obj.function() / 2;",
  "const controlName = obj.if() / 2;",
  `const ordinary = { normal${" ".repeat(200)}: 1 };`,
].join("\n");
const sources = [fixture, moved, alternate, crlfTemplate, bareCrTemplate, emptyJsx, slashContexts, propertyNames];
for (const source of sources) compare(source, scan(source));

const records = scan(fixture);
const mutations = [
  ["missing declaration", (copy) => copy.splice(copy.findIndex(({ kind }) => kind === "function"), 1)],
  ["UTF-16 span substituted for UTF-8", (copy) => { copy.find(({ kind }) => kind === "function").end -= 2; }],
  ["overload split", (copy) => { const functions = copy.filter(({ kind }) => kind === "function"); functions[1].group = functions[1].start; }],
  ["generic arrow lost", (copy) => copy.splice(copy.findIndex(({ kind }) => kind === "generic_arrow"), 1)],
  ["JSX text treated as regex", (copy) => { copy.find(({ kind }) => kind === "jsx_text").kind = "regex"; }],
  ["regex treated as division", (copy) => { copy.find(({ kind }) => kind === "regex").kind = "division"; }],
  ["template boundary drift", (copy) => { copy.find(({ kind }) => kind === "template_raw").end++; }],
  ["duplicate token", (copy) => copy.splice(0, 0, { ...copy[0] })],
  ["missing terminal record", (copy) => copy.pop()],
];
for (const [description, mutate] of mutations) {
  const copy = structuredClone(records);
  mutate(copy);
  assert.throws(() => compare(fixture, copy), { name: "AssertionError" }, description);
}

// Unsupported lexical contexts and protective limits must fail with no success record.
const unsupported = [
  "const x = <div>{value}</div>;",
  "const x = <div><b>nested</b></div>;",
  "const x = <div title='attribute'>text</div>;",
  "const x = <div/>;",
  "const x = <T extends object>(value: T) => value;",
  "const expression = function () {} / 2 / 3;",
  "const expression = function named() {} / 2 / 3;",
  "const x = { function: function () {} };",
  "const x = { ...function () {} };",
  "function outer() { function inner() {} }",
  "const x = { function() {} };",
  `const x = { function${" ".repeat(132)}: 1 };`,
  "const x = `unterminated ${1",
  "(".repeat(33),
];
for (const source of unsupported) {
  const result = spawnSync(resolve(binary), [], { input: source, encoding: "utf8" });
  assert.equal(result.error, undefined);
  assert.equal(result.status, 2, source);
  assert.match(result.stderr, /TypeScript fixture probe:/u);
  assert.ok(!result.stdout.includes('"kind":"complete"'), source);
}
console.log(`Bounded Rust probe matches Oxc ${manifest.version}: ${sources.length} TSX inputs, ${mutations.length} comparator drift rejections, ${unsupported.length} explicit failures.`);

// Oxc's default template coordinates differ between JS and TS ASTs.
const dialectTemplate = '// 𐐀\nconst text = `before\r\n${value} after`; const empty = `${value}`;\n';
for (const extension of ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"]) {
  compare(dialectTemplate, scan(dialectTemplate), `template.${extension}`);
}

const generator = 'export function /* trivia */ * /* trivia */ 𐐀walk(x) { yield x; }\nfunction literal() {}';
for (const extension of ["js", "ts"]) {
  compare(generator, scan(generator), `generator.${extension}`);
}
const generatorRejections = [
  ["const make = function* expression() { yield 1; };", true],
  ["function** repeated() {}", false],
  ["function* () {}", false],
  ["function* 123() {}", false],
  ['function* "literal"() {}', false],
  ["function* missingParameters {}", false],
];
for (const [source, nativeAccepts] of generatorRejections) {
  assert.equal(parseSync("generator.js", source, { astType: "ts" }).errors.length === 0, nativeAccepts, source);
  const result = spawnSync(resolve(binary), [], { input: source, encoding: "utf8" });
  assert.equal(result.error, undefined);
  assert.equal(result.status, 2, source);
  assert.match(result.stderr, /TypeScript fixture probe:/u);
  assert.equal(result.stdout, "", source);
}
console.log("Named generator spans match Oxc and malformed or unsupported forms emit no declaration.");

// Project files run only after every fixture, drift control and explicit failure above.
if (sourcePaths.length > 0) {
  console.log("Project replay compares the prototype’s supported scanner events with Oxc.");
}
for (const sourcePath of sourcePaths) {
  try {
    const bytes = readFileSync(sourcePath);
    assert.ok(isUtf8(bytes), `${sourcePath}: source must be valid UTF-8`);
    const source = bytes.toString("utf8");
    const records = scan(source);
    compare(source, records, sourcePath);
    const digest = createHash("sha256").update(bytes).digest("hex");
    console.log(`${sourcePath}  sha256=${digest}  ${bytes.length} bytes  ${records.length - 1} supported events match Oxc ${manifest.version}`);
  } catch (cause) {
    throw new Error(`Project replay failed for ${sourcePath}`, { cause });
  }
}
