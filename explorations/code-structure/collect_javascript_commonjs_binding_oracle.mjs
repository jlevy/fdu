// Establish compiler binding evidence without resolving or loading source modules.
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import {
  byteOffsets, mapCommonJsCorpus, projectRequireCalls,
} from "./compare_javascript_commonjs_requires.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";

const nodeVersion = "v24.18.0";
const virtualFilename = "/fdu-commonjs-binding.cjs";
const header = "(function(exports, require, module, __filename, __dirname) {\n";

function checkerFor(ts, tree, wrapped) {
  const host = {
    getSourceFile: (name) => name === virtualFilename ? tree : undefined,
    getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("The binding oracle must not emit files"); },
    getCurrentDirectory: () => "",
    getDirectories: () => [],
    fileExists: (name) => name === virtualFilename,
    readFile: (name) => name === virtualFilename ? wrapped : undefined,
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
  };
  const options = { noLib: true, noResolve: true, allowJs: true, target: ts.ScriptTarget.Latest };
  return ts.createProgram([virtualFilename], options, host).getTypeChecker();
}

export function projectBindings(ts, path, raw) {
  const written = projectRequireCalls(ts, path, raw);
  if (written.status !== "accepted") return written;
  if (written.calls.length === 0) return { status: "observed", calls: [] };

  const source = raw.toString("utf8");
  // A compiler can scan a hashbang only at offset zero. In the virtual wrapper,
  // use a line comment of the same length to preserve every original anchor.
  const body = source.startsWith("#!") ? "//" + source.slice(2) : source;
  const wrapped = header + body + "\n});";
  const tree = ts.createSourceFile(virtualFilename, wrapped, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS);
  const [statement] = tree.statements;
  const expression = statement && ts.isExpressionStatement(statement) ? statement.expression : undefined;
  const wrapper = expression && ts.isParenthesizedExpression(expression) ? expression.expression : undefined;
  assert.ok(tree.statements.length === 1 && wrapper && ts.isFunctionExpression(wrapper),
    `${path}: compiler could not recover the complete virtual wrapper`);
  const parameter = wrapper.parameters[1].name;
  assert.ok(ts.isIdentifier(parameter) && parameter.text === "require");
  const checker = checkerFor(ts, tree, wrapped);
  const wrapperBinding = checker.getSymbolAtLocation(parameter);
  assert.ok(wrapperBinding, `${path}: compiler did not bind the wrapper parameter`);

  const identifiers = [];
  const pending = [wrapper.body];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isIdentifier(node) && node.text === "require") identifiers.push(node);
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  const ranges = identifiers.map((node) => {
    const start = node.getStart(tree) - header.length;
    const end = node.end - header.length;
    assert.ok(start >= 0 && end <= source.length, `${path}: identifier outside original source`);
    return [node, start, end];
  });
  const offsets = byteOffsets(source, ranges.flatMap(([, start, end]) => [start, end]));
  const nodes = new Map();
  for (const [node, start, end] of ranges) {
    const startByte = offsets.get(start);
    const endByte = offsets.get(end);
    assert.ok(!nodes.has(startByte), `${path}: multiple identifiers at one original byte`);
    nodes.set(startByte, { node, endByte });
  }

  const calls = written.calls.map((call) => {
    const identifier = nodes.get(call.callee[0]);
    assert.ok(identifier && identifier.endByte === call.callee[1],
      `${path}: no compiler identifier at original call anchor ${call.callee.join("..")}`);
    const symbol = checker.getSymbolAtLocation(identifier.node);
    const binding = symbol === wrapperBinding ? "wrapper_parameter"
      : symbol?.declarations?.length ? "local_binding" : "compiler_unqualified";
    return { ...call, binding };
  });
  return { status: "observed", calls };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, root, pin, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && root && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length,
    "Usage: node collect_javascript_commonjs_binding_oracle.mjs TYPESCRIPT_DIR SOURCE_ROOT SHA256 OUTPUT_JSON");
  assert.equal(process.version, nodeVersion, "use the pinned CommonJS syntax oracle");
  const ts = loadTypeScript(typescript);
  const { files, sourceManifestSha256 } = mapCommonJsCorpus(root, pin,
    (path, raw) => projectBindings(ts, path, raw));
  const summary = {
    files: files.length, observedFiles: 0, calls: 0,
    bindings: { wrapper_parameter: 0, local_binding: 0, compiler_unqualified: 0 }, refusals: {},
  };
  for (const file of files) {
    if (file.status !== "observed") {
      summary.refusals[file.status] = (summary.refusals[file.status] ?? 0) + 1;
      continue;
    }
    summary.observedFiles++;
    for (const call of file.calls) {
      summary.calls++;
      summary.bindings[call.binding]++;
    }
  }
  const receipt = {
    projection: "javascript-commonjs-compiler-bindings", sourceManifestSha256,
    oracle: { typescript: ts.version, node: process.version },
    scope: "Compiler declarations of written bare require calls under the CommonJS wrapper. No runtime values or imported target attribution.",
    summary, files,
  };
  writeFileAtomicSync(output, JSON.stringify(receipt, null, 2) + "\n");
  console.log(JSON.stringify(summary));
  if (!summary.calls || summary.observedFiles !== summary.files) process.exitCode = 1;
}
