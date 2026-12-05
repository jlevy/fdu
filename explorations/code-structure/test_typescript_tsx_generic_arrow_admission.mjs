import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { loadTypeScript, projectEntities } from "./collect_typescript_declaration_oracle.mjs";
import { projectTypeScriptClassExpressionMembers } from "./collect_typescript_class_expression_members_oracle.mjs";
import { classifyNativeRun } from "./compare_javascript_class_expression_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR), candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");
assert.ok(candidate, "TSX arrow admission controls require the native candidate");
const prefix = "\ufeff// café 🦀\r\n";
const suffix = "\r\nfunction after(){} const Tail=class{field=class Nested{leaf(){}};tail(){}};";
function native(mode, filename, raw) {
  const result = spawnSync(candidate, [mode, "--stdin", filename], { input: raw, encoding: "utf8", timeout: 5000, maxBuffer: 1024 * 1024 });
  assert.equal(result.error, undefined); assert.equal(result.signal, null);
  assert.ok([0, 2].includes(result.status), JSON.stringify(result));
  if (result.status === 2) { assert.equal(result.stdout, ""); assert.ok(result.stderr.trim()); }
  return result;
}
function check(body, extension, accepted) {
  const source = prefix + body + suffix, raw = Buffer.from(source), filename = `fixture.${extension}`;
  const reference = projectEntities(ts, filename, raw);
  assert.equal(reference.status, accepted ? "accepted" : "native_rejected", JSON.stringify({ source, reference }));
  const entities = native("--swc-compiler-profile-entities", filename, raw);
  const members = native("--typescript-class-expression-members", filename, raw);
  assert.equal(entities.status, accepted ? 0 : 2, JSON.stringify({ source, entities }));
  assert.equal(members.status, accepted ? 0 : 2, JSON.stringify({ source, members }));
  if (accepted) {
    assert.deepEqual(JSON.parse(entities.stdout).entities, reference.entities, source);
    const expressions = projectTypeScriptClassExpressionMembers(ts, filename, raw,
      { selector: extension === "tsx" ? "tsx" : "plain" });
    assert.equal(expressions.status, "projected");
    assert.deepEqual(classifyNativeRun(members), expressions, source);
    assert.ok(expressions.census.members > 0);
  }
}

test("bare TSX generic arrows stay refused inside admitted empty declarations", () => {
  for (const parameters of ["T", "T/*,*/", "T//,\r\n", "const T", String.raw`\u0054`]) {
    for (const body of [
      `const value=<${parameters}>(x:T)=>class Inner{m(){}};`,
      `const value=async <${parameters}>(x:T)=>class Inner{m(){}};`,
      `function f<>(){return <${parameters}>(x:T)=>class Inner{m(){}}}`,
      `const value=class{field=(<${parameters}>(x:T)=>class Inner{m(){}});tail(){}};`,
    ]) check(body, "tsx", false);
  }
});

test("actual commas, constraints, defaults and multiple parameters preserve full records", () => {
  for (const parameters of ["T,", "T/*,*/,/*,*/", "T//,\r\n,", "T,/* > , */", "T\u00a0,\u2028",
    "T extends object", "T extends <U>()=>U", "T=unknown", "T=[A,B]", "T,U",
    "const T,", "const T extends object", "const T=unknown", "const T,U"]) {
    for (const extension of ["ts", "tsx", "mts", "cts"]) for (const body of [
      `const value=async <${parameters}>(x)=>class Inner{m(){}};`,
      `function f<>(){return <${parameters}>(x)=>class Inner{m(){}}}`,
    ]) check(body, extension, true);
  }
  for (const extension of ["ts", "mts", "cts"]) for (const parameters of ["T", "T/*,*/", "const T", "out T"]) {
    check(`const value=<${parameters}>(x)=>class Inner{m(){}};`, extension, true);
  }
});

test("only the first parameter controls TSX variance-modifier disambiguation", () => {
  for (const parameters of ["out T", "out T,", "out T=unknown", "out T extends object", "out T,U", "const out T,"]) {
    check(`function f<>(){return <${parameters}>(x)=>class Inner{m(){}}}`, "tsx", false);
    check(`const value=<${parameters}>(x)=>class Inner{m(){}};`, "ts", true);
  }
  for (const parameters of ["T,out U", "T,in U", "out,", "const out,"]) {
    check(`function f<>(){return <${parameters}>(x)=>class Inner{m(){}}}`, "tsx", true);
  }
});

test("accepted JSX and nested arrows retain complete records and unrelated errors still refuse", () => {
  for (const expression of [
    "<T>(x) =&gt; {class Inner{m(){}}}</T>", "<T extends={class Inner{m(){}}}></T>",
    "<T default={class Inner{m(){}}}/>", "<>{class Inner{m(){}}}</>",
    "<T<U> value={class Inner{m(){}}}/>", "<T>{/* , */}{class Inner{m(){}}}</T>",
    "<T,>(x)=><U,>(y)=>class Inner{m(){}}",
  ]) check(`const value=${expression};`, "tsx", true);
  for (const body of [
    "const value=<T,>(x)=><U>(y)=>class Inner{m(){}};",
    "function f<>(){return <T,>(x)=>class Inner{m(){}}} const broken=;",
    "const value=<T extends>(x)=>class Inner{m(){}};",
  ]) check(body, "tsx", false);
});
