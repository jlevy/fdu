import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectOxcAliasReferences, projectTypeScriptAliasReferences } from "./compare_typescript_alias_references.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const filename = "aliases.tsx";

test("alias RHS references preserve lexical ownership, name parts, and generic envelopes in original bytes", () => {
  const source = String.raw`// 🦀 Non-ASCII prefix, escaped qualifier and CRLF are all intentional.
namespace Space {
  type Main<T extends Constraint = Default> = Names /* dot */ . Deep.\u0054arget< /* item */ TupleInput<T>, Pair<Key, Value> /* , */ >
    | typeof runtime<QueryArg> | import("module").Export<ImportArg,> | typeof import("module").run<QueryImportArg>
    | T | number;
  interface Ignored { x: Other; }
  type Conditional<A> = A extends infer Inferred ? Inferred : { [Key in keyof A]: Key };
}
function local() { type Local<X> = LocalTarget<X>; }
const view = <div />;
type Zero = string;
`.replace(/\n/gu, "\r\n");
  const raw = Buffer.from(source);
  const locate = (text, from) => {
    const start = raw.indexOf(text, from);
    assert.ok(start >= 0, `Missing fixture spelling ${text}`);
    return { start, end: start + Buffer.byteLength(text), text };
  };
  const qualification = String.raw`Names /* dot */ . Deep.\u0054arget`;
  const complete = "< /* item */ TupleInput<T>, Pair<Key, Value> /* , */ >";
  const expected = [];
  let owner;
  let cursor;
  const use = (name, { parts = [name], envelope, arguments: items = [], after } = {}) => {
    if (after) cursor = locate(after, cursor).end;
    const label = locate(name, cursor);
    let next = label.start;
    const names = parts.map((part) => {
      const segment = locate(part, next);
      next = segment.end;
      return segment;
    });
    const full = envelope ? locate(envelope, label.end) : null;
    next = full?.start;
    const args = envelope ? items.map((item) => {
      const argument = locate(item, next);
      next = argument.end;
      return argument;
    }) : [];
    expected.push({
      start: label.start, end: full?.end ?? label.end, owner,
      name: { ...label, parts: names }, arguments: full ? { ...full, items: args } : null,
    });
    cursor = label.end;
  };
  const fromAlias = (prefix, name) => {
    owner = locate(`type ${name}`, 0).start + Buffer.byteLength("type ");
    cursor = locate(prefix, owner).end;
  };
  fromAlias("> = ", "Main");
  use(qualification, { parts: ["Names", "Deep", String.raw`\u0054arget`], envelope: complete, arguments: ["TupleInput<T>", "Pair<Key, Value>"] });
  use("TupleInput", { envelope: "<T>", arguments: ["T"] });
  use("T");
  use("Pair", { envelope: "<Key, Value>", arguments: ["Key", "Value"] });
  use("Key");
  use("Value");
  use("QueryArg");
  use("ImportArg");
  use("QueryImportArg");
  use("T", { after: "| " });
  fromAlias("> = ", "Conditional");
  use("A");
  use("Inferred", { after: "? " });
  use("A", { after: "keyof " });
  use("Key", { after: "]: " });
  fromAlias("> = ", "Local");
  use("LocalTarget", { envelope: "<X>", arguments: ["X"] });
  use("X");

  const result = {
    status: "accepted", diagnostics: [], aliases: 4, references: expected,
    excluded: { typeQuery: 1, importType: 1, typeofImportType: 1 },
  };
  assert.deepEqual(projectTypeScriptAliasReferences(ts, filename, raw), result);
  assert.deepEqual(projectOxcAliasReferences(oxc, filename, raw), result);
});

test("invalid alias syntax refuses earlier valid facts and rejects unsupported bytes and dialects", () => {
  const prefix = "// @ts-nocheck\nexport type Valid = Stable<Known>;\n";
  const cases = [
    "type Broken = ;",
    "type Broken = Base<>;",
    "type Broken = Base<Leaf,>;",
    "type Broken = Base<Inner<Leaf,>>;",
    "type Broken = typeof target<Leaf,>;",
    "type Broken = import(Target).Export<Leaf>;",
    "type Broken = typeof import(`module`).Export<Leaf>;",
    "type Broken = import('module').Export<>;",
  ].map((suffix) => [filename, Buffer.from(prefix + suffix)]);
  cases.push([filename, Buffer.from([0xff])], ["aliases.js", Buffer.from(prefix)]);
  for (const [label, raw] of cases) {
    for (const result of [projectTypeScriptAliasReferences(ts, label, raw), projectOxcAliasReferences(oxc, label, raw)]) {
      assert.equal(result.status, "native_rejected", raw.toString());
      assert.ok(result.diagnostics.length, raw.toString());
      assert.deepEqual(result.references, [], raw.toString());
      assert.equal(result.aliases, 0, raw.toString());
    }
  }
});

test("the same alias spelling in different scopes retains distinct owner anchors", () => {
  const source = "type Local = First;\nfunction f() { type Local = Second; }\nnamespace N { export type Local = Third; }\n";
  const raw = Buffer.from(source);
  let previous = 0;
  const expected = ["First", "Second", "Third"].map((text) => {
    const owner = raw.indexOf("Local", previous);
    const start = raw.indexOf(text, owner);
    const end = start + Buffer.byteLength(text);
    previous = end;
    return { start, end, owner, name: { start, end, text, parts: [{ start, end, text }] }, arguments: null };
  });
  for (const label of ["aliases.ts", "aliases.mts", "aliases.cts"]) {
    const result = { status: "accepted", diagnostics: [], aliases: 3, references: expected, excluded: { typeQuery: 0, importType: 0, typeofImportType: 0 } };
    assert.deepEqual(projectTypeScriptAliasReferences(ts, label, raw), result);
    assert.deepEqual(projectOxcAliasReferences(oxc, label, raw), result);
  }
});
