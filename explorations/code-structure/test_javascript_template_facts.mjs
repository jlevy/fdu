// Native reference for the shared classifier's rejected template case.
// Usage: node test_javascript_template_facts.mjs EXISTING_OXC_PACKAGE [--print]
// No source is executed and no dependencies are installed or built.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [packageDirectory, mode] = process.argv.slice(2);
assert.ok(packageDirectory && (mode === undefined || mode === "--print"));
const manifest = JSON.parse(readFileSync(resolve(packageDirectory, "package.json"), "utf8"));
assert.equal(manifest.name, "oxc-parser");
assert.equal(manifest.version, "0.95.0");
const { parseSync } = await import(pathToFileURL(resolve(packageDirectory, manifest.main)).href);
const fixture = new URL("../../crates/fdu-core/tests/fixtures/javascript-template-rejected.js", import.meta.url);
const source = readFileSync(fixture);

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
  process.stdout.write(native("fixture.js", source.toString("utf8")).map((row) => row.join("\t") + "\n").join(""));
} else {
  const expected = readFileSync(new URL("javascript-template-rejected.tsv", fixture), "utf8")
    .trimEnd().split("\n").map((line) => {
      const [kind, start, end] = line.split("\t");
      return [kind, Number(start), Number(end)];
    });
  assert.equal(expected.filter(([kind]) => kind === "template_start").length, 2);
  assert.equal(expected.filter(([kind]) => kind === "replacement_start").length, 2);
  assert.equal(expected.filter(([kind]) => kind === "comment").length, 1);
  for (const ending of [Buffer.from("\n"), Buffer.from("\r\n"), Buffer.from("\r")]) {
    for (const marker of [Buffer.alloc(0), Buffer.from([0xef, 0xbb, 0xbf])]) {
      const bytes = [...marker];
      const offsets = [bytes.length];
      for (const byte of source) {
        bytes.push(...(byte === 10 ? ending : [byte]));
        offsets.push(bytes.length);
      }
      const wanted = expected.map(([kind, start, end]) => [kind, offsets[start], offsets[end]]);
      for (const extension of ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"]) {
        assert.deepEqual(native(`fixture.${extension}`, Buffer.from(bytes).toString("utf8")), wanted);
      }
    }
  }
  console.log(`Oxc ${manifest.version}: ${expected.length} template/comment facts agree across 8 extensions, 3 line endings and BOM/no BOM.`);
}
