// Native reference for template boundaries and competing lexical goals.
// Usage: node test_javascript_template_facts.mjs EXISTING_OXC_PACKAGE [--print [FIXTURE]]
// No source is executed and no dependencies are installed or built.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [packageDirectory, mode, printFixture] = process.argv.slice(2);
assert.ok(packageDirectory && (mode === undefined || mode === "--print"));
const manifest = JSON.parse(readFileSync(resolve(packageDirectory, "package.json"), "utf8"));
assert.equal(manifest.name, "oxc-parser");
assert.equal(manifest.version, "0.95.0");
const { parseSync } = await import(pathToFileURL(resolve(packageDirectory, manifest.main)).href);
const directory = new URL("../../crates/fdu-core/tests/fixtures/", import.meta.url);
const extensions = ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];
const fixtures = [
  {
    filename: "javascript-template-rejected.js",
    extensions,
    counts: { template_start: 2, replacement_start: 2, comment: 1 },
  },
  {
    filename: "javascript-template-root-goals.js",
    extensions,
    counts: { template_start: 4, regex: 2, division: 4, string: 1 },
  },
  {
    filename: "javascript-template-root-jsx.jsx",
    // These suffixes select JSX in Oxc without a language override.
    extensions: ["jsx", "tsx"],
    counts: { template_start: 3, jsx_text: 1 },
  },
];

function native(filename, text) {
  // Normalize AST coordinates without overriding the filename's source grammar.
  const { program, comments, errors } = parseSync(filename, text, { astType: "ts" });
  assert.deepEqual(errors, [], filename);
  const byte = (offset) => Buffer.byteLength(text.slice(0, offset));
  const rows = [];
  const add = (kind, start, end) => rows.push([kind, byte(start), byte(end)]);
  function visit(node) {
    if (!node || typeof node !== "object") return;
    if (node.type === "TemplateLiteral") {
      assert.equal(text[node.start], "`");
      assert.equal(text[node.end - 1], "`");
      add("template_start", node.start, node.start + 1);
      add("template_end", node.end - 1, node.end);
      node.quasis.forEach((quasi, index) => {
        const start = quasi.start + 1;
        const end = quasi.end - (quasi.tail ? 1 : 2);
        assert.equal(text.slice(start, end).replace(/\r\n?/gu, "\n"), quasi.value.raw);
        add("template_raw", start, end);
        if (!quasi.tail) {
          const close = node.quasis[index + 1].start;
          assert.equal(text.slice(quasi.end - 2, quasi.end), "${");
          assert.equal(text[close], "}");
          add("replacement_start", quasi.end - 2, quasi.end);
          add("replacement_end", close, close + 1);
        }
      });
    } else if (node.type === "Literal" && node.regex) {
      add("regex", node.start, node.end);
    } else if (node.type === "Literal" && typeof node.value === "string") {
      add("string", node.start, node.end);
    } else if (node.type === "JSXText") {
      add("jsx_text", node.start, node.end);
    } else if (node.type === "BinaryExpression" && node.operator === "/") {
      const gap = text.slice(node.left.end, node.right.start);
      assert.match(gap, /^\s*\/\s*$/u);
      const start = node.left.end + gap.indexOf("/");
      add("division", start, start + 1);
    }
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) value.forEach(visit);
      else if (value && typeof value === "object") visit(value);
    }
  }
  visit(program);
  for (const comment of comments) add("comment", comment.start, comment.end);
  return rows.sort((left, right) => left[1] - right[1] || left[2] - right[2] || left[0].localeCompare(right[0]));
}

if (mode === "--print") {
  const filename = printFixture ?? fixtures[0].filename;
  assert.ok(fixtures.some((fixture) => fixture.filename === filename), filename);
  const source = readFileSync(new URL(filename, directory), "utf8");
  process.stdout.write(native(filename, source).map((row) => row.join("\t") + "\n").join(""));
} else {
  for (const { filename, extensions, counts } of fixtures) {
    const source = readFileSync(new URL(filename, directory));
    const snapshot = new URL(filename.replace(/\.[^.]+$/u, ".tsv"), directory);
    const expected = readFileSync(snapshot, "utf8").trimEnd().split("\n").map((line) => {
      const [kind, start, end] = line.split("\t");
      return [kind, Number(start), Number(end)];
    });
    for (const [kind, count] of Object.entries(counts)) {
      assert.equal(expected.filter(([actual]) => actual === kind).length, count, filename);
    }
    for (const ending of [Buffer.from("\n"), Buffer.from("\r\n"), Buffer.from("\r")]) {
      for (const marker of [Buffer.alloc(0), Buffer.from([0xef, 0xbb, 0xbf])]) {
        const bytes = [...marker];
        const offsets = [bytes.length];
        for (const byte of source) {
          bytes.push(...(byte === 10 ? ending : [byte]));
          offsets.push(bytes.length);
        }
        const wanted = expected.map(([kind, start, end]) => [kind, offsets[start], offsets[end]]);
        const text = Buffer.from(bytes).toString("utf8");
        for (const extension of extensions) {
          assert.deepEqual(native(`fixture.${extension}`, text), wanted, filename);
        }
      }
    }
    console.log(`Oxc ${manifest.version}, ${filename}: ${expected.length} facts agree across ${extensions.length} extensions, 3 line endings and BOM/no BOM.`);
  }
}
