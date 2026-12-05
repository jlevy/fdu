import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { loadTypeScript, projectEntities } from "./collect_typescript_declaration_oracle.mjs";
import { projectTypeScriptClassExpressionMembers } from "./collect_typescript_class_expression_members_oracle.mjs";
import { classifyNativeRun } from "./compare_javascript_class_expression_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR), candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");
assert.ok(candidate, "Contextual computed-key controls require the native candidate");
const prefix = "\ufeff// café 🦀\r\ninterface Empty<> {}\r\n";

function check(body, filename, accepted) {
  const source = prefix + body, raw = Buffer.from(source);
  const reference = projectEntities(ts, filename, raw);
  assert.equal(reference.status, accepted ? "accepted" : "native_rejected", source);
  for (const mode of ["--swc-compiler-profile-entities", "--typescript-class-expression-members"]) {
    const run = spawnSync(candidate, [mode, "--stdin", filename], {
      input: raw, encoding: "utf8", timeout: 5000, maxBuffer: 1024 * 1024,
    });
    assert.equal(run.error, undefined); assert.equal(run.signal, null);
    assert.equal(run.status, accepted ? 0 : 2, JSON.stringify({ source, mode, stderr: run.stderr }));
    if (!accepted) { assert.equal(run.stdout, ""); assert.ok(run.stderr.trim()); continue; }
    if (mode === "--swc-compiler-profile-entities") {
      assert.deepEqual(JSON.parse(run.stdout).entities, reference.entities, source);
    } else {
      assert.deepEqual(classifyNativeRun(run), projectTypeScriptClassExpressionMembers(ts, filename, raw,
        { selector: filename.endsWith(".tsx") ? "tsx" : "plain" }), source);
    }
  }
}

test("computed await keys require the compiler's contextual expression witness", () => {
  for (const filename of ["context.ts", "context.tsx"]) {
    for (const gap of ["\n", "\r", "\r\n", "\u2028", "\u2029", "/*\n*/", " // comment\n"]) {
      for (const operand of ["value", "class Nested{child(){}}"]) {
        for (const member of ["(){}", "=class Value{leaf(){}};"]) {
          check("const C=class{[await" + gap + operand + "]" + member + "};function after(){}", filename, false);
        }
      }
    }
  }
});

test("authored module indicators and async or static-block contexts preserve full records", () => {
  const expression = "class Inner{[await\nvalue](){}}";
  const positive = [
    "export {};const C=" + expression,
    "const C=" + expression + ";export {}",
    'import type {T} from "m";const C=' + expression,
    'import T = require("m");const C=' + expression,
    "export type T=unknown;const C=" + expression,
    "import.meta;const C=" + expression,
    "function f(){return import.meta;}const C=" + expression,
    "async function f(){const C=" + expression + "}",
    "const f=async()=>(" + expression + ")",
    "async function f(p=" + expression + "){}",
    "const f=async(p=" + expression + ")=>p",
    "class Outer{async f(){const C=" + expression + "}}",
    "function f(){class Outer{static{const C=" + expression + "}}}",
    "class Outer{field=class{static{const C=" + expression + "}}}",
  ];
  for (const filename of ["context.ts", "context.tsx"]) {
    for (const body of positive) check(body, filename, true);
    for (const operand of ["value", "class Nested{}", "+value", "(value)", "[value]", String.fromCharCode(96) + "value" + String.fromCharCode(96)]) {
      check("const C=class{[await " + operand + "](){}}", filename, true);
    }
    check("const C=class{[(async()=>{await\nvalue;})()](){}}", filename, true);
  }
});

test("function and initializer boundaries retain refusals without borrowing surrounding async", () => {
  const expression = "class Inner{[await/*\n*/value](){}}";
  const refused = [
    "async function f(){function g(){const C=" + expression + "}}",
    "async function f(){const g=()=>(" + expression + ")}",
    "async function f(){const g=(p=" + expression + ")=>p}",
    "async function f(){class Outer{field=" + expression + "}}",
    "export {};class Outer{field=" + expression + "}",
    "export {};function f(){const C=" + expression + "}",
    "namespace N{export const value=1;}const C=" + expression,
    "import T = N.Value;const C=" + expression,
    'import("m");const C=' + expression,
  ];
  for (const filename of ["context.ts", "context.tsx"]) {
    for (const body of refused) check(body, filename, false);
  }
  for (const filename of ["context.mts", "context.d.ts", "context.d.mts"]) {
    check("const C=" + expression, filename, false);
  }
  for (const filename of ["context.d.ts", "context.d.mts"]) {
    check("export {};const C=" + expression, filename, false);
  }
});

test("source keys refuse adjacent operands while preserving valid operator continuations", () => {
  for (const filename of ["source.ts", "source.tsx", "source.mts", "source.cts"]) {
    for (const key of ["await !x", "await {x}", "await /x/", "await !!x", "await /x/.source", "foo(await {x})"]) {
      check("const C=class{[" + key + "](){}}", filename, false);
    }
  }
});

test("source reparses retain profile exceptions and complete positive records", () => {
  const keys = [
    "await !+x", "await /x/i", "await /x/ + y", "await\n+x",
    "await(class Inner<> {})", "await(function(){const x:T;})",
    "await(class {get constr\\u0075ctor(){}})", "await(class {static{const x:T;}})",
    "await(class Inner{[await !+x](){}})",
    "{a:await x}", "{[await x]:1}", "[await x]",
  ];
  for (const filename of ["source.ts", "source.tsx", "source.mts", "source.cts", "source.d.ts"]) {
    for (const key of keys) check("const C=class{[" + key + "](){}}", filename, true);
  }
  const siblings = Array.from({ length: 100 }, (_, i) => "[await !+value" + i + "](){}").join("");
  check("const C=class{" + siblings + "}", "siblings.ts", true);
});

test("source reparses preserve function new.target and qualified await contexts", () => {
  for (const key of ["await(new.target)", "await + new.target"]) {
    check("function outer(){const C=class{[" + key + "](){}};}", "function.cts", true);
  }
  for (const filename of ["context.ts", "context.tsx"]) {
    for (const key of ["await !x", "await {x}", "await /x/"]) {
      const value = "const C=class{[" + key + "](){}};";
      for (const body of [
        "export {};" + value, value + "export {};",
        "async function outer(){" + value + "}",
        "class Outer{static{" + value + "}}",
      ]) check(body, filename, true);
    }
  }
});

test("declaration modules keep source context for unexported class keys", () => {
  for (const filename of ["module.d.ts", "module.d.mts", "module.d.cts", "module.d.css.ts"]) {
    for (const key of ["await !x", "await {x}", "await /x/"]) {
      const value = "const C=class{[" + key + "](){}};";
      for (const body of [
        "export {};" + value, value + "export {};",
        'import type {T} from "m";' + value,
        'import T = require("m");' + value,
        "export " + value,
      ]) check(body, filename, false);
    }
  }
});

test("export assignment expressions explicitly retain their await context", () => {
  for (const filename of ["module.d.ts", "module.d.mts", "module.d.css.ts", "module.ts", "module.tsx"]) {
    for (const key of ["await !x", "await {x}", "await /x/", "await\nx"]) {
      const value = "class Inner{[" + key + "](){}}";
      for (const body of [
        "export default (" + value + ");",
        "export default (0," + value + ");",
        "export default call(" + value + ");",
        "export = " + value + ";",
        "export class Outer extends (" + value + "){}",
      ]) check(body, filename, true);
    }
  }
  for (const filename of ["module.d.ts", "module.d.mts", "module.d.cts"]) {
    check("export {};class Outer{static{const C=class{[await !x](){}};}}", filename, true);
  }
});

test("compiler-profile declaration identity includes bare and dotted hidden filenames", () => {
  for (const filename of [".d.ts", ".d.mts", ".d.cts", ".d.css.ts", ".d..ts", "nested/.d.ts"]) {
    for (const key of ["await !x", "await {x}", "await /x/", "await\nx"]) {
      check("export {};const C=class{[" + key + "](){}};", filename, false);
    }
  }
  for (const filename of [".d.ts", ".d.mts", ".d.css.ts"]) {
    check("export default (class{[await !x](){}});", filename, true);
  }
  for (const filename of ["d.ts", ".D.ts", ".d.tsx", "file.d.css.mts",
    "folder.d.ts/ordinary.ts", "folder.d.ts\\ordinary.ts"]) {
    check("export {};const C=class{[await\nx](){}};", filename, true);
  }
  check("export {};const C=class{[await !+x](){}};", ".d.css.cts", true);
});
