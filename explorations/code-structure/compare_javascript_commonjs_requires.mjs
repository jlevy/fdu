// Compare written require calls without running CommonJS modules.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { extname, join, posix, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { compileFunction } from "node:vm";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";

const extensions = new Set([".js", ".cjs"]);
const wrapperParameters = ["exports", "require", "module", "__filename", "__dirname"];
const nodeVersion = "v24.18.0";
const legacyLiteralDiagnostics = new Set([1121, 1487, 1488, 1489]);

export function byteOffsets(source, positions) {
  const ordered = [...new Set(positions)].sort((left, right) => left - right);
  let previous = 0;
  let bytes = 0;
  const byteAt = new Map();
  for (const position of ordered) {
    bytes += Buffer.byteLength(source.slice(previous, position));
    byteAt.set(position, bytes);
    previous = position;
  }
  return byteAt;
}

function convertSpansToBytes(source, calls) {
  const ranges = [];
  for (const call of calls) {
    ranges.push(call.call, call.callee);
    if (call.request.span) ranges.push(call.request.span);
  }
  const byteAt = byteOffsets(source, ranges.flat());
  for (const range of ranges) {
    range[0] = byteAt.get(range[0]);
    range[1] = byteAt.get(range[1]);
  }
}

export function projectRequireCalls(ts, path, raw) {
  if (!extensions.has(extname(path)) || !isUtf8(raw)) {
    return { status: "source_refused", reason: "expected UTF-8 CommonJS source" };
  }
  const source = raw.toString("utf8");
  try {
    // Admission uses the CommonJS wrapper's grammar. Compiling the function
    // settles lexical early errors without evaluating the body or any import.
    compileFunction(source, wrapperParameters, { filename: path });
  } catch (error) {
    if (!(error instanceof SyntaxError)) throw error;
    return { status: "source_refused", reason: error.message };
  }
  const tree = ts.createSourceFile(path, source, ts.ScriptTarget.Latest, false, ts.ScriptKind.JS);
  // TypeScript diagnoses legacy escapes and numeric literals even when their
  // grammar is valid in the sloppy CommonJS body Node just admitted.
  if (tree.parseDiagnostics.some(({ code }) => !legacyLiteralDiagnostics.has(code))) {
    return { status: "oracle_refused", reason: "TypeScript did not parse Node-admitted source" };
  }

  const span = (node) => [node.getStart(tree), node.end];
  const unwrap = (node) => {
    while (ts.isParenthesizedExpression(node)) node = node.expression;
    return node;
  };
  function request(argument) {
    if (!argument) return { kind: "missing" };
    if (ts.isSpreadElement(argument)) return { kind: "spread", span: span(argument) };
    const expression = unwrap(argument);
    const range = span(expression);
    if (!ts.isStringLiteral(expression)) return { kind: "expression", span: range };
    return {
      kind: "quoted", span: range,
      raw: source.slice(...range), specifier: expression.text,
    };
  }
  const calls = [];
  const pending = [tree];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isCallExpression(node)) {
      const callee = unwrap(node.expression);
      if (ts.isIdentifier(callee) && callee.text === "require") {
        calls.push({
          call: span(node), callee: span(callee), optional: node.questionDotToken !== undefined,
          arguments: node.arguments.length, request: request(node.arguments[0]),
        });
      }
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  calls.sort((left, right) => left.call[0] - right.call[0] || left.call[1] - right.call[1]);
  convertSpansToBytes(source, calls);
  return { status: "accepted", calls };
}

export function compareSource(ts, candidate, path, raw) {
  const reference = projectRequireCalls(ts, path, raw);
  if (reference.status !== "accepted") return reference;
  const result = spawnSync(candidate, ["--commonjs-requires", "--stdin", path], {
    input: raw, encoding: "utf8", maxBuffer: 16 * 1024 * 1024, timeout: 30_000,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    return {
      status: "candidate_refused", reason: result.stderr || result.signal,
      expectedCalls: reference.calls.length,
    };
  }
  const observed = JSON.parse(result.stdout);
  return isDeepStrictEqual(observed, reference.calls)
    ? { status: "exact", calls: observed }
    : { status: "mismatch", reference: reference.calls, candidate: observed };
}

function sourceFiles(root) {
  const files = [];
  const pending = [""];
  while (pending.length) {
    const directory = pending.pop();
    for (const entry of readdirSync(join(root, directory), { withFileTypes: true })) {
      const path = posix.join(directory, entry.name);
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && extensions.has(extname(entry.name))) files.push(path);
    }
  }
  return files.sort();
}

export function mapCommonJsCorpus(root, pin, projectFile) {
  const paths = sourceFiles(root);
  assert.ok(paths.length, "No CommonJS filenames in the supplied inventory");
  const manifest = createHash("sha256");
  const files = paths.map((path) => {
    const raw = readFileSync(join(root, path));
    const sha256 = createHash("sha256").update(raw).digest("hex");
    manifest.update(`${JSON.stringify(path)}\t${sha256}\n`);
    return { path, bytes: raw.length, sha256, ...projectFile(path, raw) };
  });
  const sourceManifestSha256 = manifest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "CommonJS source inventory differs");
  return { sourceManifestSha256, files };
}

function compareCorpus(ts, candidate, root, pin) {
  const { sourceManifestSha256, files } = mapCommonJsCorpus(root, pin,
    (path, raw) => compareSource(ts, candidate, path, raw));
  const summary = {
    files: files.length, exactFiles: 0, filesWithCalls: 0, calls: 0,
    arguments: { quoted: 0, expression: 0, spread: 0, missing: 0 },
    optional: 0, multipleArguments: 0, failures: {},
  };
  for (const file of files) {
    if (file.status !== "exact") {
      summary.failures[file.status] = (summary.failures[file.status] ?? 0) + 1;
      continue;
    }
    summary.exactFiles++;
    if (file.calls.length) summary.filesWithCalls++;
    for (const call of file.calls) {
      summary.calls++;
      summary.arguments[call.request.kind]++;
      if (call.optional) summary.optional++;
      if (call.arguments > 1) summary.multipleArguments++;
    }
  }
  const candidateSha256 = createHash("sha256").update(readFileSync(candidate)).digest("hex");
  return {
    projection: "javascript-commonjs-written-requires",
    oracle: { typescript: ts.version, node: process.version },
    candidateSha256, sourceManifestSha256,
    scope: {
      admission: "UTF-8 .js or .cjs explicitly supplied as CommonJS and compiled without running the Node wrapper body",
      calls: "call expressions whose authored callee is the bare identifier require, with optional parentheses",
      requests: "classify the first argument and retain the original range and decoded spelling for quoted strings",
      binding: "unqualified; a written require call can refer to a local or reassigned function",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, candidate, root, pin, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && candidate && root && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length,
    "Usage: node compare_javascript_commonjs_requires.mjs TYPESCRIPT_DIR PROBE SOURCE_ROOT SHA256 OUTPUT_JSON");
  assert.equal(process.version, nodeVersion, "use the pinned CommonJS syntax oracle");
  const report = compareCorpus(loadTypeScript(typescript), resolve(candidate), root, pin);
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary));
  if (!report.summary.calls || report.summary.exactFiles !== report.summary.files) process.exitCode = 1;
}
