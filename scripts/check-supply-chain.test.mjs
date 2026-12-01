import assert from "node:assert/strict";
import test from "node:test";
import { execFileSync } from "node:child_process";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";

import {
  assertAged,
  assertEqualProvenance,
  fetchWithRetry,
  parseActionUses,
  parseCargoLock,
  parseUvLock,
  RUST_CACHE_SAVE_IF,
  selectGithubToken,
  validateBootstrapPin,
  validateCargoToolPins,
  validateDownloadScripts,
  validateExceptions,
  validateFirstParty,
  validateRustToolchainPins,
  selectShellFiles,
  shellFilesUnder,
  validateSupplyChainTestLists,
  validateWorkflowSecurity,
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
});

test("a Rust cache in a pull-request workflow restores only what a push to main saved", () => {
  const revision = "d1527c8f67ef9af357290475d4af4b0fab8f12e0";
  const workflow = (step) => `name: CI
on:
  push:
    branches: [main]
  pull_request:
permissions:
  contents: read
jobs:
  supply-chain:
    runs-on: ubuntu-latest
    steps:
      - run: node --test scripts/check-supply-chain.test.mjs
      - run: node scripts/check-supply-chain.mjs
        env:
          GITHUB_TOKEN: \${{ github.token }}
  test:
    needs: supply-chain
    runs-on: ubuntu-latest
    steps:
${step}
      - run: cargo test --locked
`;
  const check = (step) => () =>
    validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: workflow(step) }]);
  const cache = (inputs) =>
    [`      - uses: Swatinem/rust-cache@${revision} # v2.9.3`, "        with:"]
      .concat(inputs.map((line) => `          ${line}`))
      .join("\n");
  const saveIf = `save-if: ${RUST_CACHE_SAVE_IF}`;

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
  assert.throws(check(cache([saveIf])), /must not cache executables/);
  assert.throws(check(cache([saveIf, "cache-bin: true"])), /must not cache executables/);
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

const RUST_TOOLCHAINS = [
  { version: "1.97.1", files: ["rust-toolchain.toml", "ci.yml"] },
  { version: "1.85.0", files: ["ci.yml"] },
];

function rustStep(comment, toolchain) {
  return (
    `      - uses: dtolnay/rust-toolchain@2c7215f132e9ebf062739d9130488b56d53c060c # ${comment}\n` +
    `        with:\n          toolchain: ${toolchain}\n`
  );
}

test("Rust pins are read from the keys that select a toolchain", () => {
  validateRustToolchainPins(RUST_TOOLCHAINS, {
    "rust-toolchain.toml": '[toolchain]\nchannel = "1.97.1"\n',
    "ci.yml": rustStep("1.97.1", "1.97.1") + rustStep("1.85.0", '"1.85.0"'),
  });
});

test("a Rust version present only outside the toolchain keys is not a pin", () => {
  const drifted = {
    // The action's trailing comment still names the reviewed version.
    "a comment beside a drifted toolchain input": {
      "rust-toolchain.toml": '[toolchain]\nchannel = "1.97.1"\n',
      "ci.yml": rustStep("1.97.1", "1.98.0") + rustStep("1.85.0", "1.85.0"),
    },
    "one job drifted while another still pins": {
      "rust-toolchain.toml": '[toolchain]\nchannel = "1.97.1"\n',
      "ci.yml": rustStep("1.97.1", "1.97.1") + rustStep("1.97.1", "1.98.0") + rustStep("1.85.0", "1.85.0"),
    },
    "a commented-out channel": {
      "rust-toolchain.toml": '[toolchain]\n# channel = "1.97.1"\nchannel = "1.98.0"\n',
      "ci.yml": rustStep("1.97.1", "1.97.1") + rustStep("1.85.0", "1.85.0"),
    },
  };
  for (const [label, texts] of Object.entries(drifted)) {
    // Every drifted file still contains the version string, which is all a substring
    // check can see.
    assert(Object.values(texts).every((text) => text.includes("1.97.1")), label);
    assert.throws(() => validateRustToolchainPins(RUST_TOOLCHAINS, texts), /pins Rust 1\.98\.0/, label);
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
    "release.yml": installStep("cargo +1.97.1 install cargo-semver-checks --locked --version=0.50.0"),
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
