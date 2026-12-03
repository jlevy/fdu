// Optional evidence tier; uses an existing pinned parser and installs nothing.
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { resolve } = require("node:path");
const { pathToFileURL } = require("node:url");
(async () => {
  const [directory, fixtures, selfTest] = process.argv.slice(2);
  const manifest = JSON.parse(readFileSync(resolve(directory, "package.json"), "utf8"));
  assert.equal(manifest.name, "oxc-parser");
  assert.equal(manifest.version, "0.95.0");
  const { parseSync } = await import(pathToFileURL(resolve(directory, manifest.main)).href);
  const sourcePath = resolve(fixtures, "typescript.ts");
  const source = readFileSync(sourcePath, "utf8");
  const { errors, program } = parseSync(sourcePath, source);
  assert.deepEqual(errors, []);
  const declarations = program.body.map((node) => node.declaration);
  assert.deepEqual(declarations.slice(0, 3).map((node) => node.type),
    ["TSDeclareFunction", "TSDeclareFunction", "FunctionDeclaration"]);
  const expected = JSON.parse(readFileSync(resolve(fixtures, "typescript.expected.json"), "utf8"));
  const [outer, inner, arrow, count] = expected.entities;
  assert.equal(outer.overloads, 2);
  assert.ok(declarations.slice(0, 3).every((node) => node.id.name === outer.name));
  const identifier = declarations[0].id;
  const [line, column] = outer.name_at;
  const prefix = source.split("\n").slice(0, line - 1).join("\n");
  const byteStart = Buffer.byteLength(prefix) + (line > 1 ? 1 : 0) + column;
  assert.equal(Buffer.byteLength(source.slice(0, identifier.start)), byteStart);
  assert.equal(Buffer.byteLength(source.slice(identifier.start, identifier.end)), 8);
  assert.equal(identifier.end - identifier.start, 6);
  const body = declarations[2].body.body;
  assert.equal(body[0].type, "FunctionDeclaration");
  assert.equal(body[0].id.name, inner.name);
  assert.equal(body[1].declarations[0].init.type, "ArrowFunctionExpression");
  assert.equal(declarations[3].declarations[0].id.name, arrow.name);
  assert.equal(declarations[3].declarations[0].init.type, "ArrowFunctionExpression");
  assert.equal(declarations[4].declarations[0].id.name, count.name);
  assert.equal(declarations[4].declarations[0].init.type, "Literal");
  console.log("oxc-parser 0.95.0: syntax, overloads, selected AST forms and UTF-8 name position agree.");

  // This projection covers only the forms in the two lexical fixtures.
  function verifyLexical(filename, snapshot) {
    const text = readFileSync(resolve(fixtures, filename), "utf8");
    const { errors, program, comments } = parseSync(filename, text);
    assert.deepEqual(errors, []);
    const byte = (offset) => Buffer.byteLength(text.slice(0, offset));
    const position = (offset) => {
      const prefix = text.slice(0, offset);
      return [prefix.split("\n").length, Buffer.byteLength(prefix.slice(prefix.lastIndexOf("\n") + 1))];
    };
    const rows = [];
    const masks = comments.map((node) => ["comment", node.start, node.end]);
    function walk(node, parent = null, wrapper = null) {
      if (!node || typeof node !== "object") return;
      if (Array.isArray(node)) {
        node.forEach((item) => walk(item, parent));
        return;
      }
      let entity = null;
      if (node.type === "ExportNamedDeclaration") {
        walk(node.declaration, parent, node);
        return;
      }
      if (["FunctionDeclaration", "ClassDeclaration"].includes(node.type)) {
        entity = [node.type === "ClassDeclaration" ? "class" : "function", node.id];
      } else if (["MethodDefinition", "TSAbstractMethodDefinition"].includes(node.type)) {
        entity = ["method", node.key];
      } else if (node.type === "VariableDeclaration" && parent === null) {
        assert.equal(node.declarations.length, 1);
        const declaration = node.declarations[0];
        entity = [declaration.init.type === "ArrowFunctionExpression" ? "function" : "variable", declaration.id];
      }
      if (entity) {
        const [kind, name] = entity;
        rows.push({
          kind,
          name: name.name,
          parent,
          span: [byte((wrapper ?? node).start), byte(node.end)],
          name_at: position(name.start),
        });
        parent = name.name;
      }
      if (node.type === "Literal") {
        if (node.regex) masks.push(["regex", node.start, node.end]);
        else if (typeof node.value === "string") masks.push(["string", node.start, node.end]);
      } else if (node.type === "TemplateElement") masks.push(["template_text", node.start, node.end]);
      else if (node.type === "JSXText") masks.push(["jsx_text", node.start, node.end]);
      else if (node.type === "JSXAttribute" && node.value?.type === "Literal") {
        masks.push(["jsx_attribute", node.value.start, node.value.end]);
      }
      Object.values(node).forEach((child) => {
        if (child && typeof child === "object") walk(child, parent);
      });
    }
    walk(program);
    const byId = new Map(snapshot.entities.map((entity) => [entity.id, entity]));
    const wanted = snapshot.entities.map(({ kind, name, parent, span, name_at }) => ({
      kind, name, parent: parent === null ? null : byId.get(parent).name, span, name_at,
    }));
    assert.deepEqual(rows, wanted);
    for (const excluded of snapshot.exclusions) {
      const prefix = text.split("\n").slice(0, excluded.at[0] - 1).join("\n");
      const start = Buffer.byteLength(prefix) + (excluded.at[0] > 1 ? 1 : 0) + excluded.at[1];
      assert.ok(masks.some(([context, begin, end]) => context === excluded.lexical_context &&
        byte(begin) <= start && start + Buffer.byteLength(excluded.text) <= byte(end)), excluded.text);
    }
    if (filename === "javascript.js") {
      const body = program.body[0].declaration.body.body;
      assert.equal(body[1].declarations[0].init.operator, "/");
      assert.equal(body[1].declarations[0].init.left.operator, "/");
      assert.equal(body[3].declarations[0].init.expressions[0].type, "TemplateLiteral");
      assert.equal(body.at(-2).type, "ReturnStatement");
      assert.equal(body.at(-2).argument, null);
      assert.equal(body.at(-1).type, "ExpressionStatement");
    } else {
      assert.equal(program.body[0].declaration.declarations[0].init.type, "ArrowFunctionExpression");
      assert.equal(program.body[1].declaration.declarations[0].init.operator, "<");
      assert.equal(program.body[2].declaration.declarations[0].init.type, "TSSatisfiesExpression");
      assert.equal(program.body[3].declaration.abstract, true);
    }
  }
  for (const filename of ["javascript.js", "typescript-hazards.tsx"]) {
    const path = resolve(fixtures, filename.replace(/\.[^.]+$/, ".expected.json"));
    const snapshot = JSON.parse(readFileSync(path, "utf8"));
    verifyLexical(filename, snapshot);
    if (selfTest === "true" && filename === "javascript.js") {
      const damaged = structuredClone(snapshot);
      damaged.entities[0].name = "FakeJsRegex";
      assert.throws(() => verifyLexical(filename, damaged), assert.AssertionError);
      damaged.entities[0].name = snapshot.entities[0].name;
      damaged.exclusions[0].lexical_context = "string";
      assert.throws(() => verifyLexical(filename, damaged), assert.AssertionError);
      console.log("2 Oxc negative probes rejected: fake entity, wrong lexical context.");
    }
    console.log(`${filename}: Oxc syntax, entity kinds/spans/parents, masks and selected hazard forms agree.`);
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
