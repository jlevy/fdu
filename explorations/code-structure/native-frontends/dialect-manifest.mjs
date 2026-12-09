import assert from "node:assert/strict";
import { extname } from "node:path";

const requiredCohorts = new Map([
  ["preact-jsx", { repository: "preactjs/preact", language: "javascript", witness: "jsx", extension: ".jsx" }],
  ["radix-tsx", { repository: "radix-ui/primitives", language: "typescript", witness: "tsx", extension: ".tsx" }],
  ["typescript-enums", { repository: "microsoft/TypeScript", language: "typescript", witness: "enum", extension: ".ts" }],
  ["yocto-queue-computed-members", {
    repository: "sindresorhus/yocto-queue", language: "javascript", witness: "computed_members",
    extension: ".js", wholeFile: "index.js",
  }],
  ["vscode-computed-members", {
    repository: "microsoft/vscode", language: "typescript", witness: "computed_members",
    extension: ".ts", wholeFile: "src/vs/base/common/history.ts", additionalWitnesses: { parameter_properties: 3 },
  }],
]);

export function validateDialectManifest(manifest) {
  assert.equal(manifest.schema, 1);
  assert.ok(Array.isArray(manifest.cohorts), "Dialect manifest must contain a cohort list");
  const names = new Set();
  for (const cohort of manifest.cohorts) {
    const { name, files } = cohort;
    const required = requiredCohorts.get(name);
    assert.ok(required, `Unexpected dialect cohort: ${name}`);
    assert.ok(!names.has(name), `Duplicate dialect cohort: ${name}`);
    names.add(name);
    assert.equal(cohort.repository, required.repository, `${name}: wrong upstream repository`);
    assert.equal(cohort.language, required.language, `${name}: wrong parser language`);
    assert.equal(cohort.witness, required.witness, `${name}: required ${required.witness} coverage marker`);
    assert.deepEqual(cohort.additionalWitnesses ?? {}, required.additionalWitnesses ?? {}, `${name}: wrong additional coverage markers`);
    assert.match(cohort.commit, /^[a-f0-9]{40}$/u, `${name}: expected a pinned Git commit`);
    assert.match(cohort.sourceManifestSha256, /^[a-f0-9]{64}$/u, `${name}: expected a pinned inventory digest`);
    assert.ok(Array.isArray(files) && files.length > 0, `${name}: required nonempty source inventory`);

    const paths = new Set();
    for (const { path } of files) {
      const parts = path.split("/");
      assert.ok(parts.every((part) => /^[\w.-]+$/u.test(part) && part !== "." && part !== ".."), path);
      assert.equal(extname(path), required.extension, `${name}: ${path} is outside the ${required.extension} dialect`);
      assert.ok(!paths.has(path), `${name}: duplicate source path ${path}`);
      paths.add(path);
    }
    if (required.wholeFile) {
      assert.deepEqual([...paths], [required.wholeFile], `${name}: wrong required whole file`);
    }
  }
  for (const name of requiredCohorts.keys()) {
    assert.ok(names.has(name), `Missing required dialect cohort: ${name}`);
  }
}

export function requireDialectWitness(cohort, count, witness = cohort.witness) {
  assert.ok(Number.isSafeInteger(count) && count > 0, `${cohort.name}: missing ${witness} syntax witness`);
  const expected = cohort.additionalWitnesses?.[witness];
  if (expected !== undefined) assert.equal(count, expected, `${cohort.name}: wrong ${witness} count`);
}
