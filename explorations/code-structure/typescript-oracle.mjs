import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [packageDirectory] = process.argv.slice(2);
assert.ok(packageDirectory, "Pass the installed oxc-parser package directory");
const manifest = JSON.parse(
  readFileSync(resolve(packageDirectory, "package.json"), "utf8"),
);
assert.equal(manifest.name, "oxc-parser");
assert.equal(manifest.version, "0.95.0");
const { parseSync } = await import(
  pathToFileURL(resolve(packageDirectory, manifest.main)).href
);

const source = readFileSync(new URL("./fixtures/oracle.tsx", import.meta.url), "utf8");
const { comments, errors, program } = parseSync("oracle.tsx", source);
assert.deepEqual(errors, []);
assert.ok(parseSync("oracle.ts", source).errors.length > 0);
assert.deepEqual(comments.map((comment) => comment.type), ["Line"]);

const declarations = program.body.slice(0, 3).map((item) => item.declaration);
assert.deepEqual(declarations.map((node) => node.type), [
  "TSDeclareFunction",
  "TSDeclareFunction",
  "FunctionDeclaration",
]);

const bytes = Buffer.from(source);
const name = "𐐀name";
const prefix = "export function ";
let nextDeclaration = 0;
for (const { id } of declarations) {
  assert.equal(id.name, name);
  assert.equal(source.slice(id.start, id.end), name);
  assert.equal(id.end - id.start, 6);

  const declaration = bytes.indexOf(prefix + name, nextDeclaration);
  assert.ok(declaration >= 0);
  const start = Buffer.byteLength(source.slice(0, id.start));
  const end = Buffer.byteLength(source.slice(0, id.end));
  assert.equal(start, declaration + Buffer.byteLength(prefix));
  assert.equal(end - start, 8);
  assert.equal(bytes.subarray(start, end).toString(), name);
  nextDeclaration = end;
}

const initializers = new Map(
  program.body
    .filter((node) => node.declaration?.type === "VariableDeclaration")
    .map(({ declaration: { declarations: [{ id, init }] } }) => [id.name, init]),
);
const arrow = initializers.get("identity");
assert.equal(arrow.type, "ArrowFunctionExpression");
assert.equal(arrow.typeParameters.params[0].name.name, "T");
assert.equal(initializers.get("less").operator, "<");
assert.equal(initializers.get("quotient").operator, "/");

const markup = initializers.get("markup");
assert.equal(markup.type, "JSXElement");
assert.equal(markup.children[0].type, "JSXText");
assert.equal(markup.children[0].value, "/* JSX text */");

const controlBlock = program.body.findIndex((node) => node.type === "IfStatement");
assert.ok(controlBlock >= 0);
assert.equal(program.body[controlBlock + 1].expression.callee.object.regex.pattern, "\\{");

const outer = initializers.get("template");
assert.equal(outer.type, "TemplateLiteral");
const inner = outer.expressions[0];
assert.equal(inner.type, "TemplateLiteral");
assert.equal(inner.quasis[0].value.raw, "inner /* template text */ ");
assert.equal(inner.expressions[0].callee.object.regex.pattern, "[{}]");

console.log(`oxc-parser ${manifest.version} agrees with the TypeScript oracle fixture.`);
