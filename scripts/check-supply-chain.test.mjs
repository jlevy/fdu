import assert from "node:assert/strict";
import test from "node:test";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";

import {
  assertAged,
  assertEqualProvenance,
  fetchWithRetry,
  parseActionUses,
  parseCargoLock,
  parseNpmLock,
  parseNpmVendored,
  parseUvLock,
  RUST_CACHE_REVISION,
  RUST_CACHE_SAVE_IF,
  rustManifestUrl,
  selectGithubToken,
  validateBootstrapPin,
  validateCargoToolPins,
  validateDownloadScripts,
  validateExceptions,
  validateFirstParty,
  validateRustToolchainPins,
  validatePolicy,
  validateVendoredNpm,
  verifyVendoredGitlink,
  selectShellFiles,
  shellFilesUnder,
  validateSupplyChainTestLists,
  validateWorkflowSecurity,
  verifyRustToolchains,
} from "./check-supply-chain.mjs";

const NOW = new Date("2026-08-09T12:00:00Z");

test("fresh and undated releases fail closed", () => {
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "cargo", name: "example", version: "1.0.0", publishedAt: "2026-08-01T00:00:00Z" },
        NOW,
        14,
        [],
      ),
    /has not cleared the 14-day cool-off/,
  );
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "npm", name: "example", version: "1.0.0", publishedAt: undefined },
        NOW,
        14,
        [],
      ),
    /missing a valid publication time/,
  );
});

test("only a complete, matching, unexpired exception bypasses release age", () => {
  const exception = {
    id: "first-party-example",
    ecosystem: "npm",
    name: "example",
    version: "1.0.0",
    reason: "First-party tool pinned to the reviewed release.",
    approvedBy: "Repository maintainers in AGENTS.md",
    approvedAt: "2026-08-01T00:00:00Z",
    expiresAt: "2026-08-15T00:00:00Z",
    followUp: "Remove the exception after the release clears the normal cool-off.",
  };

  validateExceptions([exception]);
  assert.doesNotThrow(() =>
    assertAged(
      { ecosystem: "npm", name: "example", version: "1.0.0", publishedAt: "2026-08-01T00:00:00Z" },
      NOW,
      14,
      [exception],
    ),
  );
  assert.throws(() => validateExceptions([{ ...exception, followUp: "" }]), /followUp/);
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "npm", name: "example", version: "2.0.0", publishedAt: "2026-08-01T00:00:00Z" },
        NOW,
        14,
        [exception],
      ),
    /has not cleared/,
  );
});

test("provenance mismatch is never an age exception", () => {
  assert.throws(
    () => assertEqualProvenance("crate checksum", "sha256:expected", "sha256:actual"),
    /crate checksum mismatch/,
  );
});

test("provenance requests retry only transient failures", async () => {
  const statuses = [503, 429, 200];
  const attempts = [];
  const response = await fetchWithRetry(
    "https://example.invalid/provenance",
    {},
    async () => {
      const status = statuses.shift();
      attempts.push(status);
      return { ok: status === 200, status };
    },
    async () => {},
  );
  assert.equal(response.status, 200);
  assert.deepEqual(attempts, [503, 429, 200]);

  await assert.rejects(
    () =>
      fetchWithRetry(
        "https://example.invalid/missing",
        {},
        async () => ({ ok: false, status: 404 }),
        async () => {},
      ),
    /failed \(404\)/,
  );
});

test("GitHub provenance prefers explicit tokens and supports local gh credentials", () => {
  assert.equal(
    selectGithubToken({ GITHUB_TOKEN: " workflow-token ", GH_TOKEN: "gh-token" }, "local-token"),
    "workflow-token",
  );
  assert.equal(selectGithubToken({ GH_TOKEN: " gh-token " }, "local-token"), "gh-token");
  assert.equal(selectGithubToken({}, " local-token\n"), "local-token");
  assert.equal(selectGithubToken({}, ""), undefined);
});

test("every shell downloader is explicitly inventoried", () => {
  const files = [
    { path: "scripts/reviewed.sh", text: "curl https://example.invalid/tool" },
    { path: "scripts/local.sh", text: "cargo test" },
  ];
  assert.doesNotThrow(() => validateDownloadScripts(files, new Set(["scripts/reviewed.sh"])));
  assert.throws(() => validateDownloadScripts(files, new Set()), /absent from the bootstrap inventory/);
});

test("only shell scripts are selected from a git listing", () => {
  assert.deepEqual(selectShellFiles("scripts/a.sh\0scripts/b.mjs\0.claude/hooks/c.sh\0"), [
    "scripts/a.sh",
    ".claude/hooks/c.sh",
  ]);
  assert.deepEqual(selectShellFiles(""), []);
});

// A git worktree under `.claude/worktrees/` is where Claude Code puts one by default, so
// this is the ordinary state of an agent host rather than an exotic layout. Its files are
// untracked here and belong to another checkout, so they can never be inventoried: a
// filesystem walk made the gate permanently unrunnable and blamed a hook for it. Build a
// real nested worktree rather than a fake `.git` entry, because the bug was git's own
// notion of tracking, not a name.
test("a nested worktree's untracked downloader is outside the scanned set", async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), "fdu-supply-chain-"));
  const git = (...args) =>
    execFileSync("git", ["-c", "user.email=t@example.invalid", "-c", "user.name=T", ...args], {
      cwd: root,
      encoding: "utf8",
      stdio: "pipe",
    });
  try {
    git("init", "-b", "main");
    await mkdir(path.join(root, "scripts"), { recursive: true });
    await writeFile(path.join(root, "scripts", "reviewed.sh"), "curl https://example.invalid/tool\n");
    git("add", "scripts/reviewed.sh");
    git("commit", "-m", "seed");

    git("worktree", "add", "--detach", path.join(".claude", "worktrees", "agent-a0cd8952"), "HEAD");
    const nestedHooks = path.join(root, ".claude", "worktrees", "agent-a0cd8952", ".claude", "hooks");
    await mkdir(nestedHooks, { recursive: true });
    await writeFile(path.join(nestedHooks, "tbd-closing-reminder.sh"), "npx some-tool\n");

    const files = await shellFilesUnder(root, [".claude", ".codex", "scripts"]);
    const paths = files.map((file) => file.path);

    assert.deepEqual(paths, ["scripts/reviewed.sh"]);
    // The inventory can only ever name tracked files, so the real assertion is that this
    // does not fail — which is what `make check` could not get past.
    assert.doesNotThrow(() => validateDownloadScripts(files, new Set(["scripts/reviewed.sh"])));
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("GitHub actions must use an exact commit", () => {
  assert.throws(
    () => parseActionUses([{ path: ".github/workflows/ci.yml", text: "- uses: actions/checkout@v6\n" }]),
    /must pin an exact 40-character commit/,
  );
  assert.deepEqual(
    parseActionUses([
      {
        path: ".github/workflows/ci.yml",
        text: "- uses: actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803\n",
      },
    ]),
    [
      {
        path: ".github/workflows/ci.yml",
        repository: "actions/checkout",
        revision: "d23441a48e516b6c34aea4fa41551a30e30af803",
      },
    ],
  );
});

test("pull-request workflows use least privilege and gate all executable jobs", () => {
  const revision = "d23441a48e516b6c34aea4fa41551a30e30af803";
  const valid = `name: CI
on:
  pull_request:
permissions:
  contents: read
jobs:
  supply-chain:
    runs-on: ubuntu-latest
    timeout-minutes: 10 # p95 0.7 min
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
      - run: node --test scripts/check-supply-chain.test.mjs
      - run: node scripts/check-supply-chain.mjs
        env:
          GITHUB_TOKEN: \${{ github.token }}
  test:
    needs: supply-chain
    runs-on: ubuntu-latest
    timeout-minutes: 35
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
      - run: npm ci --ignore-scripts
`;
  assert.doesNotThrow(() =>
    validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: valid }]),
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        { path: ".github/workflows/ci.yml", text: valid.replace("contents: read", "contents: write") },
      ]),
    /grant only contents: read/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        {
          path: ".github/workflows/ci.yml",
          text: valid.replace("persist-credentials: false", "persist-credentials: true"),
        },
      ]),
    /persist-credentials: false/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        { path: ".github/workflows/ci.yml", text: valid.replace("npm ci --ignore-scripts", "npm ci\n        cache: npm") },
      ]),
    /cache writes are forbidden/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        {
          path: ".github/workflows/ci.yml",
          text: valid.replace("          GITHUB_TOKEN: \${{ github.token }}\n", ""),
        },
      ]),
    /must authenticate with the least-privilege workflow token/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        {
          path: ".github/workflows/ci.yml",
          text: valid.replace("      - run: npm ci", `      - uses: actions/cache@${revision}\n      - run: npm ci`),
        },
      ]),
    /cache writes are forbidden/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        {
          path: ".github/workflows/ci.yml",
          text: valid.replace(
            "      - run: npm ci",
            `      - uses: astral-sh/setup-uv@${revision}\n        with:\n          enable-cache: true\n      - run: npm ci`,
          ),
        },
      ]),
    /cache writes are forbidden/,
  );
  // Every job carries a timeout, so a hang fails in minutes rather than holding a runner
  // for GitHub's six-hour default. A step's timeout is not the job's.
  const untimed = valid.replace("    timeout-minutes: 35\n", "");
  assert.throws(
    () => validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: untimed }]),
    /job test must set a timeout-minutes/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        {
          path: ".github/workflows/ci.yml",
          text: untimed.replace(
            "      - run: npm ci --ignore-scripts",
            "      - run: npm ci --ignore-scripts\n        timeout-minutes: 5",
          ),
        },
      ]),
    /job test must set a timeout-minutes/,
  );
  for (const value of ["0", "${{ inputs.minutes }}", "ten"]) {
    assert.throws(
      () =>
        validateWorkflowSecurity([
          { path: ".github/workflows/ci.yml", text: valid.replace("timeout-minutes: 35", `timeout-minutes: ${value}`) },
        ]),
      /job test must set a timeout-minutes/,
      value,
    );
  }
  // A job whose header the reader cannot name would escape every per-job rule.
  assert.throws(
    () =>
      validateWorkflowSecurity([
        { path: ".github/workflows/ci.yml", text: valid.replace("\n  test:\n", '\n  "test":\n') },
      ]),
    /write each job's name unquoted/,
  );
  // Multi-line `run: |` and `run: >` blocks and named `run:` steps must also disable
  // npm lifecycle scripts, and a trailing comment cannot satisfy `--ignore-scripts`.
  assert.doesNotThrow(() =>
    validateWorkflowSecurity([
      {
        path: ".github/workflows/ci.yml",
        text: valid.replace(
          "      - run: npm ci --ignore-scripts",
          "      - name: Install references\n        run: |\n          set -euo pipefail\n          npm ci --ignore-scripts --prefix references",
        ),
      },
    ]),
  );
  assert.doesNotThrow(() =>
    validateWorkflowSecurity([
      {
        path: ".github/workflows/ci.yml",
        text: valid.replace(
          "      - run: npm ci --ignore-scripts",
          "      - name: Install folded\n        run: >\n          npm ci\n          --ignore-scripts\n          --prefix references",
        ),
      },
    ]),
  );
  for (const [label, replacement] of Object.entries({
    "multi-line run: | without --ignore-scripts":
      "      - name: Install references\n        run: |\n          set -euo pipefail\n          npm ci --prefix references",
    "multi-line run: |- without --ignore-scripts":
      "      - name: Install references\n        run: |-\n          npm ci --prefix references",
    "multi-line run: > without --ignore-scripts":
      "      - name: Install folded\n        run: >\n          npm ci\n          --prefix references",
    "named single-line run without --ignore-scripts":
      "      - name: Install\n        run: npm ci",
    "chained command where one npm ci omits --ignore-scripts":
      "      - name: Chained\n        run: |\n          npm ci --prefix a && npm ci --ignore-scripts --prefix b",
    "commented-out --ignore-scripts":
      "      - name: Commented flag\n        run: |\n          npm ci # --ignore-scripts",
    "comment ending with backslash before npm ci":
      "      - name: Backslash comment\n        run: |\n          # harmless comment \\\n          npm ci --prefix references",
    "folded run: > blank line separating npm ci from later --ignore-scripts":
      "      - name: Folded blank line\n        run: >\n          npm ci\n\n          echo --ignore-scripts",
    "indentation-before-chomping |2- header with chained npm ci":
      "      - name: Indent chomp\n        run: |2-\n          npm ci --prefix a && echo --ignore-scripts",
    "indentation-before-chomping >2- header":
      "      - name: Folded indent chomp\n        run: >2-\n          npm ci\n          --prefix references",
    "global flag before ci subcommand":
      "      - name: Global flag\n        run: npm --prefix references ci",
    "npm clean-install alias":
      "      - name: Alias clean-install\n        run: npm clean-install",
    "npm ic alias":
      "      - name: Alias ic\n        run: npm ic",
    "npm cit alias":
      "      - name: Alias cit\n        run: npm cit",
    "--no-ignore-scripts override":
      "      - name: Override false\n        run: npm ci --ignore-scripts --no-ignore-scripts",
    "--ignore-scripts=false override":
      "      - name: Explicit false\n        run: npm ci --ignore-scripts=false",
  })) {
    assert.throws(
      () =>
        validateWorkflowSecurity([
          {
            path: ".github/workflows/ci.yml",
            text: valid.replace("      - run: npm ci --ignore-scripts", replacement),
          },
        ]),
      /npm ci must explicitly disable lifecycle scripts/,
      label,
    );
  }
});

// Minimal pull-request workflow carrying a single `run:` command in the test job.
const npmCommandWorkflow = (command) => {
  const revision = "d23441a48e516b6c34aea4fa41551a30e30af803";
  return `name: CI
on:
  pull_request:
permissions:
  contents: read
jobs:
  supply-chain:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
      - run: node --test scripts/check-supply-chain.test.mjs
      - run: node scripts/check-supply-chain.mjs
        env:
          GITHUB_TOKEN: \${{ github.token }}
  test:
    needs: supply-chain
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
      - name: Run npm command
        run: |
          ${command}
`;
};

const checkNpmCommand = (command) => () =>
  validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: npmCommandWorkflow(command) }]);

test("npm ci policy accepts reviewed CI invocations and legitimate option boundaries", () => {
  for (const [label, command] of Object.entries({
    "plain npm ci --ignore-scripts": "npm ci --ignore-scripts",
    "npm ci with --no-audit and quoted --prefix (references)":
      'npm ci --ignore-scripts --no-audit --prefix "$tools/references"',
    "npm ci with --no-audit and quoted --prefix (aligned)":
      'npm ci --ignore-scripts --no-audit --prefix "$aligned"',
    "npm ci with explicit --ignore-scripts=true": "npm ci --ignore-scripts=true",
    "npm ci with reviewed CI boolean and zero-arg flags":
      "npm ci --ignore-scripts --no-fund --audit=false --fund=false --prefer-offline --offline --silent --quiet --verbose",
    "npm ci with --no-ignore-scripts positional after -- terminator":
      "npm ci --ignore-scripts -- --no-ignore-scripts",
    "npm ci with --no-ignore-scripts safely bound as --prefix value":
      "npm ci --ignore-scripts --prefix --no-ignore-scripts",
    "npm ci with inline --prefix=--no-ignore-scripts":
      "npm ci --ignore-scripts --prefix=--no-ignore-scripts",
    "non-ci npm run build": "npm run build",
    "non-ci npm run ci": "npm run ci",
    "non-ci npm audit --omit=dev": "npm audit --omit=dev",
    "non-ci npm audit --omit=dev --audit-level=moderate":
      "npm audit --omit=dev --audit-level=moderate",
    "non-ci npm audit with --prefix":
      'npm audit --audit-level=moderate --prefix "$tools/references"',
  })) {
    assert.doesNotThrow(checkNpmCommand(command), label);
  }
});

test("npm ci policy rejects terminator bypasses", () => {
  for (const command of [
    "npm -- ci",
    "npm --- ci",
    "npm -C -- ci",
    "npm --prefix -- ci",
    "npm --prefix=-- ci",
    "npm ci -- --ignore-scripts",
    "npm ci --- --ignore-scripts",
    "npm ci --prefix -- --ignore-scripts",
    "npm ci --prefix --- --ignore-scripts",
    "npm ci --prefix=-- --ignore-scripts",
    "npm ci --no-audit=-- --ignore-scripts",
    "npm ci --ignore-scripts --no-ignore-scripts=--",
    "npm ci --no-audit=--no-audit=-- --no-audit --ignore-scripts",
  ]) {
    assert.throws(
      checkNpmCommand(command),
      /npm ci must explicitly disable lifecycle scripts/,
      command,
    );
  }
});

test("npm ci policy fails closed on value-swallowing and pre-subcommand unrecognized flags", () => {
  for (const command of [
    "npm ci --prefix --ignore-scripts",
    "npm ci --loglevel --ignore-scripts",
    "npm ci --loglevel --ignore-scripts=true",
    "npm ci --omit --ignore-scripts",
    "npm ci --script-shell --ignore-scripts",
    "npm ci -L --ignore-scripts",
    "npm ci -sC --ignore-scripts",
    "npm --loglevel warn ci",
    "npm --registry https://registry.npmjs.org ci",
    "npm --omit dev ci",
    "npm -L project ci",
    "npm -sC /tmp ci",
    "npm --loglevel --prefix ci",
    "npm ci --ignore-scripts --loglevel --prefix --no-ignore-scripts",
    "npm --no-audit=ci",
    "npm ci --ignore-scripts --no-audit=--no-ignore-scripts",
    "npm ci --no-audit=--prefix --ignore-scripts",
    "npm --no-audit=--prefix /tmp ci",
    "npm --no-audit=--no-audit=ci",
    "npm --no-ignore-scripts=--no-audit=ci",
    "npm --silent=--no-audit=ci",
    "npm ci --ignore-scripts --no-audit=--no-audit=--no-ignore-scripts",
    "npm ci --cafile=--ignore-scripts",
    "npm ci --ignore-scripts --cafile=--no-ignore-scripts",
    "npm ci --ignore-scripts --registry --prefix=-- --no-ignore-scripts",
    "npm ci --ignore-scripts --registry -C=-- --no-ignore-scripts",
    "npm ci --ignore-scripts --registry --no-audit=-- --no-ignore-scripts",
    "npm ci --ignore-scripts --registry --silent=-- --no-ignore-scripts",
    "npm --registry -C=-- --silent=ci",
    "npm ci --ignore-scripts --json=--prefix --prefix=-- --no-ignore-scripts",
    "npm --registry --silent=--prefix ci",
    "npm --registry --no-audit=--prefix ci",
    "npm ci --ignore-scripts --registry --no-audit=--prefix --no-ignore-scripts",
    "npm ci --ignore-scripts --registry --no-audit=--no-audit=-- --no-ignore-scripts",
    "npm ci --registry --no-audit=--ignore-scripts",
    "npm ci --registry --silent=--prefix --ignore-scripts",
    "npm ci --json=-- --ignore-scripts",
    "npm ci --registry=-- --ignore-scripts",
    "npm ci --json -- --ignore-scripts",
    "npm ci --registry -- --ignore-scripts",
    "npm ci --json --prefix=-- --ignore-scripts",
    "npm ci --json -C=-- --ignore-scripts",
    "npm ci --json --no-audit=-- --ignore-scripts",
    "npm ci --json --silent=-- --ignore-scripts",
    "npm --json=-- ci --ignore-scripts",
  ]) {
    assert.throws(
      checkNpmCommand(command),
      /npm ci must explicitly disable lifecycle scripts/,
      command,
    );
  }
});

test("npm ci policy rejects nopt boolean and negation bypasses", () => {
  for (const command of [
    "npm ci --ignore-scripts false",
    "npm ci --ignore-scripts --ignore-scripts false",
    "npm --ignore-scripts false ci",
    "npm ci --ignore-scripts --no-ignore-scripts",
    "npm ci --ignore-scripts --no-ignore-scripts=true",
    "npm ci --ignore-scripts --no-ignore-script",
    "npm ci --ignore-scripts --no-ignore-s",
    "npm ci --ignore-scripts --no-ig",
    "npm ci --ignore-scripts --ignore-s=false",
    "npm ci --ignore-scripts --ignore-script=false",
    "npm ci --ignore-scripts --NO-ignore-scripts",
    "npm ci --ignore-scripts -no-ignore-scripts",
    "npm ci --ignore-scripts ---no-ignore-scripts",
    "npm ci --ignore-scripts --no-no-no-ignore-scripts",
  ]) {
    assert.throws(
      checkNpmCommand(command),
      /npm ci must explicitly disable lifecycle scripts/,
      command,
    );
  }
});

test("npm ci policy rejects aliases, camelCase/prefix spellings, quoting, paths, and subshells", () => {
  for (const command of [
    "npm install-ci-test",
    "npm sit",
    "npm si",
    "npm isntall-clean",
    "npm cleanInstall",
    "npm installCiTest",
    "npm install-cl",
    "npm install-ci",
    "npm clean-install-t",
    'npm "ci"',
    'npm --prefix "a b" ci',
    "(npm ci)",
    "$(npm ci)",
    'echo "$(npm ci)"',
    "/usr/bin/npm ci",
    'npm ci --ignore-scripts "--no-ignore-scripts"',
    'npm "ci',
    'npm ci --ignore-scripts --prefix "unclosed',
    "npm $'ci'",
    "npm $'c\\x69'",
    "npm $'\\143\\151'",
    'npm $"ci"',
    "npm ci --ignore-scripts $'--no-ignore-scripts'",
    "npm ci --ignore-scripts $'--no-\\x69gnore-scripts'",
    'npm ci --ignore-scripts $"--no-ignore-scripts"',
    "npm $'ci",
    "npm c\\\n          i",
    "n\\\n          pm ci",
    "npm ci --ignore-scripts --no-i\\\n          gnore-scripts",
  ]) {
    assert.throws(
      checkNpmCommand(command),
      /npm ci must explicitly disable lifecycle scripts/,
      command,
    );
  }
  // Single-line YAML double-quoted `run:` with escapes fails closed rather than letting
  // outer YAML quotes fuse `npm` and `ci` into a single shell word.
  const escapedSingleLine = npmCommandWorkflow("npm ci --ignore-scripts").replace(
    "      - name: Run npm command\n        run: |\n          npm ci --ignore-scripts",
    '      - run: "npm \\"ci\\""',
  );
  assert.throws(
    () => validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: escapedSingleLine }]),
    /npm ci must explicitly disable lifecycle scripts/,
  );
});

// A pull-request workflow whose test job runs `step` before its build.
const rustCacheWorkflow = (step) => `name: CI
on:
  push:
    branches: [main]
  pull_request:
permissions:
  contents: read
jobs:
  supply-chain:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - run: node --test scripts/check-supply-chain.test.mjs
      - run: node scripts/check-supply-chain.mjs
        env:
          GITHUB_TOKEN: \${{ github.token }}
  test:
    needs: supply-chain
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
${step}
      - run: cargo test --locked
`;
const checkRustCache = (step) => () =>
  validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: rustCacheWorkflow(step) }]);
// A Rust cache step at the reviewed revision with these `with:` lines.
const rustCacheStep = (inputs) =>
  [`      - uses: Swatinem/rust-cache@${RUST_CACHE_REVISION} # v2.9.3`, "        with:"]
    .concat(inputs.map((line) => `          ${line}`))
    .join("\n");
const SAVE_IF_LINE = `save-if: ${RUST_CACHE_SAVE_IF}`;

test("a Rust cache in a pull-request workflow restores only what a push to main saved", () => {
  const revision = RUST_CACHE_REVISION;
  const check = checkRustCache;
  const cache = rustCacheStep;
  const saveIf = SAVE_IF_LINE;

  assert.doesNotThrow(check(cache([saveIf, 'cache-bin: "false"'])));
  // A key that separates matrix legs, and the step written with its name first.
  assert.doesNotThrow(check(cache(["key: python-${{ matrix.python }}", saveIf, "cache-bin: false"])));
  assert.doesNotThrow(
    check(
      [
        "      - name: Restore dependency builds",
        `        uses: Swatinem/rust-cache@${revision}`,
        "        with:",
        `          ${saveIf}`,
        '          cache-bin: "false"',
      ].join("\n"),
    ),
  );

  // The action's default saves on every run, pull requests included.
  assert.throws(check(cache(['cache-bin: "false"'])), /must save only on a push to main/);
  assert.throws(check(cache(["save-if: true", 'cache-bin: "false"'])), /must save only on a push to main/);
  // A ref test alone admits pull_request_target, whose ref is the base branch.
  assert.throws(
    check(cache(["save-if: ${{ github.ref == 'refs/heads/main' }}", 'cache-bin: "false"'])),
    /must save only on a push to main/,
  );
  // Another step's input does not count for this one.
  assert.throws(
    check(
      [`      - uses: actions/setup-node@${revision}`, "        with:", `          ${saveIf}`]
        .concat(cache(['cache-bin: "false"']))
        .join("\n"),
    ),
    /must save only on a push to main/,
  );
  assert.throws(check(cache([saveIf])), /must not cache installed tools/);
  assert.throws(check(cache([saveIf, "cache-bin: true"])), /must not cache installed tools/);
  // Every input outside the reviewed shape is refused, not judged: an expression hides a
  // true value from a literal test, and the others change what is stored or where.
  for (const input of [
    'cache-workspace-crates: "true"',
    "cache-workspace-crates: ${{ 'true' }}",
    'cache-workspace-crates: "false"',
    "cache-directories: ~/.cargo/bin",
    "workspaces: . -> /tmp/elsewhere",
    "cache-provider: warpbuild",
    'cache-all-crates: "true"',
    "shared-key: everything",
  ]) {
    assert.throws(check(cache([saveIf, 'cache-bin: "false"', input])), /outside the reviewed shape/, input);
  }
  // A step-level key counts as well as an input.
  assert.throws(
    check(
      [`      - uses: Swatinem/rust-cache@${revision}`, "        env:", "          CARGO_HOME: /tmp/cargo"]
        .concat(["        with:", `          ${saveIf}`, '          cache-bin: "false"'])
        .join("\n"),
    ),
    /step key env is outside the reviewed shape/,
  );
  // GitHub owner names are case-insensitive, so spelling is no way around the check.
  assert.throws(
    check([`      - uses: swatinem/rust-cache@${revision}`, "        with:", '          cache-bin: "false"'].join("\n")),
    /must save only on a push to main/,
  );
  // A flow-style step is valid YAML whose inputs the line reading cannot see.
  assert.throws(
    check(`      - { uses: Swatinem/rust-cache@${revision}, with: { ${saveIf}, cache-bin: "false" } }`),
    /block style/,
  );
});

test("the Rust cache step reader refuses every line it cannot read", () => {
  const good = ['cache-bin: "false"', SAVE_IF_LINE];
  const unreadable = /is not a plain, unquoted key: value line/;
  const notScalar = /must be a one-line plain or quoted value/;

  // The shape as ci.yml writes it, and the forms a reader must not trip over: a trailing
  // comment, a quoted save-if, a comment and a blank line inside the step.
  assert.doesNotThrow(checkRustCache(rustCacheStep(['cache-bin: "false" # off', SAVE_IF_LINE])));
  assert.doesNotThrow(checkRustCache(rustCacheStep([`save-if: "${RUST_CACHE_SAVE_IF}"`, "cache-bin: 'false'"])));
  assert.doesNotThrow(
    checkRustCache(
      [
        `      - uses: Swatinem/rust-cache@${RUST_CACHE_REVISION}`,
        "        # Only main saves.",
        "",
        "        with:",
        `          ${SAVE_IF_LINE}`,
        "# A comment at the margin is still a comment.",
        '          cache-bin: "false"',
      ].join("\n"),
    ),
  );

  // Review A1's five inputs. Each is valid YAML that a parser reads as a step outside the
  // reviewed shape, and each passed while the reader skipped lines it did not recognise.
  // A quoted input key: the parsed `with` turns cache-workspace-crates on.
  assert.throws(checkRustCache(rustCacheStep([...good, '"cache-workspace-crates": "true"'])), unreadable);
  // The reviewed inputs inside a block scalar, and no `with:` at all, so the action's
  // defaults (save-if: true, cache-bin: true) apply.
  assert.throws(
    checkRustCache(
      [
        "      - name: |",
        `          ${SAVE_IF_LINE}`,
        '          cache-bin: "false"',
        `        uses: Swatinem/rust-cache@${RUST_CACHE_REVISION}`,
      ].join("\n"),
    ),
    notScalar,
  );
  // A space before the colon: the parsed `with` carries cache-directories.
  assert.throws(checkRustCache(rustCacheStep([...good, "cache-directories : ~/.cargo/bin"])), unreadable);
  // A quoted step-level key holding a flow mapping: the parsed step carries `env`.
  assert.throws(
    checkRustCache(
      [
        `      - uses: Swatinem/rust-cache@${RUST_CACHE_REVISION}`,
        '        "env": { CARGO_HOME: /tmp/elsewhere }',
        "        with:",
        ...good.map((line) => `          ${line}`),
      ].join("\n"),
    ),
    unreadable,
  );
  // A single-quoted input key and value.
  assert.throws(checkRustCache(rustCacheStep([...good, "'cache-all-crates': 'true'"])), unreadable);

  // The same holes by other spellings.
  const values = [">", "|-", "{ a: b }", "[a, b]", "&anchor python", "*anchor", "!!str python"];
  for (const value of [...values, '"unclosed', '"esc\\x61ped"']) {
    assert.throws(checkRustCache(rustCacheStep([...good, `key: ${value}`])), notScalar, value);
  }
  // A merge key reads another mapping's entries into this one.
  assert.throws(checkRustCache(rustCacheStep([...good, "<<: *defaults"])), unreadable);
  // A tab in the indentation is not YAML indentation, and `key:value` is a scalar.
  assert.throws(checkRustCache(rustCacheStep([...good, "\tkey: python"])), unreadable);
  assert.throws(checkRustCache(rustCacheStep([...good, "key:python"])), unreadable);
  // `with:` must open a block mapping: a flow mapping there is read by nothing else.
  assert.throws(
    checkRustCache(
      [
        `      - uses: Swatinem/rust-cache@${RUST_CACHE_REVISION}`,
        `        with: { ${SAVE_IF_LINE}, cache-bin: "false", cache-all-crates: "true" }`,
      ].join("\n"),
    ),
    /with: must open a block mapping/,
  );
  // An input on its own deeper line, and a step key between step and input indentation.
  assert.throws(
    checkRustCache(rustCacheStep([...good, "  cache-all-crates: true"])),
    /neither a step key nor a with: input/,
  );
  assert.throws(
    checkRustCache(`${rustCacheStep(good)}\n         env: x`),
    /neither a step key nor a with: input/,
  );
  // A key given twice: YAML parsers disagree on which one wins.
  assert.throws(checkRustCache(rustCacheStep([...good, "save-if: true"])), /repeats save-if/);
  assert.throws(checkRustCache(`${rustCacheStep(good)}\n        with:\n          key: x`), /repeats with/);
  // No `with:` leaves the action's defaults, which save on every run and cache ~/.cargo/bin.
  assert.throws(
    checkRustCache(`      - uses: Swatinem/rust-cache@${RUST_CACHE_REVISION} # v2.9.3`),
    /has no with: mapping/,
  );
  // A comment at the margin no longer ends the step early and hides the lines after it.
  assert.throws(
    checkRustCache(`${rustCacheStep(good)}\n# margin\n          cache-workspace-crates: "true"`),
    /outside the reviewed shape/,
  );
  // A step whose `- ` stands alone, and a mention outside a block-style `uses:` line.
  assert.throws(
    checkRustCache(
      ["      -", `        uses: Swatinem/rust-cache@${RUST_CACHE_REVISION}`, "        with:"]
        .concat(good.map((line) => `          ${line}`))
        .join("\n"),
    ),
    /block style/,
  );
  for (const line of [
    `      - "uses": Swatinem/rust-cache@${RUST_CACHE_REVISION}`,
    `      - uses : Swatinem/rust-cache@${RUST_CACHE_REVISION}`,
    `      - name: x\n        'uses': Swatinem/rust-cache@${RUST_CACHE_REVISION}`,
  ]) {
    assert.throws(checkRustCache(line), /block style/, line);
  }
});

test("a Rust cache step must pin the revision whose defaults were reviewed", () => {
  // The shape leaves inputs out and so relies on this revision's defaults for them.
  assert.match(RUST_CACHE_REVISION, /^[0-9a-f]{40}$/);
  const step = (uses) =>
    [`      - uses: ${uses}`, "        with:", `          ${SAVE_IF_LINE}`, '          cache-bin: "false"'].join("\n");
  assert.doesNotThrow(checkRustCache(step(`Swatinem/rust-cache@${RUST_CACHE_REVISION}`)));
  for (const uses of [
    "Swatinem/rust-cache@6323deb102c322ba6fcbdcafc7e3dddab59af2b6",
    "Swatinem/rust-cache@v2",
    `Swatinem/rust-cache/sub@${RUST_CACHE_REVISION}`,
    `someone/rust-cache@${RUST_CACHE_REVISION}`,
  ]) {
    assert.throws(checkRustCache(step(uses)), /must pin the reviewed revision/, uses);
  }
});

test("a workflow without a pull_request trigger uses no cache at all", () => {
  const revision = "d23441a48e516b6c34aea4fa41551a30e30af803";
  const release = (step) => `name: Release
on:
  workflow_dispatch:
permissions:
  contents: read
cache-mode: none
jobs:
  build:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
${step}
      - run: cargo build --locked
`;
  const check = (step) => () =>
    validateWorkflowSecurity([{ path: ".github/workflows/release.yml", text: release(step) }]);
  const refused = /without a pull_request trigger.*may not restore or save a cache/;

  assert.doesNotThrow(
    check(`      - uses: astral-sh/setup-uv@${revision}\n        with:\n          enable-cache: false`),
  );
  // The shape a pull-request workflow may use is still refused here: a run on main or a
  // tag restores what the default branch saved, and a release would then ship code
  // compiled by CI rather than built from its locked sources.
  assert.throws(check(rustCacheStep(["cache-bin: \"false\"", SAVE_IF_LINE])), refused);
  for (const step of [
    `      - uses: actions/cache@${revision}`,
    `      - uses: actions/cache/restore@${revision}`,
    `      - uses: actions/setup-node@${revision}\n        with:\n          cache: npm`,
    `      - uses: astral-sh/setup-uv@${revision}\n        with:\n          enable-cache: true`,
    `      - uses: astral-sh/setup-uv@${revision}\n        with:\n          enable-cache: auto`,
  ]) {
    assert.throws(check(step), refused, step);
  }
});

// A hung release job would hold its runner for GitHub's six-hour default as surely as a
// pull-request job, so the timeout rule reads every workflow, not only pull-request ones.
test("every job of a workflow without a pull_request trigger sets a timeout", () => {
  const release = `name: Release
on:
  workflow_dispatch:
permissions:
  contents: read
cache-mode: none
jobs:
  plan:
    runs-on: ubuntu-latest
    timeout-minutes: 10 # p95 1.0 min
    steps:
      - run: echo plan
  # A comment at job indentation is not a job.
  publish:
    needs: plan
    runs-on: ubuntu-latest
    timeout-minutes: 60
    steps:
      - run: echo publish
`;
  const check = (text) => () => validateWorkflowSecurity([{ path: ".github/workflows/release.yml", text }]);
  assert.doesNotThrow(check(release));
  assert.throws(
    check(release.replace("    timeout-minutes: 60\n", "")),
    /release\.yml: job publish must set a timeout-minutes/,
  );
  // A step's timeout is not the job's.
  const stepTimed = release
    .replace("    timeout-minutes: 60\n", "")
    .replace("      - run: echo publish", "      - run: echo publish\n        timeout-minutes: 5");
  assert.throws(check(stepTimed), /job publish must set a timeout-minutes/);
  assert.throws(check(release.replace("\n  publish:\n", '\n  "publish":\n')), /write each job's name unquoted/);
  assert.throws(check(release.replace("\njobs:\n", "\njobs: # every job\n")), /write `jobs:` on a line of its own/);
});

// Every per-job rule reads a job's name at two spaces and its keys at four. A workflow in
// another layout once yielded no jobs at all, and so passed every per-job rule.
test("the job reader refuses a workflow whose jobs it cannot read", () => {
  const check = (text) => () => validateWorkflowSecurity([{ path: ".github/workflows/nightly.yml", text }]);
  const layout = /indent each job's name two spaces under `jobs:` and its keys four/;
  const nightly = `name: Nightly
on:
  schedule:
    - cron: "17 3 * * *"
permissions:
  contents: read
cache-mode: none
jobs:
  soak:
    runs-on: ubuntu-latest
    timeout-minutes: 30
    steps:
      - run: cargo test --locked --release -- --ignored
`;
  assert.doesNotThrow(check(nightly));
  // Four-space YAML is valid and common; with no timeout, this job would hang for six hours.
  const fourSpace = `name: Nightly
on:
    schedule:
        - cron: "17 3 * * *"
permissions:
    contents: read
cache-mode: none
jobs:
    soak:
        runs-on: ubuntu-latest
        steps:
            - run: cargo test --locked --release -- --ignored
`;
  assert.throws(check(fourSpace), layout);
  // A four-space job beside a two-space one is read as neither, not as the second alone.
  assert.throws(check(nightly.replace("jobs:\n", "jobs:\n    hidden:\n        runs-on: ubuntu-latest\n")), layout);
  // A name at two spaces with its keys at any other indentation.
  for (const indent of ["   ", "      "]) {
    assert.throws(check(nightly.replace(/^ {4}(?=\S)/gm, indent)), layout, JSON.stringify(indent));
  }
  // No job at all: nothing under `jobs:`, only a comment, or an empty flow mapping.
  const header = nightly.slice(0, nightly.indexOf("jobs:\n") + "jobs:\n".length);
  assert.throws(check(header), layout);
  assert.throws(check(`${header}  # soak moved to ci.yml\n`), layout);
  assert.throws(check(header.replace("jobs:\n", "jobs: {}\n")), /write `jobs:` on a line of its own/);
  // A top-level key after `jobs:` ends the jobs; its lines are no job's keys.
  const untimed = nightly.replace("    timeout-minutes: 30\n", "");
  assert.throws(check(`${untimed}env:\n    timeout-minutes: 30\n`), /job soak must set a timeout-minutes/);
  assert.throws(check(`${nightly}jobs:\n  other:\n    runs-on: ubuntu-latest\n`), /write `jobs:` once/);
  // A pull-request workflow in four-space YAML is refused too, on whichever rule reads it first.
  assert.throws(check(fourSpace.replace("    schedule:\n        - cron: \"17 3 * * *\"\n", "    pull_request:\n")));
});

// GitHub lists the keywords a job that calls a reusable workflow may use, and
// `timeout-minutes` is not among them, so the called workflow's jobs carry the timeouts.
test("a job that calls a reusable workflow sets no timeout and calls one this check reads", () => {
  const revision = "d23441a48e516b6c34aea4fa41551a30e30af803";
  const caller = `name: Release
on:
  workflow_dispatch:
permissions:
  contents: read
cache-mode: none
jobs:
  plan:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - run: echo plan
  build:
    needs: plan
    uses: ./.github/workflows/build.yml
    with:
      publish: false
`;
  const called = `name: Build
on:
  workflow_call:
permissions:
  contents: read
cache-mode: none
jobs:
  build:
    runs-on: ubuntu-latest
    timeout-minutes: 20
    steps:
      - run: cargo build --locked
`;
  const check = (callerText, calledText = called) => () =>
    validateWorkflowSecurity([
      { path: ".github/workflows/release.yml", text: callerText },
      { path: ".github/workflows/build.yml", text: calledText },
    ]);
  assert.doesNotThrow(check(caller));
  assert.throws(
    check(caller.replace("    uses: ./.github/workflows/build.yml\n", "$&    timeout-minutes: 20\n")),
    /job build calls a reusable workflow, where GitHub allows no timeout-minutes/,
  );
  // The called workflow's jobs are held to the rule in its own file.
  assert.throws(check(caller, called.replace("    timeout-minutes: 20\n", "")), /build\.yml: job build must set a timeout-minutes/);
  // A workflow this check does not read could hold untimed jobs, so a call names one it reads.
  for (const target of [
    `octo-org/shared/.github/workflows/build.yml@${revision}`,
    "./.github/workflows/missing.yml",
    '"./.github/workflows/build.yml"',
  ]) {
    assert.throws(
      check(caller.replace("./.github/workflows/build.yml", target)),
      /job build may call only a workflow in this repository's \.github\/workflows/,
      target,
    );
  }
  // A pull-request workflow's rules read only its own file, so it calls no other.
  const pullRequest = `name: CI
on:
  pull_request:
permissions:
  contents: read
jobs:
  supply-chain:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
      - run: node --test scripts/check-supply-chain.test.mjs
      - run: node scripts/check-supply-chain.mjs
        env:
          GITHUB_TOKEN: \${{ github.token }}
  build:
    needs: supply-chain
    uses: ./.github/workflows/build.yml
`;
  assert.throws(
    () =>
      validateWorkflowSecurity([
        { path: ".github/workflows/ci.yml", text: pullRequest },
        { path: ".github/workflows/build.yml", text: called },
      ]),
    /ci\.yml: job build calls a reusable workflow, which the pull-request rules would not read/,
  );
});

// GitHub enforces `cache-mode` with scoped cache tokens, so `none` holds even where the
// text rules above could be talked past.
test("a workflow without a pull_request trigger has GitHub refuse every cache too", () => {
  const release = `name: Release
on:
  workflow_dispatch:
permissions:
  contents: read
cache-mode: none # GitHub refuses every cache restore and save
jobs:
  build:
    runs-on: ubuntu-latest
    timeout-minutes: 10
    steps:
      - run: cargo build --locked
`;
  const check = (text) => () => validateWorkflowSecurity([{ path: ".github/workflows/release.yml", text }]);
  const refused = /must set `cache-mode: none` at its top level, and no job may set another/;
  assert.doesNotThrow(check(release));
  assert.throws(check(release.replace(/^cache-mode: .*\n/m, "")), refused);
  for (const mode of ["read", "write", '"none"']) {
    assert.throws(check(release.replace("cache-mode: none", `cache-mode: ${mode}`)), refused, mode);
  }
  assert.throws(check(release.replace("    timeout-minutes: 10\n", "$&    cache-mode: write\n")), refused);
});

test("every provenance job runs the supply-chain tests make supply-chain runs", () => {
  const packageText = JSON.stringify({
    scripts: {
      "test:supply-chain":
        "node --test scripts/check-supply-chain.test.mjs scripts/check-uv-version.test.mjs scripts/cargo-target.test.mjs",
    },
  });
  const step = (files) => ({
    path: ".github/workflows/ci.yml",
    text: `    steps:\n      - run: node --test scripts/check-supply-chain.test.mjs ${files}\n      - run: node scripts/check-supply-chain.mjs\n`,
  });
  assert.doesNotThrow(() =>
    validateSupplyChainTestLists(packageText, [
      step("scripts/check-uv-version.test.mjs scripts/cargo-target.test.mjs"),
      // Order is free.
      step("scripts/cargo-target.test.mjs scripts/check-uv-version.test.mjs"),
      { path: ".github/workflows/other.yml", text: "      - run: node --test scripts/unrelated.test.mjs\n" },
    ]),
  );
  // The drift this exists for: a test added to package.json and to no workflow.
  assert.throws(
    () => validateSupplyChainTestLists(packageText, [step("scripts/check-uv-version.test.mjs")]),
    /ci\.yml: the supply-chain tests must be the files npm run test:supply-chain runs/,
  );
  assert.throws(
    () =>
      validateSupplyChainTestLists(packageText, [
        step("scripts/check-uv-version.test.mjs scripts/cargo-target.test.mjs scripts/extra.test.mjs"),
      ]),
    /must be the files npm run test:supply-chain runs/,
  );
  assert.throws(
    () =>
      validateSupplyChainTestLists(
        JSON.stringify({ scripts: { "test:supply-chain": "node --test a.test.mjs && node b.mjs" } }),
        [],
      ),
    /must be a single node --test command/,
  );
});

test("Cargo registry entries require checksums", () => {
  const lock = `version = 4

[[package]]
name = "example"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
`;
  assert.throws(() => parseCargoLock(lock), /example@1.0.0 is missing a checksum/);
});

test("Cargo lockfiles fail closed on non-crates.io sources while allowing local packages", () => {
  const checksum = "a".repeat(64);
  const valid = `version = 4

[[package]]
name = "local-workspace-pkg"
version = "0.1.0"

[[package]]
name = "example"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "${checksum}"
`;
  assert.deepEqual(parseCargoLock(valid), [{ name: "example", version: "1.0.0", checksum }]);
  for (const [label, source] of Object.entries({
    "git dependency": "git+https://github.com/example/evil.git?rev=0123456789abcdef0123456789abcdef01234567#0123456789abcdef0123456789abcdef01234567",
    "alternate registry": "registry+https://evil.example/index",
    "sparse registry": "sparse+https://evil.example/index/",
  })) {
    const bad = `${valid}
[[package]]
name = "evil"
version = "0.1.0"
source = "${source}"
`;
    assert.throws(() => parseCargoLock(bad), /evil@0\.1\.0 uses an unexpected source/, label);
  }
  for (const [label, sourceLine] of Object.entries({
    "no spaces around =": 'source="git+https://github.com/example/evil.git"',
    "leading whitespace": '  source = "git+https://github.com/example/evil.git"',
  })) {
    const bad = `${valid}
[[package]]
name = "evil"
version = "0.1.0"
${sourceLine}
`;
    assert.throws(() => parseCargoLock(bad), /evil@0\.1\.0 uses an unexpected source/, label);
  }
});

test("uv registry artifacts require hashes and upload times", () => {
  const lock = `version = 1
revision = 3

[[package]]
name = "example"
version = "1.0.0"
source = { registry = "https://pypi.org/simple" }
wheels = [
    { url = "https://files.pythonhosted.org/example.whl", hash = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" },
]
`;
  assert.throws(() => parseUvLock(lock), /example@1.0.0 artifact is missing an upload time/);
});

const PIN = {
  name: "get-tbd",
  version: "0.7.1",
  versionSource: {
    file: ".tbd/config.yml",
    key: "tbd_fallback_version",
    variable: "configured_fallback_version",
  },
};
const CONFIG = "tbd_format: f08\ntbd_fallback_version: 0.7.1\n";

test("an inline pin is accepted", () => {
  validateBootstrapPin("hook.sh", 'npx --yes get-tbd@0.7.1 closing\n', { name: "get-tbd", version: "0.7.1" }, null);
});

test("indirection is accepted only when its source declares the pinned version", () => {
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\n';
  validateBootstrapPin("hook.sh", hook, PIN, CONFIG);
});

test("indirection whose source pins a different version fails closed", () => {
  // The whole risk of reading the version at run time: the file the hook trusts could
  // drift away from the reviewed pin without the hook itself changing at all.
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, "tbd_fallback_version: 0.9.9\n"),
    /declares tbd_fallback_version 0\.9\.9, but the bootstrap pin is get-tbd@0\.7\.1/,
  );
});

test("indirection whose source omits the key fails closed", () => {
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, "tbd_format: f08\n"),
    /does not declare tbd_fallback_version/,
  );
});

test("an npx line resolving through some other variable is unreviewed", () => {
  const hook = 'npx --yes "get-tbd@$SOMETHING_ELSE" closing\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, CONFIG),
    /must use only the exact bootstrap get-tbd@0\.7\.1/,
  );
});

test("@latest is rejected even beside a correct pin", () => {
  const hook = 'npx --yes get-tbd@0.7.1 closing\nnpx --yes get-tbd@latest other\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, CONFIG),
    /must not resolve get-tbd through @latest/,
  );
});

test("a second npx line escaping the pin is caught", () => {
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\nnpx --yes some-other-tool run\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, CONFIG),
    /unreviewed npx execution/,
  );
});

test("an npx invocation inside a command substitution is validated against the pin", () => {
  const pinned = 'if output=$(npx --yes "get-tbd@$configured_fallback_version" hook); then :; fi\n';
  validateBootstrapPin("hook.sh", pinned, PIN, CONFIG);

  const unpinned =
    'if output=$(npx --yes "get-tbd@$configured_fallback_version" hook); then :; fi\n' +
    "if evil=$(npx --yes some-other-tool run); then :; fi\n";
  assert.throws(
    () => validateBootstrapPin("hook.sh", unpinned, PIN, CONFIG),
    /unreviewed npx execution/,
  );
});

const RUST_TOOLCHAINS = [
  { version: "1.100.0", files: ["rust-toolchain.toml", "ci.yml"] },
  { version: "beta-2026-11-14", files: ["ci.yml"] },
];

function rustStep(comment, toolchain) {
  return (
    `      - uses: dtolnay/rust-toolchain@2c7215f132e9ebf062739d9130488b56d53c060c # ${comment}\n` +
    `        with:\n          toolchain: ${toolchain}\n`
  );
}

test("Rust pins are read from the keys that select a toolchain", () => {
  validateRustToolchainPins(RUST_TOOLCHAINS, {
    "rust-toolchain.toml": '[toolchain]\nchannel = "1.100.0"\n',
    "ci.yml": rustStep("1.100.0", "1.100.0") + rustStep("beta-2026-11-14", '"beta-2026-11-14"'),
  });
});

test("a Rust version present only outside the toolchain keys is not a pin", () => {
  const drifted = {
    // The action's trailing comment still names the reviewed version.
    "a comment beside a drifted toolchain input": {
      "rust-toolchain.toml": '[toolchain]\nchannel = "1.100.0"\n',
      "ci.yml": rustStep("1.100.0", "1.100.1") + rustStep("beta-2026-11-14", "beta-2026-11-14"),
    },
    "one job drifted while another still pins": {
      "rust-toolchain.toml": '[toolchain]\nchannel = "1.100.0"\n',
      "ci.yml": rustStep("1.100.0", "1.100.0") + rustStep("1.100.0", "1.100.1") + rustStep("beta-2026-11-14", "beta-2026-11-14"),
    },
    "a commented-out channel": {
      "rust-toolchain.toml": '[toolchain]\n# channel = "1.100.0"\nchannel = "1.100.1"\n',
      "ci.yml": rustStep("1.100.0", "1.100.0") + rustStep("beta-2026-11-14", "beta-2026-11-14"),
    },
  };
  for (const [label, texts] of Object.entries(drifted)) {
    // Every drifted file still contains the version string, which is all a substring
    // check can see.
    assert(Object.values(texts).every((text) => text.includes("1.100.0")), label);
    assert.throws(() => validateRustToolchainPins(RUST_TOOLCHAINS, texts), /pins Rust 1\.100\.1/, label);
  }
});

const DIST = "https://static.rust-lang.org/dist";

// A channel manifest's shape: cargo's version comes before rustc's, so a reader that takes
// the first `version` it finds reads the wrong package.
function channelManifest(date, rustc) {
  return (
    `manifest-version = "2"\ndate = "${date}"\n\n` +
    `[pkg.cargo]\nversion = "0.101.0 (5d0d2a8a1 2026-11-04)"\n\n` +
    `[pkg.rustc]\nversion = "${rustc}"\ngit_commit_hash = "0ef1bc386059596dada8fb65b50425aab2ea637a"\n\n` +
    `[pkg.rustc.target.x86_64-unknown-linux-gnu]\navailable = true\n`
  );
}

const RUST_1_100_0 = channelManifest("2026-11-12", "1.100.0 (0ef1bc386 2026-11-09)");
const RUST_1_100_1 = channelManifest("2026-11-27", "1.100.1 (20ddd0171 2026-11-25)");
const RUST_BETA = channelManifest("2026-11-14", "1.101.0-beta.2 (63931fb6b 2026-11-12)");
const MANIFESTS = {
  [`${DIST}/channel-rust-1.100.0.toml`]: RUST_1_100_0,
  [`${DIST}/channel-rust-1.100.1.toml`]: RUST_1_100_1,
  [`${DIST}/2026-11-14/channel-rust-beta.toml`]: RUST_BETA,
};
// The day review B ran its probe: 1.100.0 has cleared the cool-off, 1.100.1 has not.
const RUST_CONTEXT = {
  now: new Date("2026-12-01T12:00:00Z"),
  minimumAgeDays: 14,
  exceptions: [],
  firstParty: [],
};

function serveManifests(manifests) {
  return async (url) => {
    if (!Object.hasOwn(manifests, url)) {
      throw new Error(`fetched an unserved manifest: ${url}`);
    }
    return Buffer.from(manifests[url]);
  };
}

function rustEntry(version, manifest, text) {
  return { version, manifest, sha256: createHash("sha256").update(text).digest("hex"), files: [] };
}

test("a Rust manifest is named by its version, for versions whose manifest never changes", () => {
  assert.equal(rustManifestUrl("1.100.0"), `${DIST}/channel-rust-1.100.0.toml`);
  assert.equal(rustManifestUrl("beta-2026-11-14"), `${DIST}/2026-11-14/channel-rust-beta.toml`);
  // Each of these names a manifest that is replaced in place by the next release.
  for (const version of ["stable", "beta", "nightly", "1.100", "beta-2026-11", "1.101.0-beta.2", " 1.100.0"]) {
    assert.throws(() => rustManifestUrl(version), /neither a numbered release nor a dated beta/, version);
  }
});

test("each inventoried toolchain is verified against its own release's manifest", async () => {
  await verifyRustToolchains(
    [
      rustEntry("1.100.0", `${DIST}/channel-rust-1.100.0.toml`, RUST_1_100_0),
      rustEntry("beta-2026-11-14", `${DIST}/2026-11-14/channel-rust-beta.toml`, RUST_BETA),
    ],
    RUST_CONTEXT,
    serveManifests(MANIFESTS),
  );
});

test("a pin moved into the cool-off fails however much of its entry moved with it", async () => {
  // Review B's probe: the version and every pin moved to 1.100.1, published 2026-11-27,
  // with the manifest and its digest left at 1.100.0. The check aged 1.100.0's manifest
  // and passed while every build ran 1.100.1.
  const probes = {
    "the manifest and digest left at the old release": [
      rustEntry("1.100.1", `${DIST}/channel-rust-1.100.0.toml`, RUST_1_100_0),
      /Rust 1\.100\.1 names the manifest \S*channel-rust-1\.100\.0\.toml, but that release's manifest is \S*channel-rust-1\.100\.1\.toml/,
    ],
    "only the digest left at the old release": [
      rustEntry("1.100.1", `${DIST}/channel-rust-1.100.1.toml`, RUST_1_100_0),
      /Rust 1\.100\.1 channel manifest digest mismatch/,
    ],
    "the whole entry moved": [
      rustEntry("1.100.1", `${DIST}/channel-rust-1.100.1.toml`, RUST_1_100_1),
      /rust@1\.100\.1 has not cleared the 14-day cool-off/,
    ],
  };
  for (const [label, [entry, error]] of Object.entries(probes)) {
    await assert.rejects(verifyRustToolchains([entry], RUST_CONTEXT, serveManifests(MANIFESTS)), error, label);
  }
});

test("a manifest that describes another release is refused even when its digest matches", async () => {
  // The digest says the file is the one reviewed, not which release it describes; the
  // manifest's own rustc and date do.
  const cases = {
    "a numbered pin served another release's manifest": [
      "1.100.1",
      RUST_1_100_0,
      /manifest for Rust 1\.100\.1 describes rustc 1\.100\.0 \(0ef1bc386 2026-11-09\)/,
    ],
    "a dated beta served a stable manifest": [
      "beta-2026-11-14",
      channelManifest("2026-11-14", "1.100.0 (0ef1bc386 2026-11-09)"),
      /manifest for Rust beta-2026-11-14 describes rustc 1\.100\.0/,
    ],
    "a dated beta served another day's beta": [
      "beta-2026-11-14",
      channelManifest("2026-11-13", "1.101.0-beta.1 (2b0d35a4e 2026-11-10)"),
      /manifest for Rust beta-2026-11-14 is dated 2026-11-13/,
    ],
    "a manifest without rustc": [
      "1.100.0",
      'manifest-version = "2"\ndate = "2026-11-12"\n\n[pkg.cargo]\nversion = "1.100.0"\n',
      /manifest for Rust 1\.100\.0 names no rustc version/,
    ],
    "a manifest without a date": [
      "1.100.0",
      channelManifest("2026-11-12", "1.100.0 (0ef1bc386 2026-11-09)").replace(/^date = .*\n/m, ""),
      /manifest for Rust 1\.100\.0 has no release date/,
    ],
  };
  for (const [label, [version, text, error]] of Object.entries(cases)) {
    const url = rustManifestUrl(version);
    await assert.rejects(
      verifyRustToolchains([rustEntry(version, url, text)], RUST_CONTEXT, serveManifests({ [url]: text })),
      error,
      label,
    );
  }
});

const CARGO_TOOLS = [{ name: "cargo-semver-checks", version: "0.50.0", files: ["release.yml"] }];

function installStep(command) {
  return `      - name: Install\n        run: ${command}\n`;
}

test("a cargo tool is installed locked at exactly its reviewed version", () => {
  validateCargoToolPins(CARGO_TOOLS, {
    "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
    "ci.yml": "      - run: cargo test --locked\n",
  });
  validateCargoToolPins(CARGO_TOOLS, {
    "release.yml": installStep("cargo +1.100.0 install cargo-semver-checks --locked --version=0.50.0"),
  });
});

test("a comment is not a cargo install, neither refused nor counted", () => {
  // A full-line comment may name any command, at any indentation, without pinning it.
  validateCargoToolPins(CARGO_TOOLS, {
    "release.yml":
      "# Never `cargo install cargo-semver-checks` unpinned: it resolves the newest release.\n" +
      "      # cargo install cargo-deny would need an inventory entry of its own.\n" +
      installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
    "ci.yml": "    # cargo install --locked cargo-semver-checks --version 0.50.0\n",
  });
  // And a commented-out install does not keep an inventoried file's pin alive.
  assert.throws(
    () =>
      validateCargoToolPins(CARGO_TOOLS, {
        "release.yml": "      # - run: cargo install --locked cargo-semver-checks --version 0.50.0\n",
      }),
    /does not install cargo tool cargo-semver-checks@0\.50\.0/,
  );
});

test("an unpinned, unlocked, or uninventoried cargo install fails closed", () => {
  const refused = {
    "no version resolves the newest release": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks") },
      /--locked --version 0\.50\.0/,
    ],
    "another version": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.1") },
      /--locked --version 0\.50\.0/,
    ],
    "a version prefix is not the version": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.5") },
      /--locked --version 0\.50\.0/,
    ],
    "two versions on one line": [
      {
        "release.yml": installStep(
          "cargo install --locked cargo-semver-checks --version 0.50.0 --version 0.51.0",
        ),
      },
      /--locked --version 0\.50\.0/,
    ],
    "without the tool's own lockfile": [
      { "release.yml": installStep("cargo install cargo-semver-checks --version 0.50.0") },
      /--locked --version 0\.50\.0/,
    ],
    "a tool nobody inventoried": [
      {
        "release.yml":
          installStep("cargo install --locked cargo-semver-checks --version 0.50.0") +
          installStep("cargo install --locked cargo-deny --version 0.20.2"),
      },
      /uninventoried cargo install: run: cargo install --locked cargo-deny/,
    ],
    "the reviewed tool in a file it is not inventoried for": [
      {
        "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
        "ci.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
      },
      /ci\.yml runs an uninventoried cargo install/,
    ],
    "a name that only starts like the tool": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks-fork --version 0.50.0") },
      /uninventoried cargo install/,
    ],
    "an inventoried file that no longer installs it": [
      { "release.yml": "      - run: cargo semver-checks\n" },
      /does not install cargo tool cargo-semver-checks@0\.50\.0/,
    ],
  };
  for (const [label, [texts, message]] of Object.entries(refused)) {
    assert.throws(() => validateCargoToolPins(CARGO_TOOLS, texts), message, label);
  }
});

const FIRST_PARTY = [
  { ecosystem: "npm", name: "get-tbd", reason: "first-party", approvedBy: "maintainers" },
];

test("a first-party package is exempt from the cool-off by identity, not version", () => {
  // The point of the list: a tbd patch released yesterday passes without anyone
  // authoring a dated exception for that exact version.
  assertAged(
    { ecosystem: "npm", name: "get-tbd", version: "9.9.9", publishedAt: "2026-08-09T00:00:00Z" },
    NOW,
    14,
    [],
    FIRST_PARTY,
  );
});

test("first-party status does not leak to other packages or ecosystems", () => {
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "npm", name: "some-other-tool", version: "1.0.0", publishedAt: "2026-08-09T00:00:00Z" },
        NOW,
        14,
        [],
        FIRST_PARTY,
      ),
    /has not cleared the 14-day cool-off/,
  );
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "cargo", name: "get-tbd", version: "1.0.0", publishedAt: "2026-08-09T00:00:00Z" },
        NOW,
        14,
        [],
        FIRST_PARTY,
      ),
    /has not cleared the 14-day cool-off/,
  );
});

test("first-party never waives a missing publication time", () => {
  // Age is the only thing this list may waive; absent provenance still fails closed.
  assert.throws(
    () => assertAged({ ecosystem: "npm", name: "get-tbd", version: "1.0.0" }, NOW, 14, [], FIRST_PARTY),
    /missing a valid publication time/,
  );
});

test("a first-party entry pinning a version is rejected", () => {
  assert.throws(
    () => validateFirstParty([{ ecosystem: "npm", name: "x", reason: "r", approvedBy: "m", version: "1.0.0" }]),
    /must not pin a version/,
  );
});

test("a first-party entry missing approval is rejected", () => {
  assert.throws(
    () => validateFirstParty([{ ecosystem: "npm", name: "x", reason: "r" }]),
    /firstParty x\.approvedBy must be a non-empty string/,
  );
});

const VENDORED = {
  ecosystem: "npm",
  name: "kit",
  reason: "r",
  approvedBy: "m",
  vendored: "vendor/kit",
  source: "https://github.com/owner/kit.git",
};
const GITMODULES = '[submodule "vendor/kit"]\n\tpath = vendor/kit\n\turl = https://github.com/owner/kit.git\n';

function npmLock(packages) {
  return JSON.stringify({ lockfileVersion: 3, packages: { "": {}, ...packages } });
}

const REGISTRY_PACKAGE = {
  version: "1.0.0",
  resolved: "https://registry.npmjs.org/a/-/a-1.0.0.tgz",
  integrity: "sha512-AAAA",
};

test("a vendored first-party entry names its submodule and repository", () => {
  validateFirstParty([VENDORED]);
  assert.throws(() => validateFirstParty([{ ...VENDORED, vendored: "elsewhere/kit" }]), /must be vendor\/kit/);
  assert.throws(() => validateFirstParty([{ ...VENDORED, source: "git@github.com:owner/kit" }]), /https URL/);
});

test("the checked-in first-party policy matches its npm lock and declared submodules", async () => {
  const root = new URL("../", import.meta.url);
  const read = (file) => readFile(new URL(file, root), "utf8");
  const policy = JSON.parse(await read("supply-chain-policy.json"));
  validatePolicy(policy);
  const badPolicy = { ...policy, firstParty: [{ ...VENDORED, vendored: "vendor/wrong" }] };
  assert.throws(() => validatePolicy(badPolicy), /must be vendor\/kit/);
  const entries = parseNpmVendored(await read("package-lock.json"));
  const gitmodules = await read(".gitmodules").catch((error) => {
    if (error.code === "ENOENT") return "";
    throw error;
  });
  const paths = validateVendoredNpm(entries, policy.firstParty, gitmodules);
  assert.deepEqual(paths, policy.firstParty.filter((entry) => entry.vendored).map((entry) => entry.vendored));
});

test("approved package and repository names may differ, but the vendored path uses the repository name", () => {
  const renamed = { ...VENDORED, name: "kit-cli" };
  validateFirstParty([renamed]);
  for (const vendored of ["vendor/kit-cli", "vendor/../kit", "vendor/kit/subdir"]) {
    assert.throws(() => validateFirstParty([{ ...renamed, vendored }]), /must be vendor\/kit/);
  }
});

test("a vendored checkout must match the commit actually pinned in the index", async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), "fdu-pinned-submodule-"));
  const directory = "vendor/kit";
  const checkout = path.join(root, directory);
  const git = (cwd, ...args) => execFileSync("git", ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", ...args], { cwd, encoding: "utf8" });
  try {
    git(root, "init", "--quiet");
    await mkdir(checkout, { recursive: true });
    git(checkout, "init", "--quiet");
    git(checkout, "commit", "--quiet", "--allow-empty", "-m", "pinned");
    assert.throws(() => verifyVendoredGitlink(root, directory), /pinned Git submodule/);
    const pinned = git(checkout, "rev-parse", "HEAD").trim();
    git(root, "update-index", "--add", "--cacheinfo", `160000,${pinned},${directory}`);
    verifyVendoredGitlink(root, directory);
    git(checkout, "commit", "--quiet", "--allow-empty", "-m", "different");
    assert.throws(() => verifyVendoredGitlink(root, directory), /differs from its pinned gitlink/);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("an npm source outside the registry fails unless it is a vendored first-party submodule", () => {
  // A git or tarball source is refused outright rather than skipped as unverifiable.
  assert.throws(
    () => parseNpmLock(npmLock({ "node_modules/a": REGISTRY_PACKAGE, "node_modules/b": { version: "1.0.0", resolved: "git+ssh://x" } })),
    /resolves outside the registry/,
  );
  const text = npmLock({ "node_modules/a": REGISTRY_PACKAGE, "node_modules/kit": { version: "0.1.0", resolved: "file:vendor/kit" } });
  assert.deepEqual(parseNpmLock(text).map((item) => item.name), ["a"]);
  const vendored = parseNpmVendored(text);
  assert.deepEqual(validateVendoredNpm(vendored, [VENDORED], GITMODULES), ["vendor/kit"]);
  assert.throws(() => validateVendoredNpm(vendored, [], GITMODULES), /not a vendored first-party package/);
  assert.throws(
    () => validateVendoredNpm(vendored, [VENDORED], GITMODULES.replace("owner/kit", "other/kit")),
    /must be a submodule of https:\/\/github\.com\/owner\/kit\.git/,
  );
  assert.throws(() => validateVendoredNpm(vendored, [VENDORED], ""), /must be a submodule/);
});

test("frontend reference npm lockfiles fail closed on file:, link, and missing resolved entries", () => {
  assert.deepEqual(
    parseNpmLock(npmLock({ "node_modules/a": REGISTRY_PACKAGE }), { allowVendored: false }).map((item) => item.name),
    ["a"],
  );
  assert.throws(
    () =>
      parseNpmLock(
        npmLock({
          "node_modules/a": REGISTRY_PACKAGE,
          "node_modules/evil": { version: "1.0.0", resolved: "file:../evil" },
        }),
        { allowVendored: false },
      ),
    /resolves outside the registry: file:\.\.\/evil/,
  );
  assert.throws(
    () =>
      parseNpmLock(
        npmLock({
          "node_modules/a": REGISTRY_PACKAGE,
          "node_modules/evil": { version: "1.0.0" },
        }),
        { allowVendored: false },
      ),
    /missing a registry resolved URL/,
  );
  assert.throws(
    () =>
      parseNpmLock(
        npmLock({
          "node_modules/a": REGISTRY_PACKAGE,
          "node_modules/evil": { resolved: "packages/evil", link: true },
        }),
        { allowVendored: false },
      ),
    /local link outside the registry/,
  );
});
