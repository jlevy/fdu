// Independent compiler-syntax admission, separate from the native-compatibility lane.
import assert from "node:assert/strict";
import { extname } from "node:path";
import { parseSource } from "./collect_typescript_declaration_oracle.mjs";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";
import { materializeInterfaceMemberRecords, typeScriptInterfaceMemberRecord } from "./compare_typescript_interface_members.mjs";
import { materializeEnumMemberRecords, typeScriptEnumMemberRecord } from "./compare_typescript_enum_members.mjs";

const profile = "typescript-5.9.3-syntactic/1";
const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);

function unavailable(status, diagnostics) {
  return { profile, admission: { status, diagnostics },
    interfaces: { status, diagnostics, interfaceMembers: [] },
    enums: { status, diagnostics, enumMembers: [] } };
}

function facetResult(source, records, unsupported, field, materialize) {
  if (!unsupported.length) return { status: "accepted", diagnostics: [], [field]: materialize(source, records) };
  const positions = byteOffsets(source, unsupported.flatMap(({ start, end }) => [start, end]));
  const diagnostics = unsupported.sort((left, right) => left.start - right.start).map((diagnostic) => ({
    ...diagnostic, start: positions.get(diagnostic.start), end: positions.get(diagnostic.end),
  }));
  return { status: "unsupported_member", diagnostics, [field]: [] };
}

/**
 * Parse once through the pinned isolated syntactic profile and collect both facets.
 * Checker findings and native-parser compatibility rules never change admission.
 * A supported empty facet is accepted; an unsupported member withholds only its
 * facet and carries its original byte range. Syntax rejection withholds both.
 */
export function projectCompilerProfileMembers(ts, filename, raw) {
  assert.equal(ts.version, "5.9.3", "The compiler syntax profile requires TypeScript 5.9.3");
  assert.ok(Buffer.isBuffer(raw), "Pass original UTF-8 bytes");
  if (!extensions.has(extname(filename))) {
    return unavailable("unsupported_source_type", [{ message: "Compiler member projections require TypeScript" }]);
  }
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return unavailable("syntax_rejected", diagnostics);
  const interfaces = [], enums = [], unsupportedInterfaces = [], unsupportedEnums = [];
  const unsupported = (member, message) => ({ code: "unsupported_member", message,
    start: member.getStart(sourceFile), end: member.end });
  const pending = [sourceFile];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isInterfaceDeclaration(node)) {
      for (const [index, member] of node.members.entries()) {
        const record = typeScriptInterfaceMemberRecord(ts, sourceFile, node, member, index);
        if (record) interfaces.push(record);
        else unsupportedInterfaces.push(unsupported(member, "Unsupported interface accessor or member key"));
      }
    } else if (ts.isEnumDeclaration(node)) {
      for (const [index, member] of node.members.entries()) {
        const record = typeScriptEnumMemberRecord(ts, sourceFile, node, member, index);
        if (record) enums.push(record);
        else unsupportedEnums.push(unsupported(member, "Enum keys require an identifier, string or computed literal string"));
      }
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  return { profile, admission: { status: "accepted", diagnostics: [] },
    interfaces: facetResult(source, interfaces, unsupportedInterfaces, "interfaceMembers", materializeInterfaceMemberRecords),
    enums: facetResult(source, enums, unsupportedEnums, "enumMembers", materializeEnumMemberRecords) };
}

/** Interface records under compiler syntax admission, without Oxc compatibility checks. */
export function projectCompilerProfileInterfaceMembers(ts, filename, raw) {
  return projectCompilerProfileMembers(ts, filename, raw).interfaces;
}

/** Enum records under compiler syntax admission, without Oxc compatibility checks. */
export function projectCompilerProfileEnumMembers(ts, filename, raw) {
  return projectCompilerProfileMembers(ts, filename, raw).enums;
}
