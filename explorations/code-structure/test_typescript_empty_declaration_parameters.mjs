import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { loadTypeScript, projectEntities } from "./collect_typescript_declaration_oracle.mjs";
import { projectTypeScriptClassExpressionMembers } from "./collect_typescript_class_expression_members_oracle.mjs";
import { classifyNativeRun } from "./compare_javascript_class_expression_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR), candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");
assert.ok(candidate, "Empty declaration parameter controls require the native candidate");
const prefix = "\ufeff// café 🦀\r\n";
const suffix = "\r\nfunction after(){} const Tail=class{field=class Nested{leaf(){}};tail(){}};";

function native(mode, filename, raw) {
  const result = spawnSync(candidate, [mode, "--stdin", filename], { input: raw, encoding: "utf8", timeout: 5000, maxBuffer: 1024 * 1024 });
  assert.equal(result.error, undefined); assert.equal(result.signal, null);
  assert.ok([0, 2].includes(result.status), JSON.stringify(result));
  if (result.status === 2) { assert.equal(result.stdout, ""); assert.ok(result.stderr.trim()); }
  return result;
}

function exact(source, filename) {
  const raw = Buffer.from(source), reference = projectEntities(ts, filename, raw);
  assert.equal(reference.status, "accepted", JSON.stringify({ source, reference }));
  const entities = native("--swc-compiler-profile-entities", filename, raw);
  assert.equal(entities.status, 0, JSON.stringify({ source, stderr: entities.stderr }));
  assert.deepEqual(JSON.parse(entities.stdout).entities, reference.entities, source);
  const expressions = projectTypeScriptClassExpressionMembers(ts, filename, raw,
    { selector: filename.endsWith(".tsx") ? "tsx" : "plain" });
  assert.equal(expressions.status, "projected");
  assert.deepEqual(classifyNativeRun(native("--typescript-class-expression-members", filename, raw)), expressions, source);
  assert.ok(expressions.census.members > 0);
}

test("empty declaration parameters preserve complete entity and class-expression records", () => {
  const declarations = [
    "function declared<P>(){return class Body{method(){}}}",
    "const value=function Named<P>(){return class Body{method(){}}};",
    "const value=async function*<P>(){return class Body{method(){}}};",
    "class Declared<P>{method<P>(){return class Body{method(){}}}}",
    "const value=class Inner<P>{constructor<P>(){} get value<P>(){return class Body{method(){}}} set value<P>(x){}};",
    "const value=class{static method<P>(){} #private<P>(){} ['computed']<P>(){return class Body{method(){}}}};",
    "const value={method<P>(){},async method2<P>(){},*method3<P>(){return class Body{method(){}}}};",
    "interface Face<P>{method<P>():void;<P>():void;new<P>():Face;get value<P>():number;}",
    "type Alias<P>={method<P>():void;<P>():void;new<P>():object};",
    "type Fn=<P>()=>void; type Ctor=abstract new<P>()=>object;",
    "declare function declared<P>():void; declare class Declared<P>{method<P>():void;}",
    "abstract class Declared<P>{abstract method<P>():void;}",
  ];
  for (const extension of ["ts", "tsx", "mts", "cts"]) for (const declaration of declarations) {
    for (const parameters of ["", "/* gap 🦀 */", " // gap\r\n", "T", "T,"]) {
      exact(prefix + declaration.replaceAll("<P>", `<${parameters}>`) + suffix, `fixture.${extension}`);
    }
  }
});

test("declaration closers and mixed parameter/argument witnesses retain full records", () => {
  for (const extension of ["ts", "tsx", "mts", "cts"]) for (const body of [
    "type Alias<>=number;",
    "type Alias< /* gap */ >={call<>():void}; type Fn=Box<<>()=>void>;",
    "function declared<>(){return make<>(class Inner<>{method<>(){}})}",
    "const arrow=<T,>(arg:T)=>class Body{method(){}};",
    "const arrow=<T extends object>(arg:T)=>class Body{method(){}};",
  ]) exact(prefix + body + suffix, `fixture.${extension}`);
});

test("TSX adjacent line comments stay refused while separated comments preserve records", () => {
  for (const declaration of [
    "function declared<P>(){}", "type Alias<P>=number;",
    "const Carrier=class Inner<P>{method<P>(){}};",
    "interface Face<P>{<P>():void;new<P>():Face;}",
  ]) for (const gap of ["// gap\n", "// gap\r\n", "// gap\u2028", "// gap\u2029"]) {
    const source = prefix + declaration.replaceAll("<P>", `<${gap}>`) + suffix, raw = Buffer.from(source);
    assert.equal(projectEntities(ts, "fixture.tsx", raw).status, "native_rejected", source);
    for (const mode of ["--swc-compiler-profile-entities", "--typescript-class-expression-members"]) {
      assert.equal(native(mode, "fixture.tsx", raw).status, 2, source);
    }
    exact(source, "fixture.ts");
    exact(prefix + declaration.replaceAll("<P>", `< ${gap}>`) + suffix, "fixture.tsx");
  }
});

test("empty declaration witnesses do not admit unrelated errors or discarded bodies", () => {
  for (const extension of ["ts", "tsx"]) for (const body of [
    "function declared<>(){} const broken=;",
    "function declared<,>(){}", "type Alias<>>>=number;",
    "function declared<>(){} const arrow=<>()=>class Lost{};",
    String.raw`function declared<>(){} class Lost{constr\u0075ctor(){}}`,
    "declare function declared<>(){const Lost=class{method(){}}}",
    ...(extension === "tsx" ? ["function declared<>(){} const view=<X>></X>;"] : []),
  ]) {
    const source = prefix + body + suffix, raw = Buffer.from(source);
    const reference = projectEntities(ts, `fixture.${extension}`, raw);
    // Ambient implementation bodies pass this compiler's syntactic profile but
    // SWC discards them; their independent diagnostic must still block admission.
    assert.equal(reference.status, body.startsWith("declare ") ? "accepted" : "native_rejected", source);
    for (const mode of ["--swc-compiler-profile-entities", "--typescript-class-expression-members"]) {
      assert.equal(native(mode, `fixture.${extension}`, raw).status, 2, source);
    }
  }
});
