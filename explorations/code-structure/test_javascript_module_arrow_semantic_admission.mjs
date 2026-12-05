import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { Script } from "node:vm";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { admitOxcJavaScript, classifyNativeRun, compareSource as compareArrows } from "./compare_javascript_module_arrows.mjs";
import { compareSource as compareClasses } from "./compare_javascript_class_expressions.mjs";
import { compareSource as compareFunctions } from "./compare_javascript_function_expressions.mjs";

assert.equal(process.version, "v24.18.0");
const typescript = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;

const sentinel = "const goodArrow = () => 1, GoodClass = class {}, goodFunction = function() {}; ";
const projections = [
  ["--module-arrows", compareArrows, "arrows", (record) => record.name, "goodArrow"],
  ["--class-expressions", compareClasses, "expressions", (record) => record.binding?.name, "GoodClass"],
  ["--function-expressions", compareFunctions, "expressions", (record) => record.binding?.name, "goodFunction"],
];

// Class static blocks define both the lexical context and the disputed roles.
const staticBlock = (body) => `class C { static { ${body} } }`;
const legacyCases = [
  ["let await;", false], ["let yield;", false], ["var await=1;", false],
  ["const await=1;", false], ["function await() {}", false], ["class await {}", false],
  ["await;", false], ["yield;", false], ["obj.await;", true], ["({await:1});", true],
  ["({await});", false], ["await: while (false) {break await;}", false],
  ["let {await:x}=obj;", true], ["let {await}=obj;", false], ["let {x:await}=obj;", false],
  ["let [await]=items;", false], ["try {} catch (await) {}", false], ["for (let await of list) {}", false],
  ["function nested(){ let await; return await; }", false, true],
  ["const nested=()=>{let await; return await;};", false, true],
  ["const nested=async()=>{let await;};", false], ["class Inner { await() {} }", true],
  ["o[await];", false], ["o.await;", true], ["class Inner { [await](){}}", false],
  ["({[await]:1});", false], [String.raw`let \u0061wait=1;`, false], [String.raw`obj.\u0061wait;`, true],
];

// Bindings, references, labels and property identifiers have different rules.
// Class code is strict in both dialects, even when the surrounding script is not.
const strictRoleCases = ["yield", "let", "static", "implements", "interface", "package"].flatMap((word) => [
  [staticBlock(`const ${word} = 1;`), false],
  [staticBlock(`void ${word};`), false],
  [staticBlock(`${word}: while (false) { break ${word}; }`), false],
  [staticBlock(`obj.${word}; ({ ${word}: 1 });`), true],
  [staticBlock(`let { ${word}: alias } = obj;`), true],
  [staticBlock(`let { key: ${word} } = obj;`), false],
]);
const nestedOwnerCases = [
  ["const f = function await() {};", false, true],
  ["const f = function* await() {};", false, true],
  ["function f(await) { return await; }", false, true],
  ["const f = () => { let await; return await; };", false, true],
  ["class D { method(await) { return await; } field = await; }", false, true],
  ["const f = (await) => await;", false],
  ["const f = class await {};", false],
  ["class D { [await]() {} }", false],
  ["const f = () => ({ await: 1 });", true],
  ["function* f() { yield 1; }", true],
  ["async function f() { await 1; }", true],
  ["const f = () => { yield; };", false],
  ["class D { field = () => { let await; }; }", false, true],
  ["class D { [(() => { let await; })()]() {} }", false, true],
  ["const f = function*() { let await; };", false, true],
  ["const f = async function() { let await; };", false],
].map(([body, ...outcomes]) => [staticBlock(body), ...outcomes]);
const strictDirectiveCases = ["eval", "arguments"].flatMap((word) => [
  [`function f() { let ${word}; }`, false, true],
  [`function f() { "use strict"; let ${word}; }`, false],
  [String.raw`function f() { "use\x20strict"; let ${word}; }`, false, true],
  [`function f() { "use strict"; return ${word}; }`, true],
  [staticBlock(`try {} catch (${word}) {}`), false],
  [staticBlock(`obj.${word};`), true],
]);
const expandedCases = [...strictRoleCases, ...nestedOwnerCases, ...strictDirectiveCases];

function checkNode(source, filename) {
  if (filename.endsWith(".cjs")) {
    // Script rather than the Node CommonJS wrapper. No source is evaluated.
    try {
      new Script(source, { filename });
      return true;
    } catch (error) {
      if (error instanceof SyntaxError) return false;
      throw error;
    }
  }
  const syntax = spawnSync(process.execPath, ["--check", "--input-type=module"], { input: source });
  assert.ifError(syntax.error);
  assert.ok(syntax.status === 0 || syntax.status === 1, String(syntax.stderr));
  if (syntax.status === 1) assert.match(String(syntax.stderr), /SyntaxError:/);
  return syntax.status === 0;
}

function checkProjections(filename, source, expected) {
  const raw = Buffer.from(source);
  const admitted = admitOxcJavaScript(oxc, filename, raw);
  assert.equal(admitted.status, expected ? "admitted" : "source_refused", `Oxc ${filename}: ${source}`);
  for (const [flag, compare, key, nameOf, wanted] of projections) {
    if (expected) {
      // The TypeScript parser witnesses extracted facts for independently
      // admitted input. Its syntactic diagnostics do not witness refusals here.
      const projected = compare(typescript, oxc, candidate, filename, raw);
      assert.equal(projected.status, candidate ? "exact" : "reference_exact",
        `${flag} ${filename}: ${source}: ${JSON.stringify(projected)}`);
      assert.equal(projected[key].filter((record) => nameOf(record) === wanted).length, 1);
    } else if (candidate) {
      const run = spawnSync(candidate, [flag, "--stdin", filename], { input: raw });
      assert.deepEqual(classifyNativeRun(run), { status: "source_refused" },
        `${flag} ${filename} unexpectedly returned a payload: ${source}`);
    }
  }
}

for (const [description, cases, count] of [
  ["recorded class-static reserved-name controls", legacyCases.map(([body, ...outcomes]) => [staticBlock(body), ...outcomes]), 28],
  ["held-out identifier role and owner controls", expandedCases, 64],
]) {
  test(description, () => {
    assert.equal(cases.length, count);
    for (const [body, module, script = module] of cases) {
      const source = sentinel + body;
      for (const [filename, expected] of [["fixture.mjs", module], ["fixture.cjs", script]]) {
        assert.equal(checkNode(source, filename), expected, `Node ${filename}: ${source}`);
        checkProjections(filename, source, expected);
      }
    }
  });
}

test("JSX uses separate hand-checked identifier role controls", () => {
  const jsx = "const view = <await yield={1} />; ";
  for (const [body, expected] of [
    [staticBlock("obj.await; ({yield: 1});"), true],
    [staticBlock("let await;"), false],
    [staticBlock("let yield;"), false],
    [staticBlock("let { await: alias } = obj;"), true],
    [staticBlock("let { await } = obj;"), false],
    [staticBlock("function f(){ let await; }"), false],
  ]) {
    checkProjections("fixture.jsx", sentinel + jsx + body, expected);
  }
});
