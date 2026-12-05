// Exercise audit failure paths against a freshly replayed complete original receipt.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { assessAdmissionAudit, auditOriginals } from "./audit_typescript_class_expression_members.mjs";

const [receipt, ...extra] = process.argv.slice(2);
assert.ok(receipt && !extra.length, "Usage: node test_typescript_class_expression_admission_audit.mjs AUDIT_RECEIPT");
const report = JSON.parse(readFileSync(receipt));
assert.equal(report.qualification, false);
assert.equal(report.status, "audit_matched");
assert.equal(assessAdmissionAudit(report.files).status, "audit_matched");
const divergent = (files) => files.find(({ path }) => path.endsWith("/awaitAndYieldInProperty.ts"));
const refused = (files) => files.find(({ path }) => path.endsWith("/nestedClassDeclaration.ts"));
const exact = (files) => files.find(({ status, reference }) => status === "exact" && reference.census.members > 0);
const changes = [
  (files) => files.pop(),
  (files) => files.push(files[0]),
  (files) => files.reverse(),
  (files) => { files[0].sha256 = "0".repeat(64); },
  (files) => { divergent(files).native = structuredClone(divergent(files).reference); },
  (files) => { divergent(files).reference.census.members--; },
  (files) => { divergent(files).reference.expressions[0].members[0].owner++; },
  (files) => { divergent(files).reference.expressions[0].members.pop(); },
  (files) => { divergent(files).second.status = "candidate_failed"; },
  (files) => { refused(files).native = undefined; },
  (files) => { exact(files).native.expressions[0].members[0].kind = "incorrect"; },
  (files) => { exact(files).status = "source_refused"; },
  (files) => { divergent(files).native = { status: "source_refused" }; },
  (files) => { divergent(files).native.stderr = ""; },
  (files) => { divergent(files).native.stderr = "native worker configuration failed"; },
  (files) => { divergent(files).native.stdout = "not a refusal payload"; },
  (files) => { divergent(files).second = { status: "source_refused" }; },
  (files) => { divergent(files).second.diagnostics = []; },
  (files) => { divergent(files).second.diagnostics[0] = null; },
  (files) => { refused(files).reference.diagnostics = []; },
  (files) => { refused(files).second.diagnostics = []; },
  (files) => {
    const row = exact(files);
    for (const peer of [row.reference, row.second, row.native]) {
      peer.expressions.find(({ members }) => members.length > 0).members.pop();
    }
  },
  (files) => {
    const row = exact(files);
    for (const peer of [row.reference, row.second, row.native]) {
      peer.expressions.find(({ members }) => members.length > 0).members[0].name = "forged";
    }
  },
];
for (const mutate of changes) {
  const files = structuredClone(report.files);
  mutate(files);
  assert.equal(assessAdmissionAudit(files).status, "audit_changed", mutate.toString());
}
const reformatted = structuredClone(report.files);
divergent(reformatted).second.diagnostics[0].codeframe = "<alternate rendering>";
assert.equal(assessAdmissionAudit(reformatted).status, "audit_matched");
assert.throws(() => auditOriginals(null, null, null, []), /Original audit inventory differs/);
assert.throws(() => auditOriginals(null, null, null, [{ path: "substitute.ts", raw: Buffer.from("const C=class{}") }]), /Original audit inventory differs/);
console.log(`Class-root audit: ${changes.length} changed-observation controls and 2 inventory refusals passed`);
