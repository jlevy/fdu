import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { projectTypeScriptInterfaceMembers } from "./compare_typescript_interface_members.mjs";
import { projectTypeScriptEnumMembers } from "./compare_typescript_enum_members.mjs";
import { projectCompilerProfileMembers, projectCompilerProfileInterfaceMembers, projectCompilerProfileEnumMembers } from "./compare_typescript_compiler_profile.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const prefix = "interface Prior { readonly p?: Missing; } enum PriorE { A = (Missing), A }";
const span = (raw, text, from = 0) => {
  const start = raw.indexOf(text, from);
  assert.ok(start >= 0, text);
  return [start, start + Buffer.byteLength(text)];
};

function priorRecords(raw) {
  const enumStart = raw.indexOf("enum PriorE"), first = span(raw, "A = (Missing)", enumStart);
  const propertyStart = raw.indexOf("p?");
  return {
    interfaces: { status: "accepted", diagnostics: [], interfaceMembers: [{
      kind: "property", owner: raw.indexOf("Prior"), index: 0,
      span: span(raw, "readonly p?: Missing;"), key: { kind: "identifier", span: [propertyStart, propertyStart + 1], raw: "p" },
      optional: true, readonly: true, typeSpan: span(raw, "Missing"),
    }] },
    enums: { status: "accepted", diagnostics: [], enumMembers: [
      { owner: raw.indexOf("PriorE"), index: 0, span: first,
        key: { kind: "identifier", span: [first[0], first[0] + 1], raw: "A" }, initializerSpan: span(raw, "(Missing)", enumStart) },
      { owner: raw.indexOf("PriorE"), index: 1, span: span(raw, "A", first[1]),
        key: { kind: "identifier", span: span(raw, "A", first[1]), raw: "A" }, initializerSpan: null },
    ] },
  };
}

test("compiler-admitted decorated rest parameters preserve complete earlier member records", () => {
  const raw = Buffer.from(`${prefix} function f(@dec ...x:T[]) {}`);
  for (const filename of ["ordinary.ts", "ordinary.tsx", "ordinary.mts", "ordinary.cts", "named.d.ts", ".d.ts"]) {
    const result = projectCompilerProfileMembers(ts, filename, raw);
    assert.deepEqual(result, { profile: "typescript-5.9.3-syntactic/1",
      admission: { status: "accepted", diagnostics: [] }, ...priorRecords(raw) });
    assert.equal(projectTypeScriptInterfaceMembers(ts, filename, raw).status, "native_rejected");
    assert.equal(projectTypeScriptEnumMembers(ts, filename, raw).status, "native_rejected");
  }
});

function checkerCodes(filename, raw) {
  const source = raw.toString("utf8"), options = {
    noLib: true, noResolve: true, noEmit: true, strict: true, target: ts.ScriptTarget.Latest,
  };
  const tree = ts.createSourceFile(filename, source, options.target, true);
  const host = { ...ts.createCompilerHost(options), getSourceFile: (name) => name === filename ? tree : undefined,
    fileExists: (name) => name === filename, readFile: (name) => name === filename ? source : undefined };
  return ts.createProgram([filename], options, host).getSemanticDiagnostics(tree).map(({ code }) => code);
}

test("checker-only declaration and type errors do not remove compiler-profile records", () => {
  for (const [tail, code] of [
    ["declare let value!: number;", 1255],
    ["let value! = 1;", 1263],
    ["abstract class C { abstract #field: number; }", 18019],
    ["class C { get value(x: number) { return x; } }", 1054],
    ['const value: number = "text";', 2322],
  ]) {
    const raw = Buffer.from(`${prefix} ${tail}`), result = projectCompilerProfileMembers(ts, "ordinary.ts", raw);
    assert.ok(checkerCodes("ordinary.ts", raw).includes(code), tail);
    assert.deepEqual(result.admission, { status: "accepted", diagnostics: [] }, tail);
    const expected = priorRecords(raw);
    assert.deepEqual(result.interfaces, expected.interfaces, tail);
    assert.deepEqual(result.enums, expected.enums, tail);
  }
  const raw = Buffer.from(`${prefix} enum string { B }`), result = projectCompilerProfileMembers(ts, "ordinary.ts", raw);
  assert.ok(checkerCodes("ordinary.ts", raw).includes(2431));
  assert.deepEqual(result.admission, { status: "accepted", diagnostics: [] });
  assert.deepEqual(result.interfaces, priorRecords(raw).interfaces);
  assert.deepEqual(result.enums, { status: "accepted", diagnostics: [], enumMembers: [
    ...priorRecords(raw).enums.enumMembers,
    { owner: raw.indexOf("string"), index: 0, span: span(raw, "B"),
      key: { kind: "identifier", span: span(raw, "B"), raw: "B" }, initializerSpan: null },
  ] });
  assert.equal(projectTypeScriptEnumMembers(ts, "ordinary.ts", raw).status, "native_rejected");
});

test("whole-source syntax refusal removes both facets even after valid or unsupported members", () => {
  for (const tail of ["for(let value!:T of q) {}", "for(var value!:T in q) {}",
    "class C { construc\\u0074or(public x:T) {} }", "class C { [default: string]: T; }",
    "interface Unsupported { get value(): T; } const broken = ;"]) {
    for (const filename of ["ordinary.ts", "ordinary.tsx", "ordinary.mts", "ordinary.cts"]) {
      const result = projectCompilerProfileMembers(ts, filename, Buffer.from(`${prefix} ${tail}`));
      assert.equal(result.admission.status, "syntax_rejected", `${filename}: ${tail}`);
      assert.ok(result.admission.diagnostics.length);
      for (const [facet, field] of [[result.interfaces, "interfaceMembers"], [result.enums, "enumMembers"]]) {
        assert.equal(facet.status, "syntax_rejected");
        assert.deepEqual(facet[field], []);
        assert.deepEqual(facet.diagnostics, result.admission.diagnostics);
      }
    }
  }
  const invalid = Buffer.concat([Buffer.from(prefix), Buffer.from([0xff])]);
  const result = projectCompilerProfileMembers(ts, "invalid.ts", invalid);
  assert.equal(result.admission.status, "syntax_rejected");
  assert.equal(result.admission.diagnostics[0].code, "invalid_utf8");
  assert.deepEqual(result.interfaces.interfaceMembers, []);
  assert.deepEqual(result.enums.enumMembers, []);
});

test("unsupported member shapes retain syntax admission and the other complete facet", () => {
  for (const [tail, failedFacet, field, text] of [
    ["interface Other { get value(): T; }", "interfaces", "interfaceMembers", "get value(): T;"],
    ["enum Other { [name] = 1 }", "enums", "enumMembers", "[name] = 1"],
  ]) {
    const raw = Buffer.from(`\uFEFF// 🦀\r\n${prefix} ${tail}`);
    const result = projectCompilerProfileMembers(ts, "ordinary.ts", raw), expected = priorRecords(raw);
    assert.deepEqual(result.admission, { status: "accepted", diagnostics: [] });
    assert.equal(result[failedFacet].status, "unsupported_member");
    assert.deepEqual(result[failedFacet][field], []);
    assert.equal(result[failedFacet].diagnostics.length, 1);
    const [diagnostic] = result[failedFacet].diagnostics;
    assert.equal(diagnostic.code, "unsupported_member");
    assert.deepEqual([diagnostic.start, diagnostic.end], span(raw, text));
    const other = failedFacet === "interfaces" ? "enums" : "interfaces";
    assert.deepEqual(result[other], expected[other]);
    assert.deepEqual(projectCompilerProfileInterfaceMembers(ts, "ordinary.ts", raw), result.interfaces);
    assert.deepEqual(projectCompilerProfileEnumMembers(ts, "ordinary.ts", raw), result.enums);
  }
});

test("both profiles retain the same complete records for supported Unicode, merged and nested declarations", () => {
  const raw = Buffer.from("\uFEFF// 🦀\r\ninterface \\u0049<T> { readonly \\u0070?: (T); " +
    '"m"?<U>(x: U): T; <U>(x: U): T; new <U>(): I<U>; readonly [key: string]: T; }\r\n' +
    "enum \\u0045 { A, A = (Missing), '🦀' = 1, ['q'] = (call()), [`t`] = 3 }\r\n" +
    "namespace N { interface I { p: T } enum E { B } } interface I { tail: U }");
  const result = projectCompilerProfileMembers(ts, "unicode.ts", raw);
  assert.deepEqual(result.admission, { status: "accepted", diagnostics: [] });
  assert.deepEqual(result.interfaces, projectTypeScriptInterfaceMembers(ts, "unicode.ts", raw));
  assert.deepEqual(result.enums, projectTypeScriptEnumMembers(ts, "unicode.ts", raw));
  assert.deepEqual(result.interfaces.interfaceMembers.map(({ kind }) => kind),
    ["property", "method", "call", "construct", "index", "property", "property"]);
  assert.deepEqual(result.enums.enumMembers.map(({ key }) => key.kind),
    ["identifier", "identifier", "string", "computed_string", "computed_template", "identifier"]);
  assert.equal(new Set(result.interfaces.interfaceMembers.map(({ owner }) => owner)).size, 3);
  assert.deepEqual(result.enums.enumMembers.map(({ index }) => index), [0, 1, 2, 3, 4, 0]);
});

test("the combined profile creates one syntax-only compiler input for both projections", () => {
  let sources = 0, programs = 0;
  const syntaxOnly = { ...ts,
    createSourceFile(...args) { sources++; return ts.createSourceFile(...args); },
    createProgram(...args) {
      programs++;
      return { ...ts.createProgram(...args),
        getSemanticDiagnostics() { assert.fail("Compiler-profile admission must not typecheck"); },
        getTypeChecker() { assert.fail("Compiler-profile admission must not resolve symbols"); } };
    },
  };
  const raw = Buffer.from(`${prefix} let value! = 1;`);
  assert.deepEqual(projectCompilerProfileMembers(syntaxOnly, "ordinary.ts", raw), {
    profile: "typescript-5.9.3-syntactic/1", admission: { status: "accepted", diagnostics: [] }, ...priorRecords(raw),
  });
  assert.equal(sources, 1);
  assert.equal(programs, 1);
});

test("supported empty results, unsupported source kinds, and compiler-version mismatches remain distinct", () => {
  const raw = Buffer.from("interface Empty {} enum Empty {} type Literal = { unprojected: T };");
  const empty = projectCompilerProfileMembers(ts, "empty.d.mts", raw);
  assert.deepEqual(empty.admission, { status: "accepted", diagnostics: [] });
  assert.deepEqual(empty.interfaces, { status: "accepted", diagnostics: [], interfaceMembers: [] });
  assert.deepEqual(empty.enums, { status: "accepted", diagnostics: [], enumMembers: [] });
  const unsupported = projectCompilerProfileMembers(ts, "ordinary.js", raw);
  assert.equal(unsupported.admission.status, "unsupported_source_type");
  assert.equal(unsupported.interfaces.status, "unsupported_source_type");
  assert.equal(unsupported.enums.status, "unsupported_source_type");
  assert.deepEqual(unsupported.interfaces.interfaceMembers, []);
  assert.deepEqual(unsupported.enums.enumMembers, []);
  assert.throws(() => projectCompilerProfileMembers({ ...ts, version: "next" }, "ordinary.ts", raw), /requires TypeScript 5.9.3/u);
});
