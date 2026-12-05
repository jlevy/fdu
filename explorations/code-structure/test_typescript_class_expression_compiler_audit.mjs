// Falsify frozen per-original admission and independent Oxc evidence after a real replay.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { admissionRegistry, assessCompilerAdmission } from "./compare_typescript_class_expression_admission.mjs";
const receipts = process.argv.slice(2);
assert.ok(receipts.length, "Usage: node test_typescript_class_expression_compiler_audit.mjs RECEIPT...");
let controls = 0;
for (const receipt of receipts) {
  const report = JSON.parse(readFileSync(receipt));
  const cohort = admissionRegistry.cohorts.find(({ name }) => name === report.cohort);
  assert.ok(cohort); assert.equal(report.status, "qualified");
  assert.equal(assessCompilerAdmission(cohort, report.files).status, "qualified");
  const changes = [
    (files) => files.pop(), (files) => files.push(files[0]),
    (files) => { files[0].sha256 = "0".repeat(64); },
    (files) => { files[0].path += ".substitute"; },
    (files) => { files[0].native = undefined; },
    (files) => { files[0].native = { status: "candidate_failed", reason: "ETIMEDOUT" }; },
    (files) => { files[0].second = { status: "source_refused" }; },
    (files) => { files[0].second = { status: "frontend_error", stage: "serialize", message: "forged" }; },
    (files) => { files[0].status = "wrong"; },
  ];
  if (report.files.length > 1) changes.push((files) => files.reverse());
  const positiveIndex = report.files.findIndex(({ reference }) => reference.census?.members > 0);
  if (positiveIndex >= 0) {
    changes.push((files) => {
      for (const peer of [files[positiveIndex].reference, files[positiveIndex].native]) {
        peer.expressions.find(({ members }) => members.length).members[0].owner++;
      }
    });
    changes.push((files) => { files[positiveIndex].native.expressions = []; });
  }
  const refusedIndex = report.files.findIndex(({ status }) => status === "source_refused");
  if (refusedIndex >= 0) {
    changes.push((files) => { files[refusedIndex].reference.diagnostics = []; });
    changes.push((files) => { files[refusedIndex].native.stderr = "worker configuration failed"; });
    changes.push((files) => { files[refusedIndex].native.stdout = "malformed payload"; });
  }
  for (const mutate of changes) {
    const files = structuredClone(report.files); mutate(files);
    assert.equal(assessCompilerAdmission(cohort, files).status, "disagreement", mutate.toString()); controls++;
  }
  const oxcOnly = structuredClone(report.files);
  oxcOnly[0].second = { status: "frontend_error", stage: "parse", name: "Error", message: "changed" };
  assert.equal(assessCompilerAdmission(cohort, oxcOnly).compilerStatus, "exact");
  assert.equal(assessCompilerAdmission(cohort, oxcOnly).oxcAuditStatus, "audit_changed"); controls++;
}
console.log(`Compiler admission: ${receipts.length} complete receipts, ${controls} changed-observation controls passed`);
