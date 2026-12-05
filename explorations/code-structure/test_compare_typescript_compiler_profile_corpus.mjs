import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import {
  compareCompilerProfileCorpus,
  preflightNativeMemberCandidate,
  projectNativeMemberCandidate,
} from "./compare_typescript_compiler_profile_corpus.mjs";

const empty = Buffer.alloc(0);
const raw = Buffer.from("interface I { a?: T; b: U; } enum E { A = 1, B }");
const interfaceRows = [
  { owner: 10, index: 0, span: [14, 20], kind: "property", optional: true, readonly: false,
    key: { kind: "identifier", span: [14, 15], raw: "a" }, typeSpan: [18, 19] },
  { owner: 10, index: 1, span: [21, 26], kind: "property", optional: false, readonly: false,
    key: { kind: "identifier", span: [21, 22], raw: "b" }, typeSpan: [24, 25] },
];
const enumRows = [
  { owner: 33, index: 0, span: [37, 42], key: { kind: "identifier", span: [37, 38], raw: "A" }, initializerSpan: [41, 42] },
  { owner: 33, index: 1, span: [44, 45], key: { kind: "identifier", span: [44, 45], raw: "B" }, initializerSpan: null },
];
const accepted = { status: "accepted", diagnostics: [] };
const emptyResults = { exact: 0, withheld: 0, disagreement: 0, native_error: 0 };
const emptyAdmission = { exact: 0, agreed_refusal: 0, disagreement: 0, native_error: 0 };
const unavailable = (status, message) => ({ status, diagnostics: [{ message }] });
const facets = (interfaces, enums) => ({
  interfaces: { ...accepted, interfaceMembers: interfaces },
  enums: { ...accepted, enumMembers: enums },
});
const observed = (interfaces = [], enums = []) => ({ admission: accepted, ...facets(interfaces, enums) });
const reference = (interfaces = [], enums = []) => ({
  ...observed(interfaces, enums), profile: "typescript-5.9.3-syntactic/1",
});

function pin(sources) {
  const hash = createHash("sha256");
  for (const [source, bytes] of sources) {
    hash.update(`${JSON.stringify(source)}\t${createHash("sha256").update(bytes).digest("hex")}\n`);
  }
  return hash.digest("hex");
}

function compare(sources, projectReference, projectCandidate, overrides = {}) {
  return compareCompilerProfileCorpus({
    paths: [...sources.keys()], pin: pin(sources), readSource: (file) => sources.get(file),
    projectReference, projectCandidate, ...overrides,
  });
}

test("pins every original byte and preserves the independent accepted-zero per-facet denominator", () => {
  const sources = new Map([["empty.ts", empty], ["enum.cts", raw], ["nested/interface.d.ts", raw]]);
  const projectReference = (file) => file === "enum.cts" ? reference([], enumRows)
    : file === "empty.ts" ? reference() : reference(interfaceRows);
  const reverseFields = (row) => Object.fromEntries(Object.entries(row).reverse());
  const result = compare(sources, projectReference, (file, bytes) => {
    assert.equal(bytes, sources.get(file));
    return file === "enum.cts" ? observed([], enumRows.map(reverseFields))
      : file === "empty.ts" ? observed() : observed(interfaceRows.map(reverseFields));
  });
  assert.equal(result.sourceManifestSha256, pin(sources));
  assert.equal(result.summary.declaredFiles, 3);
  assert.deepEqual(result.summary.results, { ...emptyResults, exact: 3 });
  assert.equal(result.summary.interfaces.reference.acceptedZeroFiles, 2);
  assert.equal(result.summary.interfaces.candidate.acceptedZeroFiles, 2);
  assert.equal(result.summary.enums.reference.acceptedZeroFiles, 2);
  assert.equal(result.summary.enums.candidate.acceptedZeroFiles, 2);
  assert.deepEqual(result.files.map(({ source, bytes }) => [source, bytes]),
    [...sources].map(([source, buffer]) => [source, buffer.length]));
  for (const item of result.files) {
    for (const facet of ["interfaces", "enums"]) {
      assert.equal(item[facet].reference.recordsSha256, item[facet].candidate.recordsSha256);
      assert.match(item[facet].reference.recordsSha256, /^[a-f0-9]{64}$/u);
    }
  }
});

test("same-count record metadata and occurrence order changes remain disagreements", () => {
  const sources = new Map([["source.tsx", raw]]);
  const changed = [interfaceRows[0], { ...interfaceRows[1], optional: true }];
  const report = compare(sources, () => reference(interfaceRows, enumRows),
    () => observed(changed, [...enumRows].reverse()));
  const [{ interfaces, enums }] = report.files;
  assert.deepEqual(report.summary.results, { ...emptyResults, disagreement: 1 });
  assert.equal(interfaces.reference.records, interfaces.candidate.records);
  assert.deepEqual(interfaces.firstDifferentRecord, {
    index: 1, reference: { record: interfaceRows[1] }, candidate: { record: changed[1] },
  });
  assert.deepEqual(enums.firstDifferentRecord, {
    index: 0, reference: { record: enumRows[0] }, candidate: { record: enumRows[1] },
  });
  assert.notEqual(interfaces.reference.recordsSha256, interfaces.candidate.recordsSha256);
});

test("common source refusals and unsupported facets never inflate exact member parity", () => {
  const sources = new Map([["refused.mts", raw], ["unsupported.ts", raw]]);
  const referenceRefusal = (status) => ({
    profile: "typescript-5.9.3-syntactic/1",
    admission: unavailable(status, "compiler diagnostic"),
    interfaces: { ...unavailable(status, "compiler diagnostic"), interfaceMembers: [] },
    enums: { ...unavailable(status, "compiler diagnostic"), enumMembers: [] },
  });
  const result = compare(sources, (file) => file === "refused.mts"
    ? referenceRefusal("syntax_rejected")
    : { ...reference([], enumRows), interfaces: {
        ...unavailable("unsupported_member", "unsupported interface accessor"), interfaceMembers: [],
      } }, (file) => file === "refused.mts" ? {
    admission: unavailable("source_refused", "native parser diagnostic"),
    interfaces: { ...unavailable("native_rejected", "native parser diagnostic"), interfaceMembers: [] },
    enums: { ...unavailable("native_rejected", "native parser diagnostic"), enumMembers: [] },
  } : { ...observed([], enumRows), interfaces: {
    ...unavailable("unsupported_member", "native unsupported member"), interfaceMembers: [],
  } });
  assert.deepEqual(result.summary.results, { ...emptyResults, withheld: 2 });
  assert.deepEqual(result.summary.admission, { ...emptyAdmission, agreed_refusal: 1, exact: 1 });
  assert.deepEqual(result.summary.enums.results, { ...emptyResults, exact: 1, withheld: 1 });
  assert.deepEqual(result.summary.interfaces.results, { ...emptyResults, withheld: 2 });
  assert.equal(result.summary.interfaces.reference.acceptedZeroFiles, 0);
  assert.equal(result.summary.interfaces.candidate.acceptedZeroFiles, 0);
});

test("raw parser acceptance stays independent of native member refusal or malformed output", () => {
  const sources = new Map([["refusal.ts", raw], ["shape.ts", raw]]);
  const report = compare(sources, () => reference(interfaceRows, enumRows), (file) =>
    file === "refusal.ts" ? { ...observed([], enumRows), interfaces: {
      ...unavailable("native_rejected", "member projection rejected a parser-admitted form"), interfaceMembers: [],
    } } : observed([42], enumRows));
  assert.deepEqual(report.summary.admission, { ...emptyAdmission, exact: 2 });
  assert.deepEqual(report.summary.results, { ...emptyResults, disagreement: 1, native_error: 1 });
  assert.deepEqual(report.summary.enums.results, { ...emptyResults, exact: 2 });
  assert.equal(report.files[0].interfaces.candidate.status, "native_rejected");
  assert.equal(report.files[1].interfaces.candidate.status, "native_error");
  assert.equal(report.files[1].interfaces.candidate.diagnostics[0].message, "Invalid native interfaces projection result");
});

test("native runner passes unchanged bytes and separates parser, interface and enum outcomes", () => {
  const calls = [];
  const probe = "/tmp/javascript-probe", file = "native.d.cts";
  const candidate = projectNativeMemberCandidate(probe, file, raw, (binary, args, options) => {
    assert.equal(binary, probe);
    assert.deepEqual(args.slice(1), ["--stdin", file]);
    assert.equal(options.input, raw);
    const [mode] = args;
    calls.push(mode);
    switch (mode) {
      case "--entities":
        return { status: 0, stdout: '{"entities":[]}', stderr: "" };
      case "--interface-members":
        return { status: 2, stdout: "", stderr: "The member projection rejected a parser-admitted form\n" };
      case "--enum-members":
        return { status: 0, stdout: JSON.stringify(facets([], enumRows).enums), stderr: "" };
      default:
        assert.fail(`Unexpected probe arm ${mode}`);
    }
  });
  assert.deepEqual(calls, ["--entities", "--interface-members", "--enum-members"]);
  assert.deepEqual(candidate, { ...observed([], enumRows),
    interfaces: { ...unavailable("native_rejected", "The member projection rejected a parser-admitted form"), interfaceMembers: [] } });
});

test("partial refusals, broken output, and process failures remain operational errors", () => {
  const probes = new Map([
    ["--entities", { status: 2, stdout: "partial", stderr: "parser diagnostic" }],
    ["--interface-members", { status: 0, stdout: "broken json", stderr: "" }],
    ["--enum-members", { status: null, stdout: "", stderr: "", error: new Error("spawn /tmp/probe ENOENT") }],
  ]);
  const outcome = projectNativeMemberCandidate("/tmp/probe", "native.ts", raw,
    (_probe, [arg]) => probes.get(arg));
  assert.equal(outcome.admission.status, "native_error");
  assert.equal(outcome.interfaces.status, "native_error");
  assert.equal(outcome.enums.status, "native_error");
  assert.equal(outcome.enums.diagnostics[0].message, "spawn <probe> ENOENT");
});

test("status-2 usage is operational failure while genuine source and facet refusals remain distinct", () => {
  const replies = new Map([
    ["--entities", { status: 2, stdout: "", stderr: 'javascript-probe: [Error { message: "Invalid syntax" }]' }],
    ["--interface-members", { status: 2, stdout: "", stderr: "javascript-probe: usage: javascript-probe SOURCE_PATH" }],
    ["--enum-members", { status: 2, stdout: "", stderr: "javascript-probe: unsupported enum member key" }],
  ]);
  const native = projectNativeMemberCandidate("/tmp/probe", "native.ts", raw,
    (_probe, [arg]) => replies.get(arg));
  assert.equal(native.admission.status, "source_refused");
  assert.equal(native.enums.status, "native_rejected");
  assert.equal(native.interfaces.status, "native_error");
  assert.equal(native.interfaces.diagnostics[0].message, "Native probe does not support --interface-members");
});

test("preflight requires the expected interface and enum records on a known valid file", () => {
  const projectReference = (file, input) => {
    assert.equal(file, "fdu-member-preflight.ts");
    assert.match(input.toString(), /^interface I \{ item: string; \}\nenum E \{ Value = 1 \}/u);
    return reference([interfaceRows[0]], [enumRows[0]]);
  };
  const replies = new Map([
    ["--entities", { status: 0, stdout: '{"entities":[]}', stderr: "" }],
    ["--interface-members", {
      status: 0, stdout: JSON.stringify(facets([interfaceRows[0]], []).interfaces), stderr: "",
    }],
    ["--enum-members", { status: 0, stdout: JSON.stringify(facets([], [enumRows[0]]).enums), stderr: "" }],
  ]);
  const projectCandidate = (file, input) => projectNativeMemberCandidate("/tmp/probe", file, input,
    (_probe, [arg]) => replies.get(arg));
  preflightNativeMemberCandidate(projectReference, projectCandidate);

  replies.set("--enum-members", { status: 0, stdout: JSON.stringify(facets([], []).enums), stderr: "" });
  assert.throws(() => preflightNativeMemberCandidate(projectReference, projectCandidate),
    /Native enums preflight did not produce the known member record/u);
  replies.set("--enum-members", { status: 2, stdout: "", stderr: "usage: javascript-probe SOURCE_PATH" });
  assert.throws(() => preflightNativeMemberCandidate(projectReference, projectCandidate),
    /Native enums preflight failed: Native probe does not support --enum-members/u);
});

test("wrong inventory, unsafe paths, duplicates, and changed bytes fail before projecting", () => {
  const sources = new Map([["file.ts", raw]]);
  const unexpected = () => assert.fail("Should verify source evidence before projection");
  assert.throws(() => compare(sources, unexpected, unexpected, { pin: "a".repeat(64) }),
    /Source inventory differs/);
  assert.throws(() => compare(sources, unexpected, unexpected, { paths: ["file.ts", "file.ts"] }),
    /sorted and unique/);
  assert.throws(() => compare(sources, unexpected, unexpected, { paths: ["..\/file.ts"] }),
    /Invalid original/);
  let reads = 0;
  assert.throws(() => compare(sources, unexpected, unexpected, {
    readSource: () => ++reads === 1 ? raw : Buffer.from("different"),
  }), /Original bytes changed/);
});

test("a difference preview stays bounded while the full record is committed to the digest", () => {
  const sources = new Map([["large.ts", raw]]);
  const makeRow = (character) => ({
    ...interfaceRows[0], key: { ...interfaceRows[0].key, raw: character.repeat(4096) },
  });
  const { interfaces } = compare(sources, () => reference([makeRow("a")]),
    () => observed([makeRow("b")])).files[0];
  const { reference: expected, candidate } = interfaces.firstDifferentRecord;
  assert.equal(expected.preview.length, 2048);
  assert.equal(candidate.preview.length, 2048);
  assert.notEqual(expected.sha256, candidate.sha256);
  assert.notEqual(interfaces.reference.recordsSha256, interfaces.candidate.recordsSha256);
});
