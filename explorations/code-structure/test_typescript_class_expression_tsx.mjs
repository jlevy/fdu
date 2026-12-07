import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { loadTypeScript, projectEntities } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { classExpressionSelectors, projectTypeScriptClassExpressionMembers } from "./collect_typescript_class_expression_members_oracle.mjs";
import { projectSource, projectOxcTypeScriptClassExpressionMembers, compareOriginals } from "./compare_typescript_class_expression_members.mjs";
import { classifyNativeRun } from "./compare_javascript_class_expression_members.mjs";
import { admissionRegistry, compareCompilerProjections, compareAdmissionOriginals } from "./compare_typescript_class_expression_admission.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR), oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");
assert.ok(candidate, "TSX qualification controls require the native candidate");
const project = (source, filename = "fixture.tsx") => projectSource(ts, oxc, candidate, filename, Buffer.from(source),
  { selector: filename.endsWith(".tsx") ? "tsx" : "plain" });

const admitted = [
  "const C=class{field=await value;};", "const C=class{field=yield value;};",
  "const C=class{field=function(){return await value;};};", "const C=class{field=function(){return yield value;};};",
  "const C=class{field=()=>await value;};", "const C=class{field=()=>yield value;};",
  "const C=class{[await value]=class{inside(){}}};", "const C=class{[yield value]=class{inside(){}}};",
  "const C=class{field=await;};", "const C=class{field=yield;};", "function f(x=await value){return class{m(){}}}",
  "function* f(x=yield value){return class{m(){}}}",
  ...["<X<>>hello</X>", "<X</*comment*/>></X>", "<X< /*comment*/ >/>", "<X<>/>", "<X<>></X>",
    "<X<> value={class{n(){}}}></X>", "<X<> value={class{n(){}}}/>", "<X<T,>/>",
    "<X>&gt;&#125;</X>", '<X>{">"}{"}"}</X>', '<X label="}>"/>', "<X>{/* }> */}</X>",
    "<X>{a,b}</X>", "<X value={a,b}/>"]
    .map((jsx) => `const C=class{m(){return ${jsx}}};`),
];
const refused = [
  "const C=class{field=await value +;};", "const C=class{field=yield value +;};",
  String.raw`const C=class{field=aw\u0061it value;};`,
  ...["<X<,>/>", "<X<>>", "<X>></X>", "<X>}</X>", "<X<>>>hello</X>"]
    .map((jsx) => `const C=class{m(){return ${jsx}}};`),
  "const C=class{m(){return <X<>/>}}; const =;",
];

test("the explicit TSX selector preserves the closed plain-TypeScript denominator", () => {
  assert.deepEqual(classExpressionSelectors, { plain: [".ts", ".mts", ".cts"], tsx: [".tsx"] });
  const raw = Buffer.from("const C=class{m(){}};");
  assert.equal(projectTypeScriptClassExpressionMembers(ts, "a.tsx", raw).status, "source_refused");
  assert.equal(projectTypeScriptClassExpressionMembers(ts, "a.ts", raw, { selector: "tsx" }).status, "source_refused");
  assert.throws(() => projectTypeScriptClassExpressionMembers(ts, "a.tsx", raw, { selector: "unknown" }), /Unknown/);
  assert.equal(projectTypeScriptClassExpressionMembers(ts, "a.tsx", raw, { selector: "tsx" }).status, "projected");
  assert.throws(() => compareOriginals(ts, oxc, candidate, "typescript-class-expressions", [{ path: "a.tsx", raw }]), /No TSX/);
  assert.equal(admissionRegistry.cohorts.reduce((n, c) => n + c.files.length, 0), 622);
  const tsx = admissionRegistry.cohorts.find(({ name }) => name === "typescript-jsx-conformance");
  assert.equal(tsx.files.length, 191); assert.equal(tsx.expectedSummary.zeroExpressionFiles, 175);
  assert.equal(tsx.expectedSummary.exactFiles, 176); assert.equal(tsx.expectedSummary.refusedFiles, 15);
  assert.throws(() => compareAdmissionOriginals(ts, oxc, candidate, tsx.name, []), /inventory differs/);
  assert.throws(() => compareAdmissionOriginals(ts, oxc, candidate, tsx.name, [{ path: "substitute.tsx", raw }]), /inventory differs/);
});

test("AST-witnessed admission and raw JSX text falsification match the compiler", () => {
  for (const prefix of ["", "// café 🦀\r\n", "\ufeff// café 🦀\r"]) {
    for (const [sources, expected] of [[admitted, "exact"], [refused, "source_refused"]]) {
      for (const source of sources) {
        const { reference, native } = project(prefix + source);
        assert.equal(compareCompilerProjections(reference, native), expected, JSON.stringify({ source, reference, native }));
        if (expected === "source_refused") assert.ok(!("expressions" in native));
      }
    }
  }
});

test("nested JSX carriers retain Unicode byte ranges, ownership and literal key spelling", () => {
  const body = String.raw`const C=class \u0049nner<T>{ field=<X<> value={class{child(){return <Y>{class{deep(){}}}</Y>}}}/>; static [await value]=class{leaf(){}}; *construc\u0074or(){return class{last(){}}} }; class Decl{excluded(){}}`;
  for (const prefix of ["// café 🦀\n", "\ufeff// café 🦀\r\n", "// café 🦀\r"]) {
    const source = prefix + body, raw = Buffer.from(source), { reference, native, second } = project(source);
    assert.equal(compareCompilerProjections(reference, native), "exact", JSON.stringify(native));
    assert.equal(second.status, "source_refused");
    assert.equal(reference.census.expressions, 5); assert.equal(reference.census.members, 7);
    assert.equal(reference.expressions[0].internalName.name, "Inner");
    assert.equal(raw.subarray(...reference.expressions[0].internalName.span).toString(), String.raw`\u0049nner`);
    for (const expression of reference.expressions) {
      assert.ok(raw.subarray(...expression.span).toString().startsWith("class"));
      for (const member of expression.members) {
        assert.equal(raw.subarray(member.start, member.end).toString(), member.name);
        assert.equal(member.owner, expression.span[0]);
      }
    }
    assert.equal(reference.expressions[0].members[2].kind, "method");
  }
});

test("escaped constructor admission and native grammar remain distinct", () => {
  for (const suffix of ["ts", "tsx", "mts", "cts"]) for (const key of [String.raw`\u0063onstructor`, String.raw`construc\u0074or`]) {
    const result = project(`const C=class{*${key}(){return class{child(){}}}}`, `a.${suffix}`);
    assert.equal(compareCompilerProjections(result.reference, result.native), "exact");
    assert.equal(result.second.status, "source_refused");
    assert.equal(result.native.expressions[0].members[0].kind, "method");
    const ordinary = project(`const C=class{${key}(){}}`, `a.${suffix}`);
    assert.equal(compareCompilerProjections(ordinary.reference, ordinary.native), "source_refused");
  }
});

test("generator constructor spelling retains compiler admission and exact authored method facts", () => {
  const keys = ["constructor", String.raw`\u0063onstructor`, '"constructor"', String.raw`"construc\u0074or"`];
  const bodies = ["(){ function nested(){} return class { leaf(){} }; }",
    "<T>(value: T): T;", "(value=class { leaf(){} }){ return value; }"];
  const run = (mode, filename, source) => {
    const result = spawnSync(candidate, [mode, "--stdin", filename], { input: source, encoding: "utf8", timeout: 5_000 });
    assert.ok(!result.error && !result.signal, String(result.error ?? result.signal));
    return result;
  };
  for (const extension of ["ts", "tsx", "mts", "cts"]) {
    const filename = "generator." + extension;
    for (const key of keys) for (const modifier of ["", "public ", "async "]) for (const body of bodies) {
      const raw = Buffer.from("\ufeff// café 🦀\r\nconst C=class Outer{ " + modifier + "*" + key + body + " }; function After() {}");
      const { reference, native } = project(raw.toString(), filename);
      assert.equal(compareCompilerProjections(reference, native), "exact", raw.toString());
      const method = native.expressions[0].members[0];
      assert.equal(method.kind, "method");
      assert.equal(method.name, key);
      assert.equal(raw.subarray(method.start, method.end).toString(), key);
      assert.equal(method.owner, native.expressions[0].span[0]);

      const entities = run("--swc-compiler-profile-entities", filename, raw);
      assert.equal(entities.status, 0, entities.stderr);
      assert.deepEqual(JSON.parse(entities.stdout).entities, projectEntities(ts, filename, raw).entities);
      const strict = run("--swc-entities", filename, raw);
      assert.equal(strict.status, 2, raw.toString());
      assert.equal(strict.stdout, "");
      assert.match(strict.stderr, /Constructor cannot be a generator/);
    }
    for (const source of [
      "const C=class{*constructor(){return 0}}; const Broken=;",
      "const C=class{async *constructor(){return (}};",
    ]) {
      const { reference, native } = project(source, filename);
      assert.equal(compareCompilerProjections(reference, native), "source_refused", source);
      const entities = run("--swc-compiler-profile-entities", filename, Buffer.from(source));
      assert.equal(entities.status, 2);
      assert.equal(entities.stdout, "");
    }
  }
  for (const filename of ["generator.d.ts", "generator.d.mts", "generator.d.cts"]) {
    const source = "declare class C { *constructor(); }";
    const { reference, native } = project(source, filename);
    assert.equal(compareCompilerProjections(reference, native), "exact", filename);
    const entities = run("--swc-compiler-profile-entities", filename, Buffer.from(source));
    assert.equal(entities.status, 0, entities.stderr);
    assert.deepEqual(JSON.parse(entities.stdout).entities, projectEntities(ts, filename, Buffer.from(source)).entities);
  }
});

test("quoted constructor generator admission preserves TypeScript escape refusals", () => {
  const slash = String.fromCharCode(92);
  const refused = [
    '"construc' + slash + '164or"',
    '"' + slash + '143onstructor"',
    '"constructo' + slash + '162"',
    '"' + ["143", "157", "156", "163", "164", "162", "165", "143", "164", "157", "162"]
      .map((digits) => slash + digits).join("") + '"',
    '"' + slash + 'u0063onstruc' + slash + '164or"',
    "'construc" + slash + "164or'",
  ];
  const admitted = [
    "constructor", slash + "u0063onstructor", '"constructor"',
    '"construc' + slash + 'u0074or"', '"construc' + slash + 'u{74}or"',
    '"construc' + slash + 'x74or"', '"' + slash + 'constructor"',
    ...["\n", "\r\n", "\r"].map((newline) => '"construc' + slash + newline + 'tor"'),
    '"construc' + slash + slash + '164or"',
  ];
  const extensions = ["ts", "tsx", "mts", "cts", "d.ts", "d.mts", "d.cts"];
  for (const [keys, expected] of [[refused, "source_refused"], [admitted, "exact"]]) {
    for (const key of keys) for (const modifier of ["", "async "]) for (const extension of extensions) {
      const filename = "escaped-key." + extension;
      const declaration = extension.startsWith("d.");
      const source = (declaration ? "declare class C{" : "const C=class{")
        + modifier + "*" + key + (declaration ? "();}" : "(){}};");
      const { reference, native } = project(source, filename);
      assert.equal(compareCompilerProjections(reference, native), expected, source);
      const entities = spawnSync(candidate, ["--swc-compiler-profile-entities", "--stdin", filename],
        { input: source, encoding: "utf8", timeout: 5_000 });
      assert.ok(!entities.error && !entities.signal, String(entities.error ?? entities.signal));
      const entityReference = projectEntities(ts, filename, Buffer.from(source));
      if (expected === "source_refused") {
        assert.equal(entityReference.status, "native_rejected", source);
        assert.equal(entities.status, 2, source);
        assert.equal(entities.stdout, "");
        assert.ok(entities.stderr.trim());
      } else {
        assert.equal(entityReference.status, "accepted", source);
        assert.equal(entities.status, 0, entities.stderr);
        assert.deepEqual(JSON.parse(entities.stdout).entities, entityReference.entities, source);
      }
    }
  }
});


function assertCompilerStringCase(source, filename, expected) {
  const { reference, native } = project(source, filename);
  assert.equal(compareCompilerProjections(reference, native), expected, source);
  const entities = spawnSync(candidate, ["--swc-compiler-profile-entities", "--stdin", filename],
    { input: source, encoding: "utf8", timeout: 5_000 });
  assert.ok(!entities.error && !entities.signal, String(entities.error ?? entities.signal));
  const entityReference = projectEntities(ts, filename, Buffer.from(source));
  if (expected === "source_refused") {
    assert.equal(entityReference.status, "native_rejected", source);
    assert.equal(entities.status, 2, source);
    assert.equal(entities.stdout, "");
    assert.ok(entities.stderr.trim());
  } else {
    assert.equal(entityReference.status, "accepted", source);
    assert.equal(entities.status, 0, entities.stderr);
    assert.equal(entities.stderr, "");
    assert.deepEqual(JSON.parse(entities.stdout).entities, entityReference.entities, source);
  }
}

test("numeric string escapes follow the compiler through ordinary and typed AST roles", () => {
  const slash = String.fromCharCode(92);
  const refused = ["141", "1", "08", "8", "9"].map((digits) => slash + digits);
  const admitted = [slash + "0", slash + slash + "141", slash + "x61", slash + "u0061", slash + "a"];
  const forms = [
    (key) => "const value=" + key + ";",
    (key) => key + ";",
    (key) => "function f(value=" + key + "){}",
    (key) => "const o={" + key + ":1};",
    (key) => "const C=class{" + key + "(){} };",
    (key) => "const C=class{*"+ key + "(){} };",
    (key) => "const C=class{[" + key + "](){} field=" + key + ";};",
    (key) => "import value from " + key + ";",
    (key) => "import {" + key + " as value} from 'pkg';",
    (key) => "export {value} from " + key + ";",
    (key) => "export {value as " + key + "};",
    (key) => "const value=import(" + key + ");",
    (key) => "import value=require(" + key + ");",
    (key) => "type A=" + key + ";",
    (key) => "type A=import(" + key + ");",
    (key) => "interface I{" + key + "():void}",
    (key) => "enum E{" + key + "=1}",
    (key) => "declare module " + key + "{}",
    (key) => "import value from 'pkg' with {type:" + key + "};",
  ];
  for (const [spellings, expected] of [[refused, "source_refused"], [admitted, "exact"]]) {
    for (const spelling of spellings) for (const form of forms) for (const extension of ["ts", "tsx"]) {
      assertCompilerStringCase("\ufeff// café 🦀\r\n" + form('"p' + spelling + 'q"'),
        "literal." + extension, expected);
    }
    for (const spelling of spellings) for (const extension of ["mts", "cts", "d.ts", "d.mts", "d.cts"]) {
      assertCompilerStringCase('type A="p' + spelling + 'q"; declare function after():void;',
        "literal." + extension, expected);
    }
  }
});

test("numeric escape guards preserve JSX text, template and regex contexts", () => {
  const slash = String.fromCharCode(92), tick = String.fromCharCode(96);
  for (const spelling of ["141", "1", "08", "8", "9"].map((digits) => slash + digits)) {
    const admitted = [
      'const el=<x value="p' + spelling + 'q">p' + spelling + 'q</x>;',
      "const value=tag" + tick + "p" + spelling + "q" + tick + ";",
      "const value=tag" + tick + "p${value}" + spelling + "q" + tick + ";",
      "const r=/p" + spelling + "q/u;",
      "/* p" + spelling + "q */ const value=1;",
      "// p" + spelling + "q\nconst value=1;",
    ];
    const refused = [
      'const el=<x value={"p' + spelling + 'q"}/>;',
      'const el=<x value={<y value={"p' + spelling + 'q"}/>}/>;',
      "const value=" + tick + "p" + spelling + "q" + tick + ";",
      "const value=tag" + tick + '${"p' + spelling + 'q"}' + tick + ";",
    ];
    for (const source of admitted) assertCompilerStringCase(source, "literal.tsx", "exact");
    for (const source of refused) assertCompilerStringCase(source, "literal.tsx", "source_refused");
  }
});


test("empty JSX attribute expressions retain exact typed records and original byte positions", () => {
  const trivia = ["", " \t", "\r\n", "/* comment */", "/* }> 🦀 \\08 */",
    "// comment\n", "// comment\u2028", "\u00a0\ufeff\u2003\u2029"];
  const carriers = [
    (inside) => "const C=class{field=<X value={" + inside + "} child={class{leaf(){}}}/>;m(){}};",
    (inside) => 'function outer(){return <X a={' + inside + '} raw="\\08" ns:flag={' + inside +
      '}>{class{leaf(){}}}</X>}',
    (inside) => "const C=class{field=<X child=<Y a={" + inside + "}/>/>;};",
    (inside) => "const C=class{field=<><X a={" + inside + "}/>{class{leaf(){}}}</>;};",
    (inside) => "const C=class{field=<X>{" + inside + "}{class{leaf(){}}}</X>;};",
  ];
  for (const prefix of ["", "// café 🦀\r\n", "\ufeff// café 🦀\r"]) {
    for (const inside of trivia) for (const carrier of carriers) {
      const source = prefix + carrier(inside);
      assertCompilerStringCase(source, "empty.tsx", "exact");
      const { reference, native } = project(source);
      assert.deepEqual(native.expressions, reference.expressions);
      assert.ok(native.expressions.length > 0, source);
      const raw = Buffer.from(source);
      for (const expression of native.expressions) {
        assert.ok(raw.subarray(...expression.span).toString().startsWith("class"));
        for (const member of expression.members) {
          assert.equal(raw.subarray(member.start, member.end).toString(), member.name);
          assert.equal(member.owner, expression.span[0]);
        }
      }
    }
  }
});

test("empty JSX attribute witnesses leave complete alternatives and unrelated refusals distinct", () => {
  const admitted = [
    "<X value/>", '<X value="\\08"/>', "<X value={value}/>", "<X value={{}}/>",
    "<X value={a,b}/>", "<X value={/\\08/}/>", "<X value={tag`\\08`}/>",
    "<X value={class{leaf(){}}}/>", "<X value={<Y a={}/>}/>",
    "<X a={} value={class{leaf(){}}}/>",
    "<X a={/* comment */} value={class{leaf(){}}}/>",
  ];
  const refused = [
    "<X a={;}/>", "<X a={...value}/>", "<X a={value +}/>", "<X a={(/* comment */)}/>",
    "<X a={/* unterminated }/>", "<X a={/* comment */>",
    '<X a={} value={"\\08"}/>', '<X a={} value={<Y value={"\\08"}/>}/>',
    "<X a={} value={`\\08`}/>", "<X a={}>}</X>", "<X a={}>></X>",
    "<X a={}/>; const =",
  ];
  for (const [cases, expected] of [[admitted, "exact"], [refused, "source_refused"]]) {
    for (const jsx of cases) {
      assertCompilerStringCase("const C=class{m(){return " + jsx + "}};", "empty.tsx", expected);
    }
  }
  for (const extension of ["ts", "mts", "cts", "d.ts", "d.mts", "d.cts"]) {
    assertCompilerStringCase("const C=class{field=<X a={}/>};", "empty." + extension, "source_refused");
  }
  for (const extension of ["js", "jsx"]) for (const inside of ["", "/* comment */"]) {
    const source = "const C=class{field=<X a={" + inside + "}/>};";
    for (const mode of ["--swc-entities", "--swc-compiler-profile-entities", "--typescript-class-expression-members"]) {
      const run = spawnSync(candidate, [mode, "--stdin", "empty." + extension],
        { input: source, encoding: "utf8", timeout: 5_000 });
      assert.ok(!run.error && !run.signal, String(run.error ?? run.signal));
      assert.equal(run.status, 2);
      assert.equal(run.stdout, "");
      assert.ok(run.stderr.trim());
    }
  }
});

test("empty non-JSX type arguments preserve complete compiler-profile class records", () => {
  const prefix = "\ufeff// café 🦀\r\n";
  const tails = [
    (args) => `type T=Value${args}; const C=class{tail(){}};`,
    (args) => `type T=Outer<Value${args}>; const C=class{tail(){}};`,
    (args) => `type T=Outer<Middle<Value${args}>>; const C=class{tail(){}};`,
    (args) => `type T=ns.Value${args}; const C=class{tail(){}};`,
    (args) => `type T=typeof make${args}; const C=class{tail(){}};`,
    (args) => `type T=import("./mod").Value${args}; const C=class{tail(){}};`,
    (args) => `const C=class{field=make${args}(class{tail(){}});};`,
    (args) => `const C=class{field=make?.${args}(class{tail(){}});};`,
    (args) => `const C=class{field=new Box${args}(class{tail(){}});};`,
    (args) => `const C=class{field=make${args};tail(){}};`,
    (args) => `const C=class extends Base${args}{tail(){}};`,
    (args) => `class Named implements Member${args}{} const C=class{tail(){}};`,
    (args) => `interface Named extends Member${args}{} const C=class{tail(){}};`,
    (args) => `function f<T extends Member${args}>(){} const C=class{tail(){}};`,
  ];
  for (const extension of ["ts", "tsx"]) {
    for (const tail of tails) {
      for (const trivia of ["", " ", "/*x*/", " //x\r\n", "//x\r\n", ",", "string"]) {
        const source = prefix + tail(`<${trivia}>`);
        const result = project(source, `a.${extension}`);
        const refused = trivia === "," || (extension === "tsx" && trivia.startsWith("//"));
        const expected = refused ? "source_refused" : "exact";
        assert.equal(compareCompilerProjections(result.reference, result.native), expected,
          JSON.stringify({ source, extension, reference: result.reference, native: result.native }));
        if (refused) assert.ok(!("expressions" in result.native));
        else assert.ok(result.native.census.members > 0);
      }
    }
  }
});

test("empty argument diagnostics can include the equals sign after nested closers", () => {
  for (const extension of ["ts", "tsx", "mts", "cts"]) {
    for (const tail of [
      "type Alias<T=Value<>>=T;",
      "type Alias<T=Outer<Value<>>>=T;",
      "type Alias<T extends Value<>=unknown>=T;",
    ]) {
      const source = "\ufeff// café 🦀\r\n" + tail + " const C=class{tail(){}};";
      const { reference, native } = project(source, `a.${extension}`);
      assert.equal(compareCompilerProjections(reference, native), "exact", source);
      assert.equal(native.census.members, 1);
    }
  }
});

test("a JSX opening tag can share the combined token with text beginning in equals", () => {
  for (const trivia of ["", "/*x*/", " //x\r\n"]) {
    for (const text of ["=", "={class{inner(){}}}"]) {
      const source = `const C=class{field=<X<${trivia}>>${text}</X>; tail(){}};`;
      const { reference, native } = project(source);
      assert.equal(compareCompilerProjections(reference, native), "exact", source);
      assert.ok(native.census.members >= 2);
    }
  }
  for (const jsx of ["<X<>>>=</X>", "<X<>>=></X>", "<X<//x\n>>=</X>"]) {
    const source = `const C=class{field=${jsx}; tail(){}};`;
    const { reference, native } = project(source);
    assert.equal(compareCompilerProjections(reference, native), "source_refused", source);
    assert.ok(!("expressions" in native));
  }
});

test("empty argument witnesses do not recover unrelated syntax errors", () => {
  for (const extension of ["ts", "tsx"]) {
    const filename = `a.${extension}`;
    for (const tail of ["type T=Outer<Value<,,,>>;", "type T=Value< >; const broken=;",
      "const C=class{field=f<>(); broken(){return (}};"]) {
      const source = "const Prior=class{tail(){}};" + tail;
      const { reference, native } = project(source, filename);
      assert.equal(compareCompilerProjections(reference, native), "source_refused", source);
      assert.ok(!("expressions" in native));
    }
  }
});

test("operational failures and missing refusal evidence cannot become matched syntax refusals", () => {
  const reference = { status: "source_refused", diagnostics: [{ code: 1005 }] };
  for (const run of [
    { status: null, signal: "SIGKILL" }, { status: 1, stderr: "worker unavailable" },
    { status: null, error: new Error("ETIMEDOUT") }, { status: 0, stdout: "not JSON" },
    { status: 2, stdout: "{}", stderr: "syntax error" }, { status: 2, stderr: "" },
  ]) assert.equal(compareCompilerProjections(reference, classifyNativeRun(run)), "disagreement");
  assert.equal(compareCompilerProjections(reference, undefined), "disagreement");
  assert.equal(compareCompilerProjections({ status: "source_refused", diagnostics: [] }, { status: "source_refused", stderr: "error" }), "disagreement");
  const raw = Buffer.from("const C=class{};");
  const parseFailure = projectOxcTypeScriptClassExpressionMembers({ parseSync() { throw new Error("worker unavailable"); } }, "a.tsx", raw, { selector: "tsx" });
  assert.deepEqual(parseFailure, { status: "frontend_error", stage: "parse", name: "Error", message: "worker unavailable" });
  const serializationFailure = projectOxcTypeScriptClassExpressionMembers({ parseSync() { return { get program() { throw new SyntaxError("serialization"); }, errors: [] }; } }, "a.tsx", raw, { selector: "tsx" });
  assert.deepEqual(serializationFailure, { status: "frontend_error", stage: "serialize", name: "SyntaxError", message: "serialization" });
});


test("empty JSX type arguments preserve the compiler's adjacent closing-tag token boundary", () => {
  const invalid = ["//x\n", "//\r\n", "//x\r", "//x\u2028", "//x\u2029"];
  const valid = ["", " ", "\n", "\r\n", "/*x*/", "/* //x */", "/*\n//x */",
    " //x\n", "\n//x\n", "/*x*///x\n", "\ufeff//x\n"];
  for (const prefix of ["", "\ufeff// café 🦀\r\n"]) for (const tag of ["X", "x", "A.B", "a:b"]) {
    for (const [spellings, expected] of [[invalid, "source_refused"], [valid, "exact"]]) {
      for (const trivia of spellings) for (const close of ["/>", `></${tag}>`]) {
        const source = `${prefix}const C=class{view=<${tag}<${trivia}>${close};tail=class{m(){}}};`;
        const { reference, native } = project(source);
        assert.equal(compareCompilerProjections(reference, native), expected, JSON.stringify({ source, reference, native }));
        if (expected === "source_refused") assert.ok(!("expressions" in native));
        else {
          assert.equal(native.census.expressions, 2); assert.equal(native.census.members, 3);
          const raw = Buffer.from(source);
          for (const expression of native.expressions) for (const member of expression.members) {
            assert.equal(member.owner, expression.span[0]);
            assert.equal(raw.subarray(member.start, member.end).toString(), member.name);
          }
        }
      }
    }
  }
  // A source with no carriers must also be refused instead of qualifying an empty result.
  const empty = project("<X<//\n>/>");
  assert.equal(compareCompilerProjections(empty.reference, empty.native), "source_refused");
});
