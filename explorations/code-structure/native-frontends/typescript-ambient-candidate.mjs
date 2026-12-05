// Experimental same-source ambient-body qualification; no production backend selection.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { extname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { classifyNativeRun } from "./entity-pair.mjs";

// Source/response limits match the existing qualification worker's transport budgets.
export const sourceLimit = 2 * 1024 * 1024;
export const outputLimit = 4 * 1024 * 1024;
export const timeoutMs = 30_000;
// The compiler child has a V8 heap budget; this is not an RSS limit.
export const compilerHeapMiB = 512;
const compilerMode = "--compiler-ambient";
const compilerPath = fileURLToPath(import.meta.url);
const require = createRequire(import.meta.url);
const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const ambientDiagnostic = 'Diagnostic \\{ severity: Error, message: "An implementation cannot be declared in ambient contexts", span: (\\d+)\\.\\.(\\d+), help: None, labels: \\[\\] \\}';
const ambientOnly = new RegExp(`^javascript-probe: \\[${ambientDiagnostic}(?:, ${ambientDiagnostic})*\\]$`, "u");
const ambientSpans = new RegExp(ambientDiagnostic, "gu");

function failure(reason) {
  return { status: "native_error", reason, diagnostics: "", entities: [] };
}

function outcome(run, sourceBytes) {
  const result = classifyNativeRun(run);
  if (result.status === "accepted" && result.entities.some(({ start, end, owner }) =>
    start >= sourceBytes || end > sourceBytes || (owner !== null && owner >= sourceBytes))) {
    return failure("entity offset exceeds original source");
  }
  return { ...result, diagnostics: run.stderr?.trim() ?? "", entities: result.entities ?? [] };
}

function retainedBodyStarts(diagnostics, raw) {
  if (!ambientOnly.test(diagnostics)) {
    return null;
  }
  const starts = [...diagnostics.matchAll(ambientSpans)].map((match) => {
    const start = Number(match[1]), end = Number(match[2]);
    return Number.isSafeInteger(start) && end === start + 1 && raw[start] === 0x7b ? start : null;
  });
  return starts.length && !starts.includes(null) ? starts : null;
}

/** Retain the original SWC outcome alongside the separately selected candidate. */
export function runAmbientCandidate(typescriptDirectory, probe, sourceName, raw, execute = spawnSync) {
  assert.ok(Buffer.isBuffer(raw), "Pass original source bytes");
  if (raw.length > sourceLimit) {
    return { route: "source-budget", rawSwc: null, candidate: failure("source exceeds qualification budget") };
  }
  const rawSwc = outcome(execute(probe, ["--swc-compiler-profile-entities", "--stdin", sourceName], {
    input: raw, encoding: "utf8", timeout: timeoutMs, maxBuffer: outputLimit, killSignal: "SIGKILL",
  }), raw.length);
  const starts = rawSwc.status === "source_refused" && extensions.has(extname(sourceName))
    ? retainedBodyStarts(rawSwc.diagnostics, raw) : null;
  if (starts === null) {
    return { route: "raw-swc", rawSwc, candidate: rawSwc };
  }
  const candidate = outcome(execute(process.execPath, [
    `--max-old-space-size=${compilerHeapMiB}`, compilerPath, compilerMode,
    typescriptDirectory, sourceName, JSON.stringify(starts),
  ], {
    input: raw, encoding: "utf8", timeout: timeoutMs, maxBuffer: outputLimit, killSignal: "SIGKILL",
  }), raw.length);
  return { route: "typescript-ambient", rawSwc, candidate };
}

function loadCompiler(directory) {
  const manifest = JSON.parse(readFileSync(resolve(directory, "package.json"), "utf8"));
  assert.equal(manifest.name, "typescript");
  assert.equal(manifest.version, "5.9.3");
  const ts = require(resolve(directory, manifest.main));
  assert.equal(ts.version, "5.9.3");
  return ts;
}

function byteBoundaries(source) {
  // The sentinel cannot be a byte offset under this candidate's source budget.
  const invalid = 0xffffffff;
  const offsets = new Uint32Array(source.length + 1).fill(invalid);
  let position = 0, bytes = 0;
  for (const scalar of source) {
    offsets[position] = bytes;
    position += scalar.length;
    bytes += Buffer.byteLength(scalar);
  }
  offsets[position] = bytes;
  return (offset) => {
    assert.ok(Number.isInteger(offset) && offset >= 0 && offset < offsets.length
      && offsets[offset] !== invalid, "Compiler offset is not an original UTF-8 boundary");
    return offsets[offset];
  };
}

function ambientFunction(ts, node, file) {
  if (!ts.isFunctionDeclaration(node) || !node.body) {
    return false;
  }
  if (file.isDeclarationFile) {
    return true;
  }
  for (let current = node; current; current = current.parent) {
    if (current.modifiers?.some((modifier) => modifier.kind === ts.SyntaxKind.DeclareKeyword)) {
      return true;
    }
  }
  return false;
}

/** Independent parent-chain projection over the compiler's original-source AST. */
function compilerProjection(ts, sourceName, raw, expectedBodyStarts) {
  assert.ok(extensions.has(extname(sourceName)), "Compiler candidate requires a TypeScript source name");
  if (!isUtf8(raw)) {
    return { diagnostics: [{ code: "invalid_utf8", message: "Source is not UTF-8" }], entities: [] };
  }
  const source = raw.toString("utf8");
  const file = ts.createSourceFile(sourceName, source, ts.ScriptTarget.Latest, true);
  const host = {
    getSourceFile: (name) => name === sourceName ? file : undefined,
    getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("Qualification candidate must not emit compiler files"); },
    getCurrentDirectory: () => "", getDirectories: () => [],
    fileExists: (name) => name === sourceName,
    readFile: (name) => name === sourceName ? source : undefined,
    getCanonicalFileName: (name) => name, useCaseSensitiveFileNames: () => true, getNewLine: () => "\n",
  };
  const program = ts.createProgram([sourceName], {
    target: ts.ScriptTarget.Latest, jsx: ts.JsxEmit.Preserve,
    allowJs: true, noLib: true, noResolve: true,
  }, host);
  const byte = byteBoundaries(source);
  const diagnostics = program.getSyntacticDiagnostics(file).map((diagnostic) => ({
    code: diagnostic.code,
    start: diagnostic.start === undefined ? null : byte(diagnostic.start),
    end: diagnostic.start === undefined ? null : byte(diagnostic.start + (diagnostic.length ?? 0)),
    message: ts.flattenDiagnosticMessageText(diagnostic.messageText, "\n"),
  }));
  if (diagnostics.length) {
    return { diagnostics, entities: [] };
  }

  const kinds = new Map([
    [ts.SyntaxKind.FunctionDeclaration, "function"], [ts.SyntaxKind.ClassDeclaration, "class"],
    [ts.SyntaxKind.InterfaceDeclaration, "interface"], [ts.SyntaxKind.TypeAliasDeclaration, "type_alias"],
    [ts.SyntaxKind.EnumDeclaration, "enum"],
  ]);
  const byNode = new Map(), bodies = new Set(), pending = [file];
  while (pending.length) {
    const node = pending.pop();
    if (ambientFunction(ts, node, file)) {
      bodies.add(byte(node.body.getStart(file)));
    }
    const kind = kinds.get(node.kind);
    if (kind && node.name && ts.isIdentifier(node.name)) {
      byNode.set(node, { kind, name: node.name.text, start: byte(node.name.getStart(file)),
        end: byte(node.name.end), owner: null });
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  assert.ok(expectedBodyStarts.length > 0 && expectedBodyStarts.every((start) => bodies.has(start)),
    "Native ambient refusal has no corresponding compiler-retained ambient function body");
  for (const [node, entity] of byNode) {
    for (let parent = node.parent; parent; parent = parent.parent) {
      if (byNode.has(parent)) {
        entity.owner = byNode.get(parent).start;
        break;
      }
    }
  }
  const entities = [...byNode.values()].sort((left, right) => left.start - right.start);
  return { diagnostics: [], entities };
}

async function readSource() {
  const chunks = [];
  let bytes = 0;
  for await (const chunk of process.stdin) {
    bytes += chunk.length;
    assert.ok(bytes <= sourceLimit, "source exceeds qualification budget");
    chunks.push(chunk);
  }
  return Buffer.concat(chunks, bytes);
}

function writeJson(value, stream = process.stdout) {
  const encoded = JSON.stringify(value) + "\n";
  assert.ok(Buffer.byteLength(encoded) <= outputLimit, "output exceeds qualification budget");
  stream.write(encoded);
}

async function main() {
  const [first, second, sourceName, starts, ...extra] = process.argv.slice(2);
  const raw = await readSource();
  if (first === compilerMode) {
    assert.ok(second && sourceName && starts && !extra.length, "Invalid compiler child arguments");
    const expectedBodyStarts = JSON.parse(starts);
    assert.ok(Array.isArray(expectedBodyStarts) && expectedBodyStarts.every(Number.isSafeInteger));
    const result = compilerProjection(loadCompiler(second), sourceName, raw, expectedBodyStarts);
    if (result.diagnostics.length) {
      writeJson(result.diagnostics, process.stderr);
      process.exitCode = 2;
    } else {
      writeJson({ entities: result.entities });
    }
    return;
  }
  assert.ok(first && second && sourceName && starts === undefined,
    "Usage: node typescript-ambient-candidate.mjs TYPESCRIPT_DIR SWC_PROBE SOURCE_NAME < ORIGINAL_SOURCE");
  const result = runAmbientCandidate(first, second, sourceName, raw);
  writeJson(result);
  process.exitCode = { accepted: 0, source_refused: 2, native_error: 1 }[result.candidate.status];
}

if (import.meta.main) {
  main().catch((error) => { console.error(error.message); process.exitCode = 1; });
}
